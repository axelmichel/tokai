//! Read-only lookups in the OS credential store: macOS Keychain, Windows
//! Credential Manager, Linux Secret Service. Tokai never writes or deletes
//! another tool's entry.
//!
//! On macOS the first read asks the user to let Tokai use the entry; "Always
//! Allow" keeps it working after that.

/// The secret stored under `service` / `account`: Ok(None) when there is no
/// such entry, Err when the store refused or could not be reached (a denied
/// Keychain prompt, a locked keyring): the tool is set up, the read failed.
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
fn outcome(read: keyring::Result<String>) -> Result<Option<String>, String> {
    match read {
        Ok(secret) => Ok(Some(secret)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::outcome;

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
