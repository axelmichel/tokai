import { invoke, isTauri } from "@tauri-apps/api/core";
import { compact } from "./history.ts";
import { t } from "./i18n.ts";
import { decimal } from "./language.ts";
import type { ActiveSession, SourceId } from "./types";

/** Longest a read may take before the card shows an error. The reader has its own, shorter deadline. */
const TIMEOUT_MS = 10_000;

/**
 * Sessions with activity in the last half hour, from the tail of each tool's
 * transcript. Tokai keeps nothing of this: it is read again on every call.
 */
export async function getActiveSessions(): Promise<ActiveSession[]> {
  if (!isTauri()) {
    const { sampleSessions } = await import("../mocks/sessions");
    return sampleSessions();
  }
  let timer = 0;
  const timeout = new Promise<never>((_, reject) => {
    timer = window.setTimeout(() => reject(new Error(t("agents.timedOut"))), TIMEOUT_MS);
  });
  try {
    const read = await Promise.race([invoke<{ sessions: ActiveSession[] }>("get_active_sessions"), timeout]);
    return read.sessions;
  } finally {
    window.clearTimeout(timer);
  }
}

/** Each session's share of the last hour's tokens, 0 to 1. */
export function burnShares(sessions: ActiveSession[]): number[] {
  const total = sessions.reduce((n, s) => n + s.hourTokens, 0);
  return sessions.map((s) => (total > 0 ? s.hourTokens / total : 0));
}

/** "now", "2m", "1.5h", "16h" for seconds. */
export function idleText(secs: number): string {
  if (secs < 60) return t("agents.now");
  if (secs < 3600) return `${Math.floor(secs / 60)}m`;
  const hours = secs / 3600;
  return `${hours < 10 ? decimal(hours, 1) : Math.round(hours)}h`;
}

/** Display names for the tools, so a session never shows a raw id ("agy"). */
export const TOOL_NAMES: Record<ActiveSession["source"], string> = {
  claude: "Claude Code",
  codex: "Codex",
  cursor: "Cursor",
  opencode: "OpenCode",
  agy: "Antigravity",
};

/** The sessions of the tool picked in Analytics' sidebar, or all of them. */
export function sessionsFor(sessions: ActiveSession[], source: SourceId): ActiveSession[] {
  return source === "all" ? sessions : sessions.filter((s) => s.source === source);
}

/**
 * What a row's burn share counts, for its tooltip. Claude Code's subagents have
 * no row of their own, so their tokens are in their session's (issue 136);
 * Codex's have one and count there.
 */
export function shareTitle(s: ActiveSession): string {
  const tokens = compact(s.hourTokens);
  if (!s.subagentCount) return t("agents.hourTokens", { tokens });
  return s.source === "claude" ? t("agents.hourTokensWith", { tokens }) : t("agents.hourTokensApart", { tokens });
}
