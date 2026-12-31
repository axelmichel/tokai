import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import { isBrowserPreview } from "./usage";

/**
 * Claude Code config folders, one per Claude account (Settings → Claude Code
 * accounts). Rust finds them and keeps what the user adds, hides and names in
 * `<config>/tokai/claude-accounts.json`.
 */

/** A Claude Code folder as Settings lists it (Rust `claude::folders::FolderRow`). */
export type ClaudeFolderRow = {
  /** Home shown as `~`: the key in the saved settings. */
  path: string;
  label: string;
  /** The user's own name for it, or "". */
  name: string;
  hidden: boolean;
  /** Added in Settings rather than found. */
  added: boolean;
  isDefault: boolean;
  /** Signed in to the same account as this folder (its label): its tokens count there. */
  sameAs: string | null;
};

/** What Settings saves for Claude Code folders (Rust `claude::folders::ClaudeFolders`). */
export type ClaudeFolderPrefs = { extra: string[]; hidden: string[]; names: Record<string, string> };

export async function getClaudeFolders(): Promise<ClaudeFolderRow[]> {
  if (isBrowserPreview) {
    const { sampleClaudeFolders } = await import("../mocks/claudeFolders");
    return sampleClaudeFolders();
  }
  return invoke<ClaudeFolderRow[]>("get_claude_folders");
}

/** What Settings saves for these rows. */
export function prefsOf(rows: readonly ClaudeFolderRow[]): ClaudeFolderPrefs {
  return {
    extra: rows.filter((r) => r.added).map((r) => r.path),
    hidden: rows.filter((r) => r.hidden).map((r) => r.path),
    names: Object.fromEntries(rows.filter((r) => r.name.trim()).map((r) => [r.path, r.name.trim()])),
  };
}

/** Saves, refreshes the snapshot so the panel follows, and returns the folders as listed now. */
export async function setClaudeFolders(prefs: ClaudeFolderPrefs): Promise<ClaudeFolderRow[]> {
  const rows = await invoke<ClaudeFolderRow[]>("set_claude_folders", { prefs });
  await emit("tray-refresh");
  return rows;
}
