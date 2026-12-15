//! Which file each Auto Fix repair writes: one `settings.json` per Claude
//! Code folder (ids `claude-…@<key>` for folders other than the default),
//! and Codex's `config.toml`. Plans on text only; nothing is written here.

use super::repair::{claude, codex, repairs, Change, Repair};
use super::Inputs;

type Writer = fn(Option<&str>, &dyn Fn(&str) -> bool) -> Result<Option<String>, String>;

/// A file Auto Fix can write: its id prefix and suffix, label, and writer.
struct Target<'a> {
    prefix: &'static str,
    /// The Claude folder key ("" for the default folder and Codex).
    key: &'a str,
    label: &'a str,
    file: &'a super::ConfigFile,
    write: Writer,
}

fn targets(inputs: &Inputs) -> Vec<Target<'_>> {
    let many = inputs.claude.len() > 1;
    let mut targets: Vec<Target> = inputs
        .claude
        .iter()
        .map(|f| Target {
            prefix: "claude-",
            key: &f.key,
            label: if many { &f.label } else { "" },
            file: &f.file,
            write: claude,
        })
        .collect();
    targets.extend(inputs.codex.as_ref().map(|file| Target {
        prefix: "codex-",
        key: "",
        label: "",
        file,
        write: codex,
    }));
    targets
}

/// (`claude-context`, `<key>`) for `claude-context@<key>`.
fn split(id: &str) -> (&str, &str) {
    id.split_once('@').unwrap_or((id, ""))
}

/// Repairs that would change a file now, one per Claude folder. One that
/// cannot be planned (a broken file) stays listed, so applying it reports the error.
pub(super) fn pending(inputs: &Inputs) -> Vec<Repair> {
    let mut out = Vec::new();
    for target in targets(inputs) {
        for r in repairs()
            .into_iter()
            .filter(|r| r.id.starts_with(target.prefix))
        {
            let id = super::folder_id(&r.id, target.key);
            if plan(inputs, std::slice::from_ref(&id)).map_or(true, |c| !c.is_empty()) {
                let account_label = target.label.to_string();
                out.push(Repair {
                    id,
                    account_label,
                    ..r
                });
            }
        }
    }
    out
}

/// What the selected repairs would write. Nothing is written here.
pub(super) fn plan(inputs: &Inputs, ids: &[String]) -> Result<Vec<Change>, String> {
    let known = repairs();
    let targets = targets(inputs);
    let found = |id: &String| {
        let (base, key) = split(id);
        known.iter().any(|r| r.id == base)
            && targets
                .iter()
                .any(|t| base.starts_with(t.prefix) && t.key == key)
    };
    if let Some(bad) = ids.iter().find(|id| !found(id)) {
        return Err(format!("unknown repair {bad}"));
    }
    let mut changes = Vec::new();
    for t in targets {
        let mine: Vec<&str> = ids
            .iter()
            .map(|id| split(id))
            .filter(|(base, key)| base.starts_with(t.prefix) && *key == t.key)
            .map(|(base, _)| base)
            .collect();
        if mine.is_empty() {
            continue;
        }
        let file = t.file;
        let after = (t.write)(file.text.as_deref(), &|id| mine.contains(&id))
            .map_err(|e| format!("{}: {e}", file.path.display()))?;
        changes.extend(after.map(|after| Change {
            path: file.path.clone(),
            before: file.text.clone(),
            after,
        }));
    }
    Ok(changes)
}
