import type { Weekly } from "../../lib/burn";
import { cadenceText, labelText } from "../../lib/i18n";
import { dateLocale } from "../../lib/language";
import { cadence } from "../../lib/trayStatus";

/** Helpers shared by the Live cards (burn gauge, quota chart). */

export const HOUR = 3600;

/** "Sun 11:54" in the user's locale, 24-hour clock. */
export function when(unixSecs: number): string {
  return new Date(unixSecs * 1000).toLocaleString(dateLocale(), {
    weekday: "short",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

/** A source's line and swatch color. New sources set `--series-<id>` beside the others. */
export const seriesColor = (source: string) => `var(--series-${source}, var(--tokai-accent))`;

/**
 * One line per limit. A source's first limit takes the source's color; its second and third
 * (Cursor's pools, drawn one by one) take hues of their own, so no two lines of one tool differ
 * only by shade. A fourth falls back to a lighter mix of the source's color.
 */
export function limitColor(limits: Weekly[], at: number): string {
  const base = seriesColor(limits[at].source);
  const nth = limits.slice(0, at).filter((w) => w.source === limits[at].source).length;
  if (nth === 0) return base;
  return nth <= 2 ? `var(--series-limit-${nth + 1})` : `color-mix(in srgb, ${base} 45%, var(--tokai-fg))`;
}

/** What the quota chart draws for one limit, as far as overlap goes. */
export type DrawnLine = {
  weekly: Weekly;
  /** The measured curve, when there is one. */
  curve: unknown[] | null;
  endAt: number | null;
  endPct: number;
};

/** Percent points and seconds closer than these land on the same pixels of the chart. */
const SAME_PCT = 1;
const SAME_TIME = HOUR;

const close = (x: number | null, y: number | null, tol: number) =>
  x === null || y === null ? x === y : Math.abs(x - y) <= tol;

/**
 * A tool's limits split by reset schedule, for the quota chart (#71): limits whose windows start
 * and end together share a chart (Cursor's two monthly pools), and a limit on another schedule
 * gets its own (Grok Bot weekly), so a week is never squeezed into a month. Chart order is kept.
 */
export function bySchedule(weeklies: Weekly[]): Weekly[][] {
  const parts: Weekly[][] = [];
  for (const w of weeklies) {
    const part = parts.find(([first]) => close(first.start, w.start, SAME_TIME) && close(first.end, w.end, SAME_TIME));
    if (part) part.push(w);
    else parts.push([w]);
  }
  return parts;
}

/** "Cursor models · Other models · monthly", "Grok Bot weekly": a schedule's chart, named once. */
export function scheduleTitle(part: Weekly[]): string {
  const labels = part.map((w) => w.limit.label);
  const kind = cadence(part[0].end - part[0].start);
  const named = kind !== null && labels.some((l) => l.toLowerCase().includes(kind));
  return [...labels.map(labelText), ...(kind && !named ? [cadenceText(kind)] : [])].join(" · ");
}

/** One window: the even-pace lines of the two limits are the same line. */
function sameWindow(a: DrawnLine, b: DrawnLine): boolean {
  return close(a.weekly.start, b.weekly.start, SAME_TIME) && close(a.weekly.end, b.weekly.end, SAME_TIME);
}

function sameLine(a: DrawnLine, b: DrawnLine): boolean {
  return (
    !a.curve &&
    !b.curve &&
    sameWindow(a, b) &&
    close(a.weekly.limit.usedPercent, b.weekly.limit.usedPercent, SAME_PCT) &&
    close(a.endAt, b.endAt, SAME_TIME) &&
    close(a.endPct, b.endPct, SAME_PCT)
  );
}

/** For each line, the lines `same` as it, itself included, in chart order. */
function groups(lines: DrawnLine[], same: (a: DrawnLine, b: DrawnLine) => boolean): number[][] {
  // A line that matches nothing, not even itself (a measured curve), leads its own group.
  const lead = lines.map((line, i) => {
    const first = lines.findIndex((other) => same(other, line));
    return first === -1 ? i : first;
  });
  return lines.map((_, i) => lines.flatMap((_, j) => (lead[j] === lead[i] ? [j] : [])));
}

/**
 * For each line, the lines drawn on the same pixels: same window, same used percent and same
 * projected end. Two Cursor pools at 2% are one visible line; the chart then stripes it in both
 * colors and the legend says so. A line with a measured curve has a shape of its own and is
 * never grouped.
 */
export const overlaps = (lines: DrawnLine[]) => groups(lines, sameLine);

/** For each line, the lines on the same window: their even-pace lines are one, striped the same way. */
export const windowMates = (lines: DrawnLine[]) => groups(lines, sameWindow);

/** Limits left off the weekly chart, by tool: "Cursor: Cursor models 3%, Other models 100%". */
export function offChartText(limits: Weekly[]): string {
  const tools = [...new Set(limits.map((w) => w.name))];
  return tools
    .map((name) => {
      const own = limits.filter((w) => w.name === name);
      return `${name}: ${own.map((w) => `${labelText(w.limit.label)} ${w.limit.usedPercent}%`).join(", ")}`;
    })
    .join(" · ");
}

/** "Codex", or "Cursor · Grok Bot weekly" when a tool's limits are drawn one by one. */
export const limitName = (w: Weekly) => (w.meterOnly ? `${w.name} · ${labelText(w.limit.label)}` : w.name);
export const limitKey = (w: Weekly) => `${w.id}:${w.limit.label}`;
