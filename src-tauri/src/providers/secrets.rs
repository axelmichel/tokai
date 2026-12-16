//! Read-only lookups in the OS credential store: macOS Keychain, Windows
//! Credential Manager, Linux Secret Service. Tokai never writes or deletes
//! another tool's entry.
//!
//! On macOS the read goes through `/usr/bin/security`, the tool Claude Code
//! itself stores and reads its sign-in with. Each time Claude Code saves a new
//! token, that tool resets the entry's partition list to Apple's tools only, so
//! an app reading the entry directly is asked for the login password again,
//! however often the user clicked "Always Allow".

/// The secret stored under `service` / `account`: Ok(None) when there is no
/// such entry, Err when the store refused or could not be reached (a denied
/// Keychain prompt, a locked keyring): the tool is set up, the read failed.
#[cfg(target_os = "macos")]
pub(super) fn read(service: &str, account: &str) -> Result<Option<String>, String> {
    let out = std::process::Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", service, "-a", account, "-w"])
        .output()
        .map_err(|e| e.to_string())?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    security_outcome(out.status.code(), &out.stdout, &stderr).inspect_err(|err| {
        log!("[tokai] keychain read {service:?}: {err}");
    })
}

/// `security` exits 44 when there is no such entry; any other failure is a
/// refused or unreachable Keychain.
#[cfg(any(target_os = "macos", test))]
fn security_outcome(
    code: Option<i32>,
    stdout: &[u8],
    stderr: &str,
) -> Result<Option<String>, String> {
    match code {
        Some(0) => {
            let secret = String::from_utf8(stdout.to_vec()).map_err(|e| e.to_string())?;
            Ok(Some(
                secret.strip_suffix('\n').unwrap_or(&secret).to_string(),
            ))
        }
        Some(44) => Ok(None),
        _ => Err(format!("security {code:?}: {}", stderr.trim())),
    }
}

#[cfg(not(target_os = "macos"))]
pub(super) fn read(service: &str, account: &str) -> Result<Option<String>, String> {
    let entry = keyring::Entry::new(service, account).map_err(|e| e.to_string())?;
    outcome(entry.get_password()).inspect_err(|err| {
        log!("[tokai] keyring read {service:?}: {err}");
    })
}

/// Every secret in the Linux Secret Service whose attributes match, read-only.
/// For entries keyring's service/account lookup cannot name, such as the
/// "Safe Storage" passwords Electron apps keep under
/// `xdg:schema` / `application`. Locked entries are skipped, never unlocked
/// (that would prompt); a match found only locked is an error.
#[cfg(target_os = "linux")]
pub(super) fn find(attributes: &[(&str, &str)]) -> Result<Vec<Vec<u8>>, String> {
    use dbus_secret_service::{EncryptionType, SecretService};
    let service = SecretService::connect(EncryptionType::Dh).map_err(|e| e.to_string())?;
    let found = service
        .search_items(attributes.iter().copied().collect())
        .map_err(|e| e.to_string())?;
    if found.unlocked.is_empty() && !found.locked.is_empty() {
        return Err("the keyring is locked".into());
    }
    Ok(found
        .unlocked
        .iter()
        .filter_map(|item| item.get_secret().ok())
        .collect())
}

/// Ok(None) only when there is no such entry.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn outcome(read: keyring::Result<String>) -> Result<Option<String>, String> {
    match read {
        Ok(secret) => Ok(Some(secret)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{outcome, security_outcome};

    #[test]
    fn the_security_tool_tells_missing_from_refused() {
        assert_eq!(
            security_outcome(Some(0), b"{\"a\":1}\n", ""),
            Ok(Some("{\"a\":1}".into()))
        );
        assert_eq!(security_outcome(Some(44), b"", "not found"), Ok(None));
        assert!(security_outcome(Some(51), b"", "denied").is_err());
        assert!(security_outcome(None, b"", "").is_err());
    }

    #[test]
    fn a_store_that_cannot_be_read_is_not_a_missing_sign_in() {
        assert_eq!(outcome(Ok("s".into())), Ok(Some("s".into())));
        assert_eq!(outcome(Err(keyring::Error::NoEntry)), Ok(None));
        let denied = keyring::Error::NoStorageAccess(Box::new(std::io::Error::other("denied")));
        assert!(
            outcome(Err(denied)).is_err(),
            "a denied Keychain read looked like no sign-in"
        );
    }
}
