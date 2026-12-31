//! Rust's own words (tray menus, desktop and phone alerts) in the language the
//! user picked, from the same `src/locales/<language>.json` files as the panel
//! (issue 169; the page's side is `src/lib/i18n.ts`).
//!
//! The page owns the choice and sends it (`set_language`) at launch and on every
//! change. A copy is kept in the config folder, so the tray menu, built before the
//! page has loaded, opens in the right language. `tokai --json` and `--mcp` stay
//! in English: they never ask for a text.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// Each language with its texts and decimal separator. English is first: it is
/// complete, and fills what another language lacks.
const LANGUAGES: [(&str, &str, &str); 3] = [
    ("en", include_str!("../../src/locales/en.json"), "."),
    ("pt-BR", include_str!("../../src/locales/pt-BR.json"), ","),
    ("es", include_str!("../../src/locales/es.json"), ","),
];
const ENGLISH: usize = 0;

/// The chosen language's place in `LANGUAGES`; `UNREAD` until the saved choice is read.
static CHOSEN: AtomicUsize = AtomicUsize::new(UNREAD);
const UNREAD: usize = usize::MAX;

type Table = BTreeMap<String, String>;

fn table(language: usize) -> &'static Table {
    static TABLES: [OnceLock<Table>; LANGUAGES.len()] =
        [const { OnceLock::new() }; LANGUAGES.len()];
    TABLES[language].get_or_init(|| serde_json::from_str(LANGUAGES[language].1).unwrap_or_default())
}

fn path() -> Option<std::path::PathBuf> {
    crate::providers::paths::config().map(|dir| dir.join("tokai").join("language.json"))
}

fn index_of(id: &str) -> Option<usize> {
    LANGUAGES.iter().position(|(known, ..)| *known == id)
}

fn saved() -> usize {
    path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|bytes| serde_json::from_slice::<String>(&bytes).ok())
        .and_then(|id| index_of(&id))
        .unwrap_or(ENGLISH)
}

#[cfg(not(test))]
fn chosen() -> usize {
    if CHOSEN.load(Ordering::SeqCst) == UNREAD {
        // A choice the page sent meanwhile wins over the saved one.
        let _ = CHOSEN.compare_exchange(UNREAD, saved(), Ordering::SeqCst, Ordering::SeqCst);
    }
    CHOSEN.load(Ordering::SeqCst)
}

/// Remembers the page's language. False when nothing changed or Tokai does not speak it.
pub(crate) fn choose(id: &str) -> bool {
    let Some(language) = index_of(id) else {
        return false;
    };
    if CHOSEN.swap(language, Ordering::SeqCst) == language {
        return false;
    }
    if saved() != language {
        let written = path()
            .ok_or_else(|| "no folder for Tokai's files".to_string())
            .and_then(|p| {
                let bytes = serde_json::to_vec(id).map_err(|e| e.to_string())?;
                crate::providers::paths::write_private(&p, &bytes)
            });
        if let Err(err) = written {
            log!("[tokai] language not saved: {err}");
        }
    }
    true
}

pub(crate) fn is_english() -> bool {
    chosen() == ENGLISH
}

/// The text for `key` with its `{values}` filled in. A value is put in as it is,
/// so a session title that holds braces stays whole.
pub(crate) fn t(key: &str, values: &[(&str, &dyn Display)]) -> String {
    let find = |language: usize| table(language).get(key);
    let Some(text) = find(chosen()).or_else(|| find(ENGLISH)) else {
        return key.to_string();
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some((before, name, after)) = next_value(rest) {
        out.push_str(before);
        match values.iter().find(|(n, _)| *n == name) {
            Some((_, value)) => out.push_str(&value.to_string()),
            None => out.push_str(&format!("{{{name}}}")),
        }
        rest = after;
    }
    out + rest
}

/// `text` split at its first `{name}`: what stands before it, the name, and the rest.
fn next_value(text: &str) -> Option<(&str, &str, &str)> {
    let (before, rest) = text.split_once('{')?;
    let (name, after) = rest.split_once('}')?;
    Some((before, name, after))
}

/// A number with one decimal, written the language's way ("2.5", "2,5").
pub(crate) fn decimal(n: f64) -> String {
    format!("{n:.1}").replace('.', LANGUAGES[chosen()].2)
}

/// A limit's or reset's name, which snapshots keep in English ("Weekly limit",
/// "Fable weekly"), as the panel shows it (`labelText`). Other names stay as they are.
pub(crate) fn label(written: &str) -> String {
    let mut known: Vec<_> = table(ENGLISH)
        .iter()
        .filter(|(key, _)| key.starts_with("label."))
        .collect();
    known.sort_by_key(|(_, text)| std::cmp::Reverse(text.len()));
    for (key, text) in known {
        if let Some(found) = values_in(text, written) {
            let values: Vec<(&str, &dyn Display)> = found
                .iter()
                .map(|(name, value)| (*name, value as &dyn Display))
                .collect();
            return t(key, &values);
        }
    }
    written.to_string()
}

/// The `{values}` that turn `template` into `written`, or None when it is another
/// text. A `{count}` is only digits, so other text cannot pass for one.
fn values_in<'a>(template: &'a str, written: &'a str) -> Option<Vec<(&'a str, &'a str)>> {
    let Some((before, name, after)) = next_value(template) else {
        return (template == written).then(Vec::new);
    };
    let written = written.strip_prefix(before)?;
    let literal = after.split('{').next().unwrap_or_default();
    written.rmatch_indices(literal).find_map(|(at, _)| {
        let value = &written[..at];
        let fits =
            !value.is_empty() && (name != "count" || value.bytes().all(|b| b.is_ascii_digit()));
        let mut more = fits.then(|| values_in(after, &written[at..])).flatten()?;
        more.insert(0, (name, value));
        Some(more)
    })
}

#[cfg(test)]
thread_local! {
    static IN_TEST: std::cell::Cell<usize> = const { std::cell::Cell::new(ENGLISH) };
}

/// Tests run side by side: each speaks English unless it picks a language for itself.
#[cfg(test)]
fn chosen() -> usize {
    IN_TEST.get()
}

#[cfg(test)]
pub(crate) fn speak(id: &str) {
    IN_TEST.set(index_of(id).expect("a language Tokai speaks"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_file_reads() {
        for (language, (id, ..)) in LANGUAGES.iter().enumerate() {
            assert!(table(language).contains_key("tray.show"), "{id}");
        }
    }

    #[test]
    fn values_are_filled_in_once() {
        let text = t(
            "alert.spike",
            &[("tool", &"Codex"), ("session", &"fix {tool} names")],
        );
        assert_eq!(text, "Codex burn spike: fix {tool} names");
        assert_eq!(t("tray.update", &[]), "Update to {version}…");
        assert_eq!(t("no.such.text", &[]), "no.such.text");
    }

    #[test]
    fn limit_names_follow_the_language_and_unknown_ones_stay() {
        for name in [
            "Weekly limit",
            "Fable weekly",
            "5-hour limit",
            "Weekly · all models",
        ] {
            assert_eq!(label(name), name);
        }
        speak("pt-BR");
        assert_eq!(label("Weekly limit"), "Limite semanal");
        assert_eq!(label("Fable weekly"), "Fable semanal");
        assert_eq!(label("5-hour limit"), "Limite de 5 horas");
        assert_eq!(label("Weekly · all models"), "Semanal · todos");
        assert_eq!(
            label("GPT 5 Codex Spark · 5-hour"),
            "GPT 5 Codex Spark · 5 horas"
        );
        assert_eq!(label("A new model"), "A new model");
        assert_eq!(decimal(2.46), "2,5");
        speak("es");
        assert_eq!(label("Full reset"), "Reinicio completo");
        assert_eq!(t("tray.quit", &[]), "Salir de Tokai");
    }
}
