//! Codex's read: which folder, what its sign-in check found (recorded for
//! Analytics → Sources and problem reports), then the usage read itself.

use super::{codex_home, collect_with_auth, load_auth, wsl};
use crate::providers::checks::{self, check};
use crate::providers::{CheckState, ProviderBundle, ProviderError};

pub(crate) fn collect_codex() -> Result<ProviderBundle, ProviderError> {
    let home = codex_home()?;
    let place = match wsl::distro_of(&home) {
        Some(distro) => format!("Codex in WSL ({distro})"),
        None => "Codex".to_string(),
    };
    if !home.exists() {
        record(&place, CheckState::NotFound);
        return Err(ProviderError::Missing(not_installed().into()));
    }
    let auth = load_auth(&home);
    record(
        &place,
        match &auth {
            Ok(auth) if auth.chatgpt || auth.has_api_key => CheckState::Used,
            Ok(_) | Err(ProviderError::Missing(_)) => CheckState::SignedOut,
            Err(_) => CheckState::Unreadable,
        },
    );
    collect_with_auth(&home, auth)
}

/// On Windows, a Codex that is not signed in here may be the one inside WSL,
/// which Tokai looks for only in running distros.
fn record(place: &str, state: CheckState) {
    let mut found = vec![check(place, state)];
    if cfg!(windows) && place == "Codex" && state != CheckState::Used {
        found.push(check(
            "Codex in WSL (running distros)",
            CheckState::NotFound,
        ));
    }
    checks::record("codex", found);
}

fn not_installed() -> &'static str {
    if cfg!(windows) {
        "Install Codex, then run codex login. Using Codex inside WSL? Start WSL and Tokai finds it there."
    } else {
        "Install Codex, then run codex login."
    }
}
