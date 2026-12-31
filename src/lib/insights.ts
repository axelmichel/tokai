import { t } from "./i18n.ts";
import type { ActivitySlot, LeakSession, UsageHistory } from "./types";

/**
 * Agent peaks and the history leak ranking, ported from Token Furnace
 * (PRD-028, `core/analyze/issues.ts`). Pure, so
 * `node src/lib/insights.check.ts` can check it.
 */

export type LeakKind = LeakSession["kinds"][number];

/** `say` is `english` in an agent's prompt. */
export const leakTitle = (kind: LeakKind, say = t): string => say(`leak.title.${kind}`);

/** What one session measured for a leak, in a few words. */
export function leakMeasure(s: LeakSession, kind: LeakKind, say = t): string {
  switch (kind) {
    case "context":
      return say("leak.measure.context", { context: Math.round(s.peakContext / 1000) });
    case "reads":
      return say("leak.measure.reads", { count: s.reads });
    case "wakeups":
      return say("leak.measure.wakeups", { count: s.wakeups });
    case "loop":
      return say("leak.measure.loop", { count: s.turns, prompts: s.prompts });
  }
}

export type LeakIssue = {
  source: LeakSession["source"];
  kind: LeakKind;
  /** Largest weight first. */
  sessions: LeakSession[];
  /** Part of every session's weighted tokens in range, 0–1. */
  share: number;
};

/** Flagged sessions grouped per tool and leak, the largest share of tokens first. */
export function leakIssues(history: Pick<UsageHistory, "leaks" | "leakWeight">): LeakIssue[] {
  const groups = new Map<string, LeakIssue>();
  for (const s of history.leaks ?? []) {
    for (const kind of s.kinds) {
      const key = `${s.source}:${kind}`;
      const issue = groups.get(key) ?? { source: s.source, kind, sessions: [], share: 0 };
      issue.sessions.push(s);
      issue.share += s.weight / Math.max(history.leakWeight ?? 0, 1);
      groups.set(key, issue);
    }
  }
  return [...groups.values()].sort((a, b) => b.share - a.share);
}

/** Local midnight of the day `unixSecs` falls in, unix seconds. */
function dayOf(unixSecs: number): number {
  const d = new Date(unixSecs * 1000);
  d.setHours(0, 0, 0, 0);
  return d.getTime() / 1000;
}

export type Peaks = {
  /** Most sessions active at once on each local day from `from`, days with none at 0. */
  days: { day: number; peak: number }[];
  /** The highest slot in range, or null with no activity. */
  top: ActivitySlot | null;
};

/** Daily peaks of the agents running at the same time, from `from` to `now` (unix seconds). */
export function dailyPeaks(activity: ActivitySlot[], from: number, now: number): Peaks {
  const peaks = new Map<number, number>();
  let top: ActivitySlot | null = null;
  for (const a of activity) {
    if (a.slot < from || a.slot > now) continue;
    const day = dayOf(a.slot);
    peaks.set(day, Math.max(peaks.get(day) ?? 0, a.sessions));
    if (!top || a.sessions > top.sessions) top = a;
  }
  const days: Peaks["days"] = [];
  const d = new Date(dayOf(from) * 1000);
  for (; d.getTime() / 1000 <= now; d.setDate(d.getDate() + 1)) {
    const day = d.getTime() / 1000;
    days.push({ day, peak: peaks.get(day) ?? 0 });
  }
  return { days, top };
}
