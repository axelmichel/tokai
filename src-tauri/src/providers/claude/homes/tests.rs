use super::*;

/// A made-up home folder under the temp dir, removed when dropped.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tokai-homes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".claude").join("projects")).unwrap();
        Self(dir)
    }

    fn folder(&self, name: &str, with: &str) -> PathBuf {
        let dir = self.0.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        match with {
            "projects" => std::fs::create_dir_all(dir.join("projects")).unwrap(),
            "json" => std::fs::write(dir.join(".claude.json"), "{}").unwrap(),
            _ => {}
        }
        dir
    }

    fn scan(&self, env: Option<PathBuf>, prefs: &ClaudeFolders) -> Vec<ClaudeHome> {
        discover(&self.0, None, env, prefs, &|_| None)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_keychain_suffix_is_claude_codes() {
    // printf '%s' /home/sam/.claude-work | shasum -a 256
    assert_eq!(key_of("/home/sam/.claude-work"), "e2f85c65");
    let home = ClaudeHome {
        dir: PathBuf::from("/home/sam/.claude-work"),
        key: "e2f85c65".into(),
        account: "e2f85c65".into(),
        label: "work".into(),
        hidden: false,
        added: false,
    };
    assert_eq!(
        home.keychain_services()[0],
        "Claude Code-credentials-e2f85c65"
    );
    assert_eq!(home.provider_id(), "claude-code@e2f85c65");
    assert_eq!(provider_id(""), "claude-code");
}

#[test]
fn finds_used_claude_folders_and_skips_look_alikes() {
    let home = Home::new("scan");
    let work = home.folder(".claude-work", "projects");
    home.folder(".claude-side", "json");
    home.folder(".claude-empty", "");
    std::fs::write(home.0.join(".claude-notes"), "not a folder").unwrap();

    let homes = home.scan(None, &ClaudeFolders::default());
    let labels: Vec<&str> = homes.iter().map(|h| h.label.as_str()).collect();
    assert_eq!(labels, ["default", "side", "work"]);
    assert!(homes[0].is_default());
    let found = homes.iter().find(|h| h.label == "work").unwrap();
    assert_eq!(found.key, key_of(&work.to_string_lossy()));
    assert_eq!(found.account, found.key);
}

#[test]
fn a_folder_named_twice_is_read_once() {
    let home = Home::new("dedupe");
    let work = home.folder(".claude-work", "projects");
    // CLAUDE_CONFIG_DIR naming a scanned folder, or the default's XDG folder.
    let homes = home.scan(Some(work), &ClaudeFolders::default());
    assert_eq!(homes.len(), 2, "{homes:?}");
    let xdg = home.folder(".config/claude", "projects");
    let homes = home.scan(Some(xdg), &ClaudeFolders::default());
    assert_eq!(homes.len(), 2, "the default already reads ~/.config/claude");
}

#[test]
fn settings_add_hide_and_name_folders() {
    let home = Home::new("prefs");
    home.folder(".claude-work", "projects");
    let elsewhere = home.folder("sync/claude-laptop", "projects");
    let shown_work = paths::shown(&home.0.join(".claude-work"));
    let prefs = ClaudeFolders {
        extra: vec![elsewhere.to_string_lossy().to_string()],
        hidden: vec![paths::shown(&home.0.join(".claude"))],
        names: [(shown_work, "Acme".to_string())].into(),
    };
    let homes = home.scan(None, &prefs);
    let rows: Vec<(&str, bool, bool)> = homes
        .iter()
        .map(|h| (h.label.as_str(), h.hidden, h.added))
        .collect();
    assert_eq!(
        rows,
        [
            ("default", true, false),
            ("Acme", false, false),
            ("laptop", false, true)
        ]
    );
}

#[test]
fn two_folders_signed_in_to_one_account_are_one_entry() {
    let home = Home::new("same");
    home.folder(".claude-a", "json");
    home.folder(".claude-b", "json");
    let same = |h: &ClaudeHome| (!h.is_default()).then(|| "acc-1".to_string());
    let homes = discover(&home.0, None, None, &ClaudeFolders::default(), &same);
    let a = homes.iter().find(|h| h.label == "a").unwrap();
    let b = homes.iter().find(|h| h.label == "b").unwrap();
    assert_eq!(a.account, a.key);
    assert_eq!(b.account, a.key, "b shows under a's entry");
}

#[test]
fn without_any_folder_the_default_still_shows_as_not_set_up() {
    let dir = std::env::temp_dir().join(format!("tokai-homes-none-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let homes = discover(&dir, None, None, &ClaudeFolders::default(), &|_| None);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(homes.len(), 1);
    assert!(homes[0].is_default());
}
