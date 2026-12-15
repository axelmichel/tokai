//! The providers a refresh reads, in panel order: one Claude Code entry per
//! account (config folder), then the other tools.

use super::claude::homes::{self, ClaudeHome};
use super::{agy, claude, codex, cursor, opencode, Collected};

#[derive(Clone)]
pub(super) enum Read {
    Plain(fn() -> Collected),
    Claude(ClaudeHome),
}

/// A provider as the panel orders it.
#[derive(Clone)]
pub(super) struct ProviderDef {
    /// Unique per entry: the kind, or `claude-code[@<key>]` for a Claude account.
    pub id: String,
    pub source: &'static str,
    pub name: &'static str,
    pub symbol: &'static str,
    pub read: Read,
}

impl ProviderDef {
    pub(super) fn plain(
        source: &'static str,
        name: &'static str,
        symbol: &'static str,
        read: fn() -> Collected,
    ) -> Self {
        Self {
            id: source.into(),
            source,
            name,
            symbol,
            read: Read::Plain(read),
        }
    }

    pub(super) fn collect(&self) -> Collected {
        match &self.read {
            Read::Plain(read) => read(),
            Read::Claude(home) => claude::collect_claude(home),
        }
    }

    /// The account folder of a Claude entry.
    pub(super) fn claude_home(&self) -> Option<&ClaudeHome> {
        match &self.read {
            Read::Claude(home) => Some(home),
            Read::Plain(_) => None,
        }
    }
}

pub(super) fn providers() -> Vec<ProviderDef> {
    let mut defs: Vec<ProviderDef> = homes::accounts()
        .into_iter()
        .map(|home| ProviderDef {
            id: home.provider_id(),
            source: "claude",
            name: "Claude Code",
            symbol: "*",
            read: Read::Claude(home),
        })
        .collect();
    defs.extend([
        ProviderDef::plain("codex", "Codex", "Cx", codex::collect_codex),
        ProviderDef::plain("cursor", "Cursor", "Cu", cursor::collect_cursor),
        ProviderDef::plain("opencode", "OpenCode", "Oc", opencode::collect_opencode),
        ProviderDef::plain("agy", "Antigravity", "Ag", agy::collect_agy),
    ]);
    defs
}
