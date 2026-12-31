//! Each tool's own page for changing what Tokai only shows (#153). The panel
//! sends a tool's name, never an address, so nothing but these pages opens.

use tauri::AppHandle;

const PAGES: [(&str, &str); 5] = [
    ("claude", "https://claude.ai/settings/usage"),
    ("codex", "https://chatgpt.com/settings/usage?tab=overview"),
    ("cursor", "https://cursor.com/dashboard/billing"),
    ("opencode", "https://opencode.ai/console/go"),
    ("agy", "https://one.google.com/ai/activity"),
];

fn page(source: &str) -> Option<&'static str> {
    PAGES
        .iter()
        .find(|(tool, _)| *tool == source)
        .map(|(_, url)| *url)
}

pub(crate) fn open(app: &AppHandle, source: &str) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let url = page(source).ok_or("Tokai knows no page for this tool.")?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_tools_name_opens_a_page() {
        assert_eq!(page("claude"), Some("https://claude.ai/settings/usage"));
        for other in ["", "all", "Claude", "https://claude.ai/settings/usage"] {
            assert_eq!(page(other), None, "{other:?}");
        }
    }

    #[test]
    fn the_preview_opens_the_same_pages() {
        let preview = include_str!("../../src/lib/dashboards.ts");
        for (tool, url) in PAGES {
            assert!(url.starts_with("https://"), "{url}");
            let line = preview
                .lines()
                .find(|line| line.trim_start().starts_with(&format!("{tool}: {{")))
                .unwrap_or_default();
            assert!(line.contains(&format!("url: \"{url}\"")), "{tool}: {line}");
        }
        assert_eq!(preview.matches("url: \"").count(), PAGES.len());
    }
}
