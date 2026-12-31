//! Cursor's sign-in when Cursor encrypts it at rest.
//!
//! Newer Cursor builds (`cursor.storage.authTokenEncryptionAtRest`) store the
//! token as `cursor-safe-storage:v1:<base64>` instead of plain text. The
//! payload is Electron safeStorage's, decrypted by `providers::os_crypt` with
//! Cursor's key: `Local State` in its folder (Windows), the Secret Service
//! `application` `cursor` (Linux), the Keychain item `Cursor Safe Storage`
//! (macOS).
//!
//! Read-only, like every other sign-in read: the key is used in memory and
//! nothing is written back.

use std::path::Path;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;

use crate::providers::os_crypt;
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
    let app = os_crypt::App {
        name: "Cursor",
        dir: cursor_dir,
        keychain_service: "Cursor Safe Storage",
        keychain_accounts: &["Cursor", "Cursor Key"],
        // Cursor names it `cursor`; some machines also hold a `Cursor` one.
        linux_apps: &["cursor", "Cursor"],
    };
    os_crypt::decrypt(&payload, &app)
        .map_err(|why| ProviderError::Auth(format!("{UNREADABLE} {why}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_token_passes_through_untouched() {
        let dir = std::path::Path::new("no-such-folder");
        assert_eq!(token("a.b.c", dir).unwrap(), "a.b.c");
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

    /// The whole Linux path, from the stored value: the scheme itself is
    /// checked against an independent implementation in `os_crypt`.
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_v10_decrypts_from_the_stored_value() {
        let stored = format!(
            "cursor-safe-storage:v1:{}",
            STANDARD.encode(os_crypt::seal_linux_v10("eyJ.token-abc_123"))
        );
        let dir = std::path::Path::new("no-such-folder");
        assert_eq!(token(&stored, dir).unwrap(), "eyJ.token-abc_123");
    }

    #[test]
    fn an_encrypted_sign_in_without_its_key_says_so() {
        let dir = std::env::temp_dir().join(format!("tokai-safe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let stored = format!(
            "cursor-safe-storage:v1:{}",
            STANDARD.encode(os_crypt::seal_gcm(&[9u8; 32], "a.b.c"))
        );
        let err = token(&stored, &dir).expect_err("no key, no token");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(matches!(err, ProviderError::Auth(_)));
        assert!(!err.to_string().contains("expired"), "{err}");
    }
}
