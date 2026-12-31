//! Electron's safeStorage (Chromium's `os_crypt`), read-only: how Cursor's IDE
//! and the Claude desktop app encrypt the sign-ins they keep on disk.
//!
//! - Windows: `v10`, a 12-byte nonce, then AES-256-GCM ciphertext and tag,
//!   under a key kept in the app's `Local State` file
//!   (`os_crypt.encrypted_key`) and protected for the signed-in Windows user
//!   (DPAPI).
//! - Linux: `v11` then AES-128-CBC (`cbc.rs`) under a key from the Secret
//!   Service password `chrome_libsecret_os_crypt_password_v2` for the app's
//!   `application`, one PBKDF2 round. `v10` is the same with the fixed
//!   password `peanuts`, when the app runs without a keyring.
//! - macOS: `v10` then the same AES-128-CBC under the Keychain password
//!   `<App> Safe Storage`, 1003 PBKDF2 rounds. macOS asks the user once.
//!
//! The key is used in memory and nothing is written back.

#[cfg(any(target_os = "linux", target_os = "macos", test))]
mod cbc;

use std::path::Path;

#[cfg(any(windows, test))]
use aes_gcm::aead::{Aead, KeyInit};
#[cfg(any(windows, test))]
use aes_gcm::{Aes256Gcm, Nonce};

/// Where one Electron app keeps its safeStorage key. Each platform reads
/// only its own fields.
#[allow(
    dead_code,
    reason = "each platform reads only its own fields: Local State on Windows, the Keychain on macOS, the Secret Service on Linux"
)]
pub(crate) struct App<'a> {
    /// How messages name the app: "Cursor", "the Claude app".
    pub name: &'a str,
    /// The folder holding its `Local State` (Windows).
    pub dir: &'a Path,
    /// Its Keychain service (macOS): "Cursor Safe Storage".
    pub keychain_service: &'a str,
    /// Keychain accounts to try: Electron names it after the app; older
    /// builds added " Key".
    pub keychain_accounts: &'a [&'a str],
    /// Secret Service `application` values to try (Linux).
    pub linux_apps: &'a [&'a str],
}

/// The plain text of a safeStorage `payload` (`v10…` or `v11…`), or a
/// sentence saying why it could not be read.
pub(crate) fn decrypt(payload: &[u8], app: &App) -> Result<String, String> {
    platform_decrypt(payload, app)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
const UNKNOWN_FORMAT: &str = "It uses a storage format Tokai does not know yet.";

#[cfg(windows)]
fn platform_decrypt(payload: &[u8], app: &App) -> Result<String, String> {
    let key = master_key(app.dir)?;
    decrypt_gcm(&key, payload).ok_or_else(|| format!("Open {} once and try again.", app.name))
}

#[cfg(target_os = "linux")]
fn platform_decrypt(payload: &[u8], app: &App) -> Result<String, String> {
    if let Some(body) = payload.strip_prefix(b"v10") {
        return cbc::decrypt(b"peanuts", 1, body)
            .ok_or_else(|| format!("Open {} once and try again.", app.name));
    }
    let body = payload.strip_prefix(b"v11").ok_or(UNKNOWN_FORMAT)?;
    let mut locked = false;
    for application in app.linux_apps {
        let attributes = [
            ("xdg:schema", "chrome_libsecret_os_crypt_password_v2"),
            ("application", application),
        ];
        match crate::providers::secrets::find(&attributes) {
            Ok(passwords) => {
                if let Some(plain) = passwords.iter().find_map(|p| cbc::decrypt(p, 1, body)) {
                    return Ok(plain);
                }
            }
            Err(err) => {
                log!("[tokai] safe storage {application:?}: {err}");
                locked |= err.contains("locked");
            }
        }
    }
    Err(if locked {
        format!(
            "Your keyring is locked; unlock it (log in again) and Tokai reads {} on its next refresh.",
            app.name
        )
    } else {
        format!(
            "Its key is not in your keyring. Open {} once and try again.",
            app.name
        )
    })
}

#[cfg(target_os = "macos")]
fn platform_decrypt(payload: &[u8], app: &App) -> Result<String, String> {
    let body = payload.strip_prefix(b"v10").ok_or(UNKNOWN_FORMAT)?;
    let mut refused = false;
    for account in app.keychain_accounts {
        match crate::providers::secrets::read(app.keychain_service, account) {
            Ok(Some(password)) => {
                if let Some(plain) = cbc::decrypt(password.as_bytes(), 1003, body) {
                    return Ok(plain);
                }
            }
            Ok(None) => {}
            Err(_) => refused = true,
        }
    }
    Err(if refused {
        format!(
            "macOS did not let Tokai read \"{}\" in your Keychain. Choose Always Allow when it asks, and Tokai reads it on its next refresh.",
            app.keychain_service
        )
    } else {
        format!(
            "Its key is not in your Keychain. Open {} once and try again.",
            app.name
        )
    })
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn platform_decrypt(_payload: &[u8], _app: &App) -> Result<String, String> {
    Err("Encrypted sign-ins are supported on Windows, Linux and macOS.".into())
}

/// `v10` + nonce (12) + AES-256-GCM ciphertext and tag.
#[cfg(any(windows, test))]
fn decrypt_gcm(key: &[u8], payload: &[u8]) -> Option<String> {
    let body = payload.strip_prefix(b"v10")?;
    if key.len() != 32 || body.len() < 12 + 16 {
        return None;
    }
    let (nonce, sealed) = body.split_at(12);
    let plain = Aes256Gcm::new_from_slice(key)
        .ok()?
        .decrypt(Nonce::from_slice(nonce), sealed)
        .ok()?;
    let text = String::from_utf8(plain).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The safeStorage key from `Local State` (`os_crypt.encrypted_key`: base64 of
/// `DPAPI` + a blob only this Windows user can unprotect).
#[cfg(windows)]
fn master_key(dir: &Path) -> Result<Vec<u8>, String> {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    let text = std::fs::read_to_string(dir.join("Local State"))
        .map_err(|_| "Its Local State file is missing.".to_string())?;
    let state: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| "Its Local State file is damaged.".to_string())?;
    let wrapped = state
        .pointer("/os_crypt/encrypted_key")
        .and_then(|v| v.as_str())
        .and_then(|b64| STANDARD.decode(b64).ok())
        .ok_or("Its Local State file has no key.")?;
    let blob = wrapped
        .strip_prefix(b"DPAPI")
        .ok_or("Its key is not protected by Windows.")?;
    dpapi_unprotect(blob).ok_or_else(|| "Windows refused to unprotect its key.".into())
}

/// DPAPI for the signed-in Windows user, never showing a prompt. Also opens
/// the Cursor CLI's `auth.dpapi`.
#[cfg(windows)]
pub(crate) fn dpapi_unprotect(blob: &[u8]) -> Option<Vec<u8>> {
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
pub(crate) fn seal_gcm(key: &[u8; 32], plain: &str) -> Vec<u8> {
    let nonce = [7u8; 12];
    let sealed = Aes256Gcm::new_from_slice(key)
        .unwrap()
        .encrypt(Nonce::from_slice(&nonce), plain.as_bytes())
        .unwrap();
    [b"v10".as_slice(), &nonce, &sealed].concat()
}

#[cfg(all(test, target_os = "linux"))]
pub(crate) fn seal_linux_v10(plain: &str) -> Vec<u8> {
    [b"v10".as_slice(), &cbc::seal(b"peanuts", 1, plain)].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_safe_storage_payload_decrypts_with_its_key() {
        let key = [9u8; 32];
        assert_eq!(
            decrypt_gcm(&key, &seal_gcm(&key, "a.b.c")).as_deref(),
            Some("a.b.c")
        );
        // JSON (the Claude app's token cache) has spaces and quotes.
        let json = r#"{"acct:x":{"token":"t","scopes":"user:inference user:profile"}}"#;
        assert_eq!(
            decrypt_gcm(&key, &seal_gcm(&key, json)).as_deref(),
            Some(json)
        );
    }

    #[test]
    fn a_wrong_key_or_a_damaged_payload_gives_nothing() {
        let key = [9u8; 32];
        let payload = seal_gcm(&key, "a.b.c");
        assert_eq!(decrypt_gcm(&[1u8; 32], &payload), None, "wrong key");
        let mut bent = payload.clone();
        *bent.last_mut().unwrap() ^= 1;
        assert_eq!(decrypt_gcm(&key, &bent), None, "damaged tag");
        assert_eq!(decrypt_gcm(&key, &payload[3..]), None, "no v10 marker");
        assert_eq!(decrypt_gcm(&key, b"v10short"), None, "too short");
        assert_eq!(decrypt_gcm(&key[..16], &payload), None, "short key");
    }

    #[test]
    fn without_its_key_the_reason_is_a_sentence() {
        let dir = std::env::temp_dir().join(format!("tokai-oscrypt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let app = App {
            name: "Test",
            dir: &dir,
            keychain_service: "Tokai Test Safe Storage",
            keychain_accounts: &[],
            linux_apps: &[],
        };
        let err = decrypt(&seal_gcm(&[9u8; 32], "a.b.c"), &app).expect_err("no key, no text");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(err.ends_with('.'), "{err}");
    }
}
