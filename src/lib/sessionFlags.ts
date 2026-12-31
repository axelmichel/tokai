import { t } from "./i18n.ts";
import type { ActiveSession } from "./types";

/**
 * Warning flags for the Active agents card, ported from Token Furnace
 * (`core/analyze/flags.ts`). Pure, so
 * `node src/lib/sessionFlags.check.ts` can check it.
 */

/**
 * Context size worth compacting at, per tool. These are Token Furnace's
 * targets, not model limits: every turn re-reads the whole context, so a turn
 * at 500k costs about five times a turn at 100k. Cursor reports no sessions.
 */
export const CONTEXT_TARGET: Partial<Record<ActiveSession["source"], number>> = {
  claude: 400_000,
  codex: 300_000,
  opencode: 128_000,
  agy: 256_000,
};

/** A session older than this is carrying many unrelated tasks. */
export const LONG_LIVED_HOURS = 12;
/** File and log reads the session ran itself instead of sending to a cheap reader. */
export const CALLER_READS = 100;
/** Teammate, task and cross-session messages: each one is a full-context turn. */
export const WAKEUPS = 50;
/** Turns per human prompt that mark an autonomous loop with no stop condition. */
export const TURNS_PER_PROMPT = 200;

/** One warning: its kind, and the numbers its texts name. */
export type SessionFlag = {
  kind: "context" | "long-lived" | "reads" | "wakeups" | "loop";
  values: Record<string, number>;
};

/** Short chip text. `say` is `english` in an agent's prompt. */
export const flagLabel = (flag: SessionFlag, say = t): string => say(`flag.label.${flag.kind}`);

/** Why it costs tokens and what to do, for the tooltip. */
export const flagHint = (flag: SessionFlag, say = t): string => say(`flag.hint.${flag.kind}`, flag.values);

/** The flags for one session at `nowSecs`. A context exactly at its target is within target. */
export function sessionFlags(s: ActiveSession, nowSecs: number): SessionFlag[] {
  const flags: SessionFlag[] = [];
  const target = CONTEXT_TARGET[s.source];
  if (target && s.contextTokens > target) {
    const context = Math.round(s.contextTokens / 1000);
    flags.push({ kind: "context", values: { context, target: target / 1000 } });
  }
  const hours = (nowSecs - s.startedAt) / 3600;
  if (hours >= LONG_LIVED_HOURS) {
    flags.push({ kind: "long-lived", values: { hours: Math.round(hours), max: LONG_LIVED_HOURS } });
  }
  if (s.reads >= CALLER_READS) flags.push({ kind: "reads", values: { count: s.reads } });
  if (s.wakeups >= WAKEUPS) flags.push({ kind: "wakeups", values: { count: s.wakeups } });
  if (s.turns / Math.max(s.prompts, 1) >= TURNS_PER_PROMPT) {
    flags.push({ kind: "loop", values: { count: s.turns, prompts: s.prompts } });
  }
  return flags;
}
