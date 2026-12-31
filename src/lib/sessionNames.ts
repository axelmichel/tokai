import { t } from "./i18n.ts";
import type { ActiveSession } from "./types";

/**
 * Names the user gave sessions in Tokai, kept in this window's localStorage.
 * They win over the tool's own name (Codex thread name, Claude /rename) and
 * never write back to the tool. Pure helpers plus two thin storage calls, so
 * `sessionNames.check.ts` can run under node.
 */
export type SessionNames = Record<string, string>;

const KEY = "tokai.sessionNames.v1";
/** Names kept at most; the oldest drop out first. */
const MAX_NAMES = 200;

export const sessionKey = (s: Pick<ActiveSession, "source" | "id">) => `${s.source}:${s.id}`;

/** What Rust calls a session with no name of its own. */
const UNTITLED = "Untitled session";

/** The name to show: the user's own, else the tool's title. */
export function displayTitle(s: ActiveSession, names: SessionNames): string {
  return names[sessionKey(s)] ?? (s.title === UNTITLED ? t("agents.untitled") : s.title);
}

/** A copy of `names` with `key` renamed; a blank name drops the user's name. */
export function rename(names: SessionNames, key: string, name: string): SessionNames {
  const { [key]: _old, ...rest } = names;
  const trimmed = name.trim().slice(0, 80);
  if (!trimmed) return rest;
  const next = { ...rest, [key]: trimmed };
  const keys = Object.keys(next);
  return keys.length > MAX_NAMES ? Object.fromEntries(keys.slice(-MAX_NAMES).map((k) => [k, next[k]])) : next;
}

export function loadNames(): SessionNames {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return parsed && typeof parsed === "object" ? (parsed as SessionNames) : {};
  } catch {
    return {};
  }
}

export function storeNames(names: SessionNames): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(names));
  } catch {
    // A full or blocked storage only loses the name, never the session.
  }
}
