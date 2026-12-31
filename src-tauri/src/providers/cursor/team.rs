//! The team Cursor has active. Cursor's client names it on every Connect
//! request (`x-cursor-team-id`); cursor.com's usage summary takes it as
//! `?teamId=` and otherwise answers for the account's first team, so a member
//! of two teams would see the other team's spend.
//! Read-only: the team is whatever Cursor's own switcher last chose.

use serde::Deserialize;

use crate::providers::{InfoRow, ProviderBundle};

/// The header Cursor's client sends with the active team.
pub(super) const TEAM_HEADER: &str = "x-cursor-team-id";

/// Cursor's reactive storage, where its team switcher keeps `aiSettings`.
pub(super) const APP_USER_KEY: &str =
    "src.vs.platform.reactivestorage.browser.reactiveStorageServiceImpl.persistentStorage.applicationUser";

/// The teams the account sees, with their names (`{authId, teams: [...]}`).
pub(super) const VISIBLE_TEAMS_KEY: &str = "cursor/lastVisibleTeams";

#[derive(Deserialize)]
struct AppUser {
    #[serde(rename = "aiSettings", default)]
    ai: AiSettings,
}

#[derive(Deserialize, Default)]
pub(super) struct AiSettings {
    #[serde(rename = "teamId")]
    team_id: Option<i64>,
    #[serde(rename = "teamIds")]
    team_ids: Option<Vec<i64>>,
}

#[derive(Deserialize)]
struct CachedTeam {
    #[serde(rename = "teamId")]
    team_id: Option<i64>,
    name: Option<String>,
}

#[derive(Deserialize)]
struct VisibleTeams {
    #[serde(default)]
    teams: Vec<VisibleTeam>,
}

#[derive(Deserialize)]
struct VisibleTeam {
    id: Option<i64>,
    name: Option<String>,
}

/// The active team's id (sent as [`TEAM_HEADER`]) and its name (the Team row).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct ActiveTeam {
    pub id: Option<i64>,
    pub name: Option<String>,
}

/// `aiSettings` from the applicationUser value; None when it does not parse.
pub(super) fn ai_settings(bytes: &[u8]) -> Option<AiSettings> {
    serde_json::from_slice::<AppUser>(bytes)
        .ok()
        .map(|user| user.ai)
}

/// The team the way Cursor's `getTeamId()` picks it: the chosen team while
/// the account still belongs to it, else the first team. Cursor builds
/// without `aiSettings` fall back to `cursorAuth/cachedTeam`.
fn active_id(ai: Option<&AiSettings>, cached_id: Option<i64>) -> Option<i64> {
    let Some(ai) = ai.filter(|ai| ai.team_id.is_some() || ai.team_ids.is_some()) else {
        return cached_id;
    };
    let listed = |id: &i64| ai.team_ids.as_ref().is_none_or(|ids| ids.contains(id));
    ai.team_id
        .filter(listed)
        .or_else(|| ai.team_ids.as_ref()?.first().copied())
}

fn clean(name: Option<String>) -> Option<String> {
    name.map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
}

/// The active team and a name that belongs to it: the cached team's when it
/// is the same team, else the visible teams list's. Damaged values add nothing.
pub(super) fn resolve(
    ai: Option<&AiSettings>,
    cached_team: Option<&str>,
    visible_teams: Option<&str>,
) -> ActiveTeam {
    let cached = cached_team.and_then(|text| serde_json::from_str::<CachedTeam>(text).ok());
    let cached_id = cached.as_ref().and_then(|team| team.team_id);
    let id = active_id(ai, cached_id);
    let name = match (id, cached) {
        (None, cached) => cached.and_then(|team| clean(team.name)),
        (Some(id), Some(cached)) if cached.team_id == Some(id) => clean(cached.name),
        (Some(id), _) => visible_teams
            .and_then(|text| serde_json::from_str::<VisibleTeams>(text).ok())
            .and_then(|list| list.teams.into_iter().find(|team| team.id == Some(id)))
            .and_then(|team| clean(team.name)),
    };
    ActiveTeam { id, name }
}

/// The organisation the figures belong to, as the quick panel's Team row.
pub(super) fn apply_team(bundle: &mut ProviderBundle, name: Option<&str>) {
    if let Some(name) = name {
        bundle.provider.info.push(InfoRow {
            label: "Team".into(),
            detail: name.into(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ai(json: &str) -> Option<AiSettings> {
        ai_settings(format!(r#"{{"other":{{"big":[1,2,3]}},"aiSettings":{json}}}"#).as_bytes())
    }

    #[test]
    fn picks_the_team_the_way_cursor_does() {
        let chosen = ai(r#"{"teamId":28,"teamIds":[9,28]}"#);
        assert_eq!(active_id(chosen.as_ref(), Some(1)), Some(28));
        // A team the account left falls back to its first team.
        let left = ai(r#"{"teamId":5,"teamIds":[9,28]}"#);
        assert_eq!(active_id(left.as_ref(), None), Some(9));
        // No list yet: the chosen team as is.
        let unlisted = ai(r#"{"teamId":5}"#);
        assert_eq!(active_id(unlisted.as_ref(), None), Some(5));
        // No teams at all: no team, never a stale cached one.
        let none = ai(r#"{"teamIds":[]}"#);
        assert_eq!(active_id(none.as_ref(), Some(1)), None);
    }

    #[test]
    fn builds_without_ai_settings_use_the_cached_team() {
        assert_eq!(active_id(None, Some(7)), Some(7));
        assert_eq!(active_id(ai("{}").as_ref(), Some(7)), Some(7));
        assert_eq!(active_id(None, None), None);
    }

    #[test]
    fn a_damaged_settings_value_parses_to_nothing() {
        assert!(ai_settings(b"not json").is_none());
        assert!(ai(r#"{"teamIds":["x"]}"#).is_none());
        let empty = ai_settings(br#"{"other":1}"#).expect("no aiSettings is still a value");
        assert_eq!(active_id(Some(&empty), Some(3)), Some(3));
    }

    #[test]
    fn the_name_always_belongs_to_the_active_team() {
        let settings = ai(r#"{"teamId":28,"teamIds":[9,28]}"#);
        let visible =
            r#"{"authId":"a","teams":[{"id":9,"name":"Other"},{"id":28,"name":" Acme "}]}"#;
        let same = resolve(
            settings.as_ref(),
            Some(r#"{"teamId":28,"name":" Acme Mining "}"#),
            Some(visible),
        );
        assert_eq!(same.id, Some(28));
        assert_eq!(same.name.as_deref(), Some("Acme Mining"));
        // The cached team is another one: the name comes from the list.
        let other = resolve(
            settings.as_ref(),
            Some(r#"{"teamId":9,"name":"Other"}"#),
            Some(visible),
        );
        assert_eq!(other.name.as_deref(), Some("Acme"));
        // Not in the list either: no name rather than a wrong one.
        let unknown = resolve(
            settings.as_ref(),
            Some(r#"{"teamId":9,"name":"Other"}"#),
            None,
        );
        assert_eq!(
            unknown,
            ActiveTeam {
                id: Some(28),
                name: None
            }
        );
    }

    #[test]
    fn a_missing_or_damaged_team_cache_adds_nothing() {
        for cached in [None, Some("not json"), Some(r#"{"name":"  "}"#)] {
            let team = resolve(None, cached, Some("not json"));
            assert_eq!(team, ActiveTeam::default(), "{cached:?}");
        }
        let named = resolve(None, Some(r#"{"teamId":7,"name":" Acme Mining "}"#), None);
        assert_eq!(named.id, Some(7));
        assert_eq!(named.name.as_deref(), Some("Acme Mining"));
    }
}
