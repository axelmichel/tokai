import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import type { ClaudeFolderPrefs, ClaudeFolderRow } from "./types";
import { isBrowserPreview } from "./usage";

/**
 * Claude Code config folders, one per Claude account (Settings → Claude Code
 * accounts). Rust finds them and keeps what the user adds, hides and names in
 * `<config>/tokai/claude-accounts.json`.
 */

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
