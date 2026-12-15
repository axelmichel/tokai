/**
 * Self-check for the quota chart's line colors and overlap groups.
 * Run: `node --import tsx src/features/analytics/liveShared.check.ts`.
 */
import type { Weekly } from "../../lib/burn.ts";
import {
  bySchedule,
  type DrawnLine,
  limitColor,
  offChartText,
  overlaps,
  scheduleTitle,
  windowMates,
} from "./liveShared.ts";

function check(ok: boolean, what: string) {
  if (!ok) throw new Error(`liveShared check failed: ${what}`);
}

const DAY = 86_400;
const now = 1_800_000_000;

function weekly(source: Weekly["source"], label: string, usedPercent: number, days = 30): Weekly {
  return {
    id: source,
    source,
    account: "",
    name: source,
    limit: { label, usedPercent, resetsIn: "" },
    start: now - 12 * DAY,
    end: now - 12 * DAY + days * DAY,
    meterOnly: source === "cursor",
  };
}
const line = (w: Weekly, endPct: number, curve: unknown[] | null = null): DrawnLine => ({
  weekly: w,
  curve,
  endAt: w.end,
  endPct,
});

// Colors: a tool's limits never differ only by shade, and another tool in between changes nothing.
{
  const limits = [
    weekly("cursor", "Cursor models", 2),
    weekly("codex", "Weekly limit", 40, 7),
    weekly("cursor", "Other models", 2),
    weekly("cursor", "Grok Bot weekly", 60, 7),
  ];
  const colors = limits.map((_, i) => limitColor(limits, i));
  check(colors[0] === "var(--series-cursor, var(--tokai-accent))", `first limit: the tool's color, got ${colors[0]}`);
  check(colors[1] === "var(--series-codex, var(--tokai-accent))", `another tool keeps its own color, got ${colors[1]}`);
  check(colors[2] === "var(--series-limit-2)", `second limit: its own hue, got ${colors[2]}`);
  check(colors[3] === "var(--series-limit-3)", `third limit: its own hue, got ${colors[3]}`);
  check(new Set(colors).size === 4, "four lines, four colors");
}

// Overlap: two pools on one window at the same percent are one visible line.
{
  const models = line(weekly("cursor", "Cursor models", 2), 5);
  const other = line(weekly("cursor", "Other models", 2.6), 5.8);
  const grok = line(weekly("cursor", "Grok Bot weekly", 2, 7), 5);
  const groups = overlaps([models, other, grok]);
  check(groups[0].join() === "0,1" && groups[1].join() === "0,1", `the two pools share a line, got ${groups}`);
  check(groups[2].join() === "2", "the same percent on another window is its own line");
  // Even pace depends on the window alone: the two monthly pools share it at any percent.
  const far = line(weekly("cursor", "Other models", 58), 90);
  const mates = windowMates([models, far, grok]);
  check(mates[0].join() === "0,1" && mates[2].join() === "2", `one even-pace line per window, got ${mates}`);
}
// A visible gap, in the meter or in where the projection ends, keeps the lines apart.
{
  const a = line(weekly("cursor", "Cursor models", 34), 50);
  check(overlaps([a, line(weekly("cursor", "Other models", 58), 90)])[0].length === 1, "34% and 58% are two lines");
  check(overlaps([a, line(weekly("cursor", "Other models", 34), 80)])[0].length === 1, "different projected ends");
  const early = { ...line(weekly("cursor", "Other models", 34), 50), endAt: a.weekly.end - 3 * DAY };
  check(overlaps([a, early])[0].length === 1, "running out earlier is another line");
}
// A measured curve has its own shape: never grouped, even at the same percent.
{
  const codex = line(weekly("codex", "Weekly limit", 40, 7), 80, [{ t: now, pct: 40 }]);
  const agy = line(weekly("agy", "Gemini weekly", 40, 7), 80);
  check(
    overlaps([codex, agy]).every((g) => g.length === 1),
    "a measured curve stands alone",
  );
  // All Sources: every tool with a curve. None of them shares a line with another.
  const claude = line(weekly("claude", "Weekly · all models", 74, 7), 100, [{ t: now, pct: 74 }]);
  const all = overlaps([claude, codex, { ...agy, curve: [{ t: now, pct: 40 }] }]);
  check(all.map((g) => g.join()).join(" ") === "0 1 2", `measured curves are never grouped, got ${all.join(" | ")}`);
}
// Three on one line come back as one group of three, in chart order.
{
  const three = ["A", "B", "C"].map((label) => line(weekly("cursor", label, 0), 0));
  check(
    overlaps(three).every((g) => g.join() === "0,1,2"),
    "three limits at 0% are one group",
  );
}

// Limits left off the weekly chart are named by tool, each with its percent.
{
  const off = [weekly("cursor", "Cursor models", 3), weekly("cursor", "Other models", 100)].map((w) => ({
    ...w,
    name: "Cursor",
  }));
  const text = offChartText(off);
  check(text === "Cursor: Cursor models 3%, Other models 100%", `off-chart limits by tool, got ${text}`);
}

// #71: one chart per reset schedule. Cursor's two monthly pools share one; Grok Bot's week gets its own.
{
  const models = weekly("cursor", "Cursor models", 34);
  const other = weekly("cursor", "Other models", 58);
  const grok = { ...weekly("cursor", "Grok Bot weekly", 12, 7), start: now - 4 * DAY, end: now + 3 * DAY };
  const parts = bySchedule([models, grok, other]);
  check(parts.length === 2, `two schedules, got ${parts.length}`);
  check(parts[0][0] === models && parts[0][1] === other && parts[1][0] === grok, "pools together, chart order kept");
  check(scheduleTitle(parts[0]) === "Cursor models · Other models · monthly", `title ${scheduleTitle(parts[0])}`);
  check(
    scheduleTitle(parts[1]) === "Grok Bot weekly",
    `a label that says weekly is not repeated: ${scheduleTitle(parts[1])}`,
  );
  // Reset times read a few minutes apart are still one schedule.
  const late = { ...other, end: other.end + 600 };
  check(bySchedule([models, late]).length === 1, "minutes apart: one schedule");
  // One schedule only: one chart, as before.
  check(bySchedule([models, other]).length === 1, "both pools: one chart");
  check(scheduleTitle([{ ...models, end: models.start + 14 * DAY }]) === "Cursor models", "an unusual window: no kind");
}

console.log("liveShared checks passed");
