//! Which Cursor sign-in Tokai uses. A computer may hold several: the IDE's
//! (`state.vscdb`), the Cursor CLI's and the Grok host's (`cli.rs`). Some are
//! stale (an uninstalled IDE leaves its expired token behind), so every one
//! is read. A working IDE sign-in always comes first, so someone with both the
//! IDE and the CLI keeps seeing the IDE's account, as before the CLI was read;
//! the CLI's and the Grok host's are the fallback, freshest first, used when
//! the IDE has no working token or Cursor refuses it.
//!
//! Files are read first. The CLI's OS secret store (which on macOS asks the
//! user before Tokai may read it) is read only when no file gave a token.

use super::cli::{self, CliFile};
use super::{jwt_user_id, team};
use crate::providers::checks::{self, check};
use crate::providers::jwt;
use crate::providers::timefmt::now_unix_ms;
use crate::providers::{CheckState, ProviderError, SignInCheck};

/// Where a sign-in came from: it decides what renews it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    Ide,
    Cli,
    GrokHost,
}

impl Origin {
    fn is_ide(self) -> bool {
        self == Self::Ide
    }

    /// For a token Cursor's servers refused.
    pub(super) fn expired(self) -> ProviderError {
        expired(&[self])
    }

    /// The place's name in Analytics → Sources and in a problem report.
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Ide => "Cursor IDE",
            Self::Cli => "Cursor CLI",
            Self::GrokHost => "Cursor CLI (Grok host)",
        }
    }
}

/// What one place held.
#[derive(Debug)]
pub(super) enum Found {
    /// Nothing of this tool on this computer.
    Absent,
    /// The tool is there, signed out.
    SignedOut,
    Token(String),
    /// Set up, but its sign-in could not be read (a locked keyring, a refused
    /// Keychain prompt, a key that would not decrypt it).
    Unreadable(ProviderError),
}

/// A token to try, and what goes with it.
pub(super) struct SignIn {
    pub token: String,
    pub origin: Origin,
    /// The IDE's `stripeMembershipType`, when the IDE is signed in to this account.
    pub membership: String,
    /// The team Cursor's IDE has active, when it is signed in to this account.
    pub team: team::ActiveTeam,
}

/// What the IDE's `state.vscdb` held: its sign-in, and the plan and team it records.
pub(super) struct Ide {
    pub found: Found,
    pub membership: Option<String>,
    pub team: team::ActiveTeam,
}

/// Every usable sign-in, the IDE's first; never empty. Err says why none is.
pub(super) fn read() -> Result<Vec<SignIn>, ProviderError> {
    let now = now_unix_ms();
    let mut ide = super::ide();
    let ide_user = match &ide.found {
        Found::Token(token) => jwt_user_id(token),
        _ => None,
    };
    let mut places = vec![
        (
            Origin::Ide,
            std::mem::replace(&mut ide.found, Found::Absent),
        ),
        (Origin::GrokHost, cli::grok_host()),
    ];
    let in_store = match cli::cursor_cli() {
        CliFile::Done(found) => {
            places.push((Origin::Cli, found));
            false
        }
        CliFile::InStore => true,
    };
    let mut found_checks = Vec::new();
    if in_store && !places.iter().any(|(_, found)| usable(found, now)) {
        places.push((Origin::Cli, cli::cursor_cli_store()));
    } else if in_store {
        found_checks.push(check(Origin::Cli.label(), CheckState::Skipped));
    }
    found_checks.splice(
        0..0,
        places
            .iter()
            .map(|(origin, found)| check_of(*origin, found, now)),
    );
    checks::record("cursor", found_checks);
    let chosen = choose(places, now)?;
    Ok(chosen
        .into_iter()
        .map(|(origin, token)| {
            // The IDE's plan and team describe its own account only.
            let same_account =
                origin.is_ide() || (ide_user.is_some() && jwt_user_id(&token) == ide_user);
            SignIn {
                membership: if same_account {
                    ide.membership.clone().unwrap_or_default()
                } else {
                    String::new()
                },
                team: if same_account {
                    ide.team.clone()
                } else {
                    team::ActiveTeam::default()
                },
                token,
                origin,
            }
        })
        .collect())
}

fn check_of(origin: Origin, found: &Found, now: u64) -> SignInCheck {
    let state = match found {
        Found::Absent => CheckState::NotFound,
        Found::SignedOut => CheckState::SignedOut,
        Found::Token(token) if expired_at(token, now) => CheckState::Expired,
        Found::Token(_) => CheckState::Ready,
        Found::Unreadable(_) => CheckState::Unreadable,
    };
    check(origin.label(), state)
}

fn usable(found: &Found, now: u64) -> bool {
    matches!(found, Found::Token(token) if !expired_at(token, now))
}

/// A token whose `exp` has passed. One without `exp` is tried.
fn expired_at(token: &str, now: u64) -> bool {
    jwt::exp_ms(token).is_some_and(|exp| exp <= now)
}

/// The tokens to try: the IDE's first, then the rest freshest (latest `exp`)
/// first; on a tie the earlier
/// place. With none: an unreadable sign-in first (it may be the current
/// one), then an expired one, then signed out, then not installed.
pub(super) fn choose(
    places: Vec<(Origin, Found)>,
    now: u64,
) -> Result<Vec<(Origin, String)>, ProviderError> {
    let (mut live, mut stale, mut signed_out, mut unreadable) = (vec![], vec![], vec![], None);
    for (origin, found) in places {
        match found {
            Found::Token(token) if expired_at(&token, now) => stale.push(origin),
            Found::Token(token) => live.push((origin, token)),
            Found::SignedOut => signed_out.push(origin),
            Found::Unreadable(err) => {
                log!("[tokai] cursor sign-in ({origin:?}) unreadable: {err}");
                unreadable.get_or_insert(err);
            }
            Found::Absent => {}
        }
    }
    if !live.is_empty() {
        live.sort_by_key(|(origin, token)| {
            let freshest = std::cmp::Reverse(jwt::exp_ms(token).unwrap_or(0));
            (!origin.is_ide(), freshest)
        });
        return Ok(live);
    }
    if let Some(err) = unreadable {
        return Err(err);
    }
    if !stale.is_empty() {
        return Err(expired(&stale));
    }
    if !signed_out.is_empty() {
        return Err(ProviderError::Missing(signed_out_note(&signed_out).into()));
    }
    Err(ProviderError::Missing(NOT_INSTALLED.into()))
}

pub(super) const NOT_INSTALLED: &str = "Install Cursor or the Cursor CLI, then sign in.";

/// What renews the expired sign-ins: the IDE, the CLI (`agent`), or either.
fn expired(origins: &[Origin]) -> ProviderError {
    let ide = origins.iter().any(|o| o.is_ide());
    let cli = origins.iter().any(|o| !o.is_ide());
    ProviderError::Auth(
        match (ide, cli) {
            (true, false) => super::EXPIRED,
            (false, _) => "The Cursor CLI's sign-in has expired. Run agent once to refresh it.",
            (true, true) => {
                "Cursor's sign-ins have expired. Open Cursor or run agent once to refresh them."
            }
        }
        .into(),
    )
}

fn signed_out_note(origins: &[Origin]) -> &'static str {
    let ide = origins.iter().any(|o| o.is_ide());
    let cli = origins.iter().any(|o| !o.is_ide());
    match (ide, cli) {
        (true, false) => "Cursor is installed but not signed in. Open Cursor and sign in.",
        (false, _) => "The Cursor CLI is installed but not signed in. Run agent login.",
        (true, true) => {
            "Cursor is installed but not signed in. Open Cursor and sign in, or run agent login."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;

    const NOW: u64 = 1_800_000_000_000;

    /// An unsigned token for `user` expiring at `exp` (unix seconds).
    fn jwt(user: &str, exp: u64) -> String {
        let claims = serde_json::json!({ "sub": format!("google-oauth2|{user}"), "exp": exp });
        format!(
            "eyJhbGciOiJub25lIn0.{}.",
            URL_SAFE_NO_PAD.encode(claims.to_string())
        )
    }

    fn tokens(chosen: &[(Origin, String)]) -> Vec<Origin> {
        chosen.iter().map(|(origin, _)| *origin).collect()
    }

    /// This issue's machine: an uninstalled IDE's expired token, a current CLI one.
    #[test]
    fn a_stale_ide_token_gives_way_to_a_current_cli_one() {
        let chosen = choose(
            vec![
                (Origin::Ide, Found::Token(jwt("u", 1_700_000_000))),
                (Origin::GrokHost, Found::Token(jwt("u", 1_900_000_000))),
            ],
            NOW,
        )
        .unwrap();
        assert_eq!(tokens(&chosen), [Origin::GrokHost]);
    }

    #[test]
    fn a_working_ide_comes_first_even_when_the_cli_is_fresher() {
        let chosen = choose(
            vec![
                (Origin::Ide, Found::Token(jwt("u", 1_850_000_000))),
                (Origin::GrokHost, Found::Absent),
                (Origin::Cli, Found::Token(jwt("u", 1_900_000_000))),
            ],
            NOW,
        )
        .unwrap();
        assert_eq!(
            tokens(&chosen),
            [Origin::Ide, Origin::Cli],
            "the CLI is the fallback"
        );
    }

    /// IDE on a work account, CLI on a personal one: the panel stays on the
    /// IDE's, whichever token the tools renewed last.
    #[test]
    fn two_accounts_never_switch_while_the_ide_works() {
        for (ide_exp, cli_exp) in [
            (1_850_000_000, 1_900_000_000),
            (1_900_000_000, 1_850_000_000),
        ] {
            let chosen = choose(
                vec![
                    (Origin::Ide, Found::Token(jwt("work", ide_exp))),
                    (Origin::Cli, Found::Token(jwt("personal", cli_exp))),
                ],
                NOW,
            )
            .unwrap();
            assert_eq!(chosen[0].0, Origin::Ide);
            assert_eq!(
                super::super::jwt_user_id(&chosen[0].1).as_deref(),
                Some("work")
            );
        }
    }

    #[test]
    fn without_the_ide_the_freshest_cli_token_comes_first() {
        let chosen = choose(
            vec![
                (Origin::Ide, Found::Absent),
                (Origin::GrokHost, Found::Token(jwt("u", 1_850_000_000))),
                (Origin::Cli, Found::Token(jwt("u", 1_900_000_000))),
            ],
            NOW,
        )
        .unwrap();
        assert_eq!(tokens(&chosen), [Origin::Cli, Origin::GrokHost]);
    }

    #[test]
    fn a_working_token_wins_over_an_unreadable_place() {
        let locked = Found::Unreadable(ProviderError::Auth("locked".into()));
        let chosen = choose(
            vec![
                (Origin::Ide, locked),
                (Origin::Cli, Found::Token(jwt("u", 1_900_000_000))),
            ],
            NOW,
        )
        .unwrap();
        assert_eq!(tokens(&chosen), [Origin::Cli]);
    }

    #[test]
    fn with_no_working_token_the_reason_names_what_renews_it() {
        let err = |places| {
            choose(places, NOW)
                .err()
                .map(|e: ProviderError| (matches!(e, ProviderError::Missing(_)), e.to_string()))
        };
        let old = || Found::Token(jwt("u", 1_700_000_000));

        let (missing, text) = err(vec![(Origin::Ide, old())]).unwrap();
        assert!(!missing);
        assert_eq!(text, super::super::EXPIRED);
        let (_, text) = err(vec![(Origin::GrokHost, old())]).unwrap();
        assert!(
            text.contains("run agent") || text.contains("Run agent"),
            "{text}"
        );
        assert!(!text.contains("Open Cursor"), "{text}");
        let (_, text) = err(vec![(Origin::Ide, old()), (Origin::Cli, old())]).unwrap();
        assert!(text.contains("Open Cursor or run agent"), "{text}");

        // An unreadable sign-in may be the current one: its reason comes first.
        let locked = Found::Unreadable(ProviderError::Auth("keyring locked".into()));
        let (_, text) = err(vec![(Origin::Ide, old()), (Origin::Cli, locked)]).unwrap();
        assert_eq!(text, "keyring locked");

        let (missing, text) = err(vec![(Origin::Cli, Found::SignedOut)]).unwrap();
        assert!(missing, "signed out is not set up");
        assert!(text.contains("agent login"), "{text}");
        let (missing, text) = err(vec![
            (Origin::Ide, Found::Absent),
            (Origin::Cli, Found::Absent),
        ])
        .unwrap();
        assert!(missing);
        assert_eq!(text, NOT_INSTALLED);
    }
}
