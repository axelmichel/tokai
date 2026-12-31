/**
 * Self-check for what was left at each reset (issue 168). Run: `node src/lib/resetLog.check.ts`.
 * Prints "resetLog checks passed" or throws on the first failure.
 */
import { firstReset, resetSeries, SHOWN, slotTitle } from "./resetLog.ts";
import type { ProviderUsage, ResetWindow } from "./types.ts";

function same(got: unknown, want: unknown, what: string) {
  const [a, b] = [JSON.stringify(got), JSON.stringify(want)];
  if (a !== b) throw new Error(`${what}: got ${a}, want ${b}`);
}

const DAY = 86_400;
const WEEK = 7 * DAY;
// An hour after the reset of week 100.
const NOW = 100 * WEEK + 3600;

const weekly = (week: number, usedPercent: number, seenBefore = 600): ResetWindow => ({
  source: "codex",
  label: "Weekly limit",
  resetsAt: week * WEEK,
  windowSecs: WEEK,
  usedPercent,
  seenAt: week * WEEK - seenBefore,
});
const rows = (log: ResetWindow[], source: "all" | "claude" = "all") =>
  resetSeries(log, source, ["claude", "codex"], NOW);
const kinds = (log: ResetWindow[]) => rows(log)[0].slots.map((s) => s.kind);

// The average is over readings close to the reset; one three days early only says "at most".
const [mixed] = rows([weekly(98, 80), weekly(99, 60), weekly(100, 10, 3 * DAY)]);
same([mixed.average, mixed.read], [30, 2], "average and what it is over");
same(kinds([weekly(99, 60), weekly(100, 10, 3 * DAY)]), ["read", "early"], "an early reading");
same(rows([weekly(100, 10, 3 * DAY)])[0].average, null, "no average from early readings alone");

// A reset nobody saw is a gap, never a figure: between two rows, and since the last one.
same(kinds([weekly(97, 50), weekly(100, 50)]), ["read", "unknown", "unknown", "read"], "gap between rows");
same(kinds([weekly(97, 50)]), ["read", "unknown", "unknown", "unknown"], "gap since the last row");
same(kinds([weekly(100, 50)]), ["read"], "the window running now is not a gap");

// A 5-hour window starts on use, so the time between two is only idle time.
const five = (at: number): ResetWindow => ({
  ...weekly(100, 40),
  label: "5-hour limit",
  windowSecs: 5 * 3600,
  resetsAt: at,
  seenAt: at - 60,
});
same(kinds([five(NOW - 9 * DAY), five(NOW - DAY)]), ["read", "read"], "idle time between short windows");

// Limits never mix, and only the latest resets show.
const fable: ResetWindow = { ...weekly(100, 20), source: "claude", label: "Fable weekly" };
const many = [...Array.from({ length: 30 }, (_, i) => weekly(71 + i, i)), fable];
same(
  rows(many).map((s) => [s.label, s.slots.length]),
  [
    ["Fable weekly", 1],
    ["Weekly limit", SHOWN],
  ],
  "one row per limit",
);
same(rows(many, "claude").length, 1, "only the picked tool");

// The tip says how sure its figure is.
const tip = (w: ResetWindow) => slotTitle(rows([w])[0].slots[0], NOW).split(" · ")[1];
same(tip(weekly(100, 78)), "22% left, 78% used", "a close reading");
same(tip(weekly(100, 60, 2 * DAY)), "at most 40% left (last read 2d before)", "an early reading");
same(slotTitle({ kind: "unknown", resetsAt: NOW - WEEK }, NOW).split(" · ")[1], "Tokai was not running", "a gap");

// An empty card names the first reset to come, never a wallet or a 5-hour window.
const limit = (label: string, at: number, windowSecs: number, detail: string | null = null) => ({
  label,
  usedPercent: 1,
  resetsIn: "",
  detail,
  resetsAt: at,
  windowSecs,
});
const cursor = {
  source: "cursor",
  limits: [
    limit("On-demand", NOW + 10, 30 * DAY, "$1 / $5"),
    limit("5-hour limit", NOW + 20, 18_000),
    limit("Weekly", NOW + 30, WEEK),
  ],
} as unknown as ProviderUsage;
same(firstReset([cursor], NOW)?.label, "Weekly", "first reset to come");
same(firstReset([], NOW), null, "no limits, no promise");

console.log("resetLog checks passed");
