//! Cursor's sign-in when Cursor encrypts it at rest.
//!
//! Newer Cursor builds (`cursor.storage.authTokenEncryptionAtRest`) store the
//! token as `cursor-safe-storage:v1:<base64>` instead of plain text. The
//! payload is Electron safeStorage's (Chromium's `os_crypt`):
//!
//! - Windows: `v10`, a 12-byte nonce, then AES-256-GCM ciphertext and tag,
//!   under a key kept in Cursor's `Local State` file and protected for the
//!   signed-in Windows user (DPAPI).
//! - Linux (Cursor 3.34+, #112): `v11` then AES-128-CBC (IV of 16 spaces,
//!   PKCS#7), the key PBKDF2-HMAC-SHA1 of a password from the Secret Service
//!   (`chrome_libsecret_os_crypt_password_v2`, `application` = `cursor`),
//!   salt `saltysalt`, one round. `v10` is the same with the password
//!   `peanuts`, when Cursor runs without a keyring.
//!
//! Read-only, like every other sign-in read: the key is used in memory and
//! nothing is written back.

use std::path::Path;

#[cfg(any(windows, test))]
use aes_gcm::aead::{Aead, KeyInit};
#[cfg(any(windows, test))]
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;

use crate::providers::ProviderError;

const PREFIX: &str = "cursor-safe-storage:";
const UNREADABLE: &str =
    "Cursor keeps its sign-in encrypted on this computer, and Tokai could not read it.";

/// The usable token for a stored value: the value itself when Cursor stored
/// it plain, else the decrypted one. `cursor_dir` is Cursor's data folder
/// (the one holding `Local State`).
pub(super) fn token(stored: &str, cursor_dir: &Path) -> Result<String, ProviderError> {
    let Some(rest) = stored.strip_prefix(PREFIX) else {
        return Ok(stored.to_string());
    };
    let payload = rest
        .strip_prefix("v1:")
        .and_then(|b64| STANDARD.decode(b64.trim()).ok())
        .ok_or_else(|| {
            ProviderError::Auth(format!(
                "{UNREADABLE} Cursor uses a storage format Tokai does not know yet."
            ))
        })?;
    decrypt_payload(&payload, cursor_dir)
}

#[cfg(windows)]
fn decrypt_payload(payload: &[u8], cursor_dir: &Path) -> Result<String, ProviderError> {
    let key = master_key(cursor_dir)?;
    decrypt(&key, payload)
        .ok_or_else(|| ProviderError::Auth(format!("{UNREADABLE} Open Cursor once and try again.")))
}

#[cfg(target_os = "linux")]
fn decrypt_payload(payload: &[u8], _cursor_dir: &Path) -> Result<String, ProviderError> {
    let fail = |why: &str| ProviderError::Auth(format!("{UNREADABLE} {why}"));
    if let Some(body) = payload.strip_prefix(b"v10") {
        return linux::decrypt(linux::BASIC_PASSWORD, body)
            .ok_or_else(|| fail("Open Cursor once and try again."));
    }
    let body = payload
        .strip_prefix(b"v11")
        .ok_or_else(|| fail("Cursor uses a storage format Tokai does not know yet."))?;
    let mut locked = false;
    for application in linux::APPLICATIONS {
        let attributes = [("xdg:schema", linux::SCHEMA), ("application", application)];
        match crate::providers::secrets::find(&attributes) {
            Ok(passwords) => {
                if let Some(token) = passwords.iter().find_map(|p| linux::decrypt(p, body)) {
                    return Ok(token);
                }
            }
            Err(err) => {
                log!("[tokai] cursor safe storage {application:?}: {err}");
                locked |= err.contains("locked");
            }
        }
    }
    Err(fail(if locked {
        "Your keyring is locked; unlock it (log in again) and Tokai reads Cursor on its next refresh."
    } else {
        "Its key is not in your keyring. Open Cursor once and try again."
    }))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn decrypt_payload(_payload: &[u8], _cursor_dir: &Path) -> Result<String, ProviderError> {
    Err(ProviderError::Auth(format!(
        "{UNREADABLE} Encrypted Cursor sign-ins are supported on Windows and Linux for now."
    )))
}

/// Chromium's Linux `os_crypt`: what Cursor's `v10` / `v11` payloads need.
#[cfg(target_os = "linux")]
mod linux {
    use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
    use hmac::{Hmac, Mac};

    /// The Secret Service entry Electron keeps its password in.
    pub(super) const SCHEMA: &str = "chrome_libsecret_os_crypt_password_v2";
    /// Cursor names it `cursor`; some machines also hold a `Cursor` one.
    pub(super) const APPLICATIONS: [&str; 2] = ["cursor", "Cursor"];
    /// `v10`: the fixed password Chromium uses without a keyring.
    pub(super) const BASIC_PASSWORD: &[u8] = b"peanuts";

    /// The token in `body` (after the marker), or None for a wrong password
    /// or a damaged payload.
    pub(super) fn decrypt(password: &[u8], body: &[u8]) -> Option<String> {
        if body.is_empty() || !body.len().is_multiple_of(16) {
            return None;
        }
        let mut buf = body.to_vec();
        let plain = cbc::Decryptor::<aes::Aes128>::new(&key(password).into(), &[b' '; 16].into())
            .decrypt_padded_mut::<Pkcs7>(&mut buf)
            .ok()?;
        let token = std::str::from_utf8(plain).ok()?.trim();
        // A wrong key passes the padding check about once in 256 tries; a
        // token is printable ASCII, which random bytes almost never are.
        (!token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic()))
            .then(|| token.to_string())
    }

    /// PBKDF2-HMAC-SHA1 with salt `saltysalt` and one round, 16 bytes: the
    /// first block is HMAC(password, salt || 1).
    fn key(password: &[u8]) -> [u8; 16] {
        let mut key = [0u8; 16];
        // HMAC takes a key of any length, so this never fails.
        if let Ok(mut mac) = Hmac::<sha1::Sha1>::new_from_slice(password) {
            mac.update(b"saltysalt\x00\x00\x00\x01");
            key.copy_from_slice(&mac.finalize().into_bytes()[..16]);
        }
        key
    }

    #[cfg(test)]
    pub(super) fn seal(password: &[u8], token: &str) -> Vec<u8> {
        use aes::cipher::BlockEncryptMut;
        cbc::Encryptor::<aes::Aes128>::new(&key(password).into(), &[b' '; 16].into())
            .encrypt_padded_vec_mut::<Pkcs7>(token.as_bytes())
    }
}

/// `v10` + nonce (12) + AES-256-GCM ciphertext and tag.
#[cfg(any(windows, test))]
fn decrypt(key: &[u8], payload: &[u8]) -> Option<String> {
    let body = payload.strip_prefix(b"v10")?;
    if key.len() != 32 || body.len() < 12 + 16 {
        return None;
    }
    let (nonce, sealed) = body.split_at(12);
    let plain = Aes256Gcm::new_from_slice(key)
        .ok()?
        .decrypt(Nonce::from_slice(nonce), sealed)
        .ok()?;
    let token = String::from_utf8(plain).ok()?;
    let token = token.trim();
    (!token.is_empty()).then(|| token.to_string())
}

/// The safeStorage key from `Local State` (`os_crypt.encrypted_key`: base64 of
/// `DPAPI` + a blob only this Windows user can unprotect).
#[cfg(windows)]
fn master_key(cursor_dir: &Path) -> Result<Vec<u8>, ProviderError> {
    let fail = |why: &str| ProviderError::Auth(format!("{UNREADABLE} ({why})"));
    let text = std::fs::read_to_string(cursor_dir.join("Local State"))
        .map_err(|_| fail("Cursor's Local State file is missing"))?;
    let state: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| fail("Cursor's Local State file is damaged"))?;
    let wrapped = state
        .pointer("/os_crypt/encrypted_key")
        .and_then(|v| v.as_str())
        .and_then(|b64| STANDARD.decode(b64).ok())
        .ok_or_else(|| fail("Cursor's Local State file has no key"))?;
    let blob = wrapped
        .strip_prefix(b"DPAPI")
        .ok_or_else(|| fail("the key is not protected by Windows"))?;
    dpapi_unprotect(blob).ok_or_else(|| fail("Windows refused to unprotect the key"))
}

#[cfg(windows)]
fn dpapi_unprotect(blob: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(blob.len()).ok()?,
        pbData: blob.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: `input` points at `blob` for the length given and is only read;
    // on success Windows allocates `output`, copied and freed below.
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        return None;
    }
    // SAFETY: Windows returned `cbData` readable bytes at `pbData`.
    let key = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    // SAFETY: `pbData` came from CryptUnprotectData, which asks for LocalFree.
    unsafe { LocalFree(output.pbData.cast()) };
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seal(key: &[u8; 32], token: &str) -> Vec<u8> {
        let nonce = [7u8; 12];
        let sealed = Aes256Gcm::new_from_slice(key)
            .unwrap()
            .encrypt(Nonce::from_slice(&nonce), token.as_bytes())
            .unwrap();
        [b"v10".as_slice(), &nonce, &sealed].concat()
    }

    #[test]
    fn a_plain_token_passes_through_untouched() {
        let dir = std::path::Path::new("no-such-folder");
        assert_eq!(token("a.b.c", dir).unwrap(), "a.b.c");
    }

    #[test]
    fn a_safe_storage_payload_decrypts_with_its_key() {
        let key = [9u8; 32];
        assert_eq!(
            decrypt(&key, &seal(&key, "a.b.c")).as_deref(),
            Some("a.b.c")
        );
    }

    #[test]
    fn a_wrong_key_or_a_damaged_payload_gives_nothing() {
        let key = [9u8; 32];
        let payload = seal(&key, "a.b.c");
        assert_eq!(decrypt(&[1u8; 32], &payload), None, "wrong key");
        let mut bent = payload.clone();
        *bent.last_mut().unwrap() ^= 1;
        assert_eq!(decrypt(&key, &bent), None, "damaged tag");
        assert_eq!(decrypt(&key, &payload[3..]), None, "no v10 marker");
        assert_eq!(decrypt(&key, b"v10short"), None, "too short");
        assert_eq!(decrypt(&key[..16], &payload), None, "short key");
    }

    #[test]
    fn an_unknown_format_is_an_error_not_a_token() {
        let dir = std::path::Path::new("no-such-folder");
        for stored in [
            "cursor-safe-storage:v2:AAAA",
            "cursor-safe-storage:v1:not base64!",
        ] {
            let err = token(stored, dir).expect_err("ciphertext was used as a token");
            assert!(matches!(err, ProviderError::Auth(_)));
            assert!(err.to_string().contains("encrypted"), "{err}");
        }
    }

    /// Linux payloads, checked against Python's hashlib and `cryptography`
    /// (an independent implementation of Chromium's scheme), not only
    /// against Tokai's own sealing.
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_v10_decrypts_a_ciphertext_made_elsewhere() {
        let body = hex("b20596ec81cb8f6e056eb1927d543e8ba3d08063710991dcf2d7fea93bd6968c");
        assert_eq!(
            linux::decrypt(linux::BASIC_PASSWORD, &body).as_deref(),
            Some("eyJ.token-abc_123")
        );
        let stored = format!(
            "cursor-safe-storage:v1:{}",
            STANDARD.encode([b"v10".as_slice(), &body].concat())
        );
        let dir = std::path::Path::new("no-such-folder");
        assert_eq!(token(&stored, dir).unwrap(), "eyJ.token-abc_123");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_v11_needs_the_right_password() {
        let sealed = linux::seal(b"keyring secret", "eyJ.header.sig");
        assert_eq!(
            linux::decrypt(b"keyring secret", &sealed).as_deref(),
            Some("eyJ.header.sig")
        );
        assert_eq!(
            linux::decrypt(b"another one", &sealed),
            None,
            "wrong password"
        );
        assert_eq!(
            linux::decrypt(b"keyring secret", &sealed[..15]),
            None,
            "cut short"
        );
        assert_eq!(linux::decrypt(b"keyring secret", &[]), None, "empty");
        // Plain text that is not a token (spaces, control bytes) is refused.
        assert_eq!(linux::decrypt(b"k", &linux::seal(b"k", "two words")), None);
    }

    #[cfg(target_os = "linux")]
    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn an_encrypted_sign_in_without_its_key_says_so() {
        let dir = std::env::temp_dir().join(format!("tokai-safe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let stored = format!(
            "cursor-safe-storage:v1:{}",
            STANDARD.encode(seal(&[9u8; 32], "a.b.c"))
        );
        let err = token(&stored, &dir).expect_err("no key, no token");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(matches!(err, ProviderError::Auth(_)));
        assert!(!err.to_string().contains("expired"), "{err}");
    }
}
