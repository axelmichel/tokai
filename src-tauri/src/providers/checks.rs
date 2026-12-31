//! Where each tool's sign-in was looked for on the last read, and what each
//! place held (`UsageSnapshot.checks`). Analytics → Sources lists them and a
//! problem report carries them, so a tool that shows nothing says what Tokai
//! found. Places are named for people ("Cursor IDE"), never by path, and no
//! check holds a secret.

use std::collections::BTreeMap;
use std::sync::Mutex;

use super::{CheckState, SignInCheck};

static CHECKS: Mutex<BTreeMap<String, Vec<SignInCheck>>> = Mutex::new(BTreeMap::new());

pub(crate) fn check(place: &str, state: CheckState) -> SignInCheck {
    SignInCheck {
        place: place.into(),
        state,
    }
}

/// What a tool's read found, replacing its last record.
pub(crate) fn record(source: &str, checks: Vec<SignInCheck>) {
    let mut all = CHECKS.lock().unwrap_or_else(|p| p.into_inner());
    all.insert(source.into(), checks);
}

/// Changes one place's state: the sign-in a read went on to use, or one the
/// tool's server refused.
pub(crate) fn mark(source: &str, place: &str, state: CheckState) {
    let mut all = CHECKS.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(found) = all
        .get_mut(source)
        .and_then(|checks| checks.iter_mut().find(|c| c.place == place))
    {
        found.state = state;
    }
}

pub(crate) fn all() -> BTreeMap<String, Vec<SignInCheck>> {
    CHECKS.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_replaces_the_last_and_a_mark_changes_one_place() {
        let source = "test-checks";
        record(
            source,
            vec![
                check("A", CheckState::Ready),
                check("B", CheckState::Expired),
            ],
        );
        mark(source, "A", CheckState::Used);
        mark(source, "missing", CheckState::Used);
        assert_eq!(
            all()[source],
            [
                check("A", CheckState::Used),
                check("B", CheckState::Expired)
            ]
        );
        record(source, vec![check("C", CheckState::NotFound)]);
        assert_eq!(all()[source], [check("C", CheckState::NotFound)]);
    }
}
