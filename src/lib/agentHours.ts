/**
 * Working or idle, all 24 hours of a day (issue 167). Rust measures when agents work (`work.rs`): from
 * a prompt being sent to the agent's last step, its tools included. All other time is idle.
 * Pure, so `node src/lib/agentHours.check.ts` can check it.
 */
import type { SourceId, Span, ToolWork } from "./types.ts";

/** Tools whose records say when their agent worked. */
export const TIMED_TOOLS: readonly SourceId[] = ["claude", "codex", "opencode"];

export type AgentDay = {
  start: number;
  end: number;
  working: Span[];
  /** The rest of the day; today, up to now. */
  idle: Span[];
  workingSecs: number;
  /** 24 hours (23 or 25 when the clocks change); today, the time so far. */
  secs: number;
};

const total = (spans: Span[]) => spans.reduce((sum, [a, b]) => sum + b - a, 0);

/** The picked tool's work, or every tool's: agents working at the same time count once. */
export function workOf(work: ToolWork[], source: SourceId): Span[] {
  const spans = work.filter((w) => source === "all" || w.source === source).flatMap((w) => w.spans);
  const merged: Span[] = [];
  for (const [start, end] of spans.sort((a, b) => a[0] - b[0])) {
    const last = merged[merged.length - 1];
    if (last && start <= last[1]) last[1] = Math.max(last[1], end);
    else merged.push([start, end]);
  }
  return merged;
}

/** What `working` leaves of the time from `start` to `end`. */
function rest(working: Span[], start: number, end: number): Span[] {
  const edges = [start, ...working.flat(), end];
  const gaps: Span[] = [];
  for (let i = 0; i < edges.length; i += 2) if (edges[i + 1] > edges[i]) gaps.push([edges[i], edges[i + 1]]);
  return gaps;
}

/** The last `count` local days, oldest first. `spans` ascending, never overlapping. */
export function agentDays(spans: Span[], count: number, now: number): AgentDay[] {
  const today = new Date(now * 1000);
  const midnight = (ago: number) =>
    new Date(today.getFullYear(), today.getMonth(), today.getDate() - ago).getTime() / 1000;
  return Array.from({ length: count }, (_, i) => {
    const [start, end] = [midnight(count - 1 - i), midnight(count - 2 - i)];
    const until = Math.min(end, now);
    const working = spans.flatMap(([a, b]): Span[] =>
      b > start && a < until ? [[Math.max(a, start), Math.min(b, until)]] : [],
    );
    return {
      start,
      end,
      working,
      idle: rest(working, start, until),
      workingSecs: total(working),
      secs: until - start,
    };
  });
}

/** Share of the time in which an agent was working, 0–100. */
export function workingShare(days: Pick<AgentDay, "workingSecs" | "secs">[]): number {
  const secs = days.reduce((sum, d) => sum + d.secs, 0);
  return secs > 0 ? Math.round((days.reduce((sum, d) => sum + d.workingSecs, 0) / secs) * 100) : 0;
}

/** Working time a day, over the days that are over. */
export function averageDay(days: AgentDay[], now: number): number {
  const over = days.filter((d) => d.end <= now);
  return over.length ? over.reduce((sum, d) => sum + d.workingSecs, 0) / over.length : 0;
}

/** "11h 40m", "25m". */
export function hoursText(secs: number): string {
  const mins = Math.round(secs / 60);
  return mins < 60 ? `${mins}m` : `${Math.floor(mins / 60)}h ${mins % 60}m`;
}
