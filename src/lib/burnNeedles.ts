import { type Burn, burnAverage, burnNow, liveLimits, type Weekly } from "./burn.ts";
import type { HourBucket, ProviderUsage, SourceId } from "./types";

/**
 * Analytics → Live with All Sources: which needle each tool gets on the shared burn gauge, and
 * where it points (issue 187). Tools reset at different times, so the scale is how many times its own
 * sustainable pace a tool burns, never %/h. Pure functions, checked by `burnNeedles.check.ts`.
 */

/** Why a tool has no needle: its limit is spent, nothing is used yet, no tokens to measure with, no window at all. */
export type NoNeedle = "reached" | "unused" | "unmeasured" | "none";

export type ToolBurn = { source: Exclude<SourceId, "all">; name: string } & (
  | { weekly: Weekly; burn: Burn; multiple: number }
  /** `weekly` only when one limit is the reason (the spent one). */
  | { weekly: Weekly | null; burn: null; why: NoNeedle }
);

/** One limit's burn: the last hour's, or the average since the window began for a meter-only limit. */
export const burnOf = (w: Weekly, buckets: HourBucket[], now: number): Burn | null =>
  w.meterOnly ? burnAverage(w, now) : burnNow(buckets, w, now);

/** A tool's needle: of its limits, the one burning fastest against its pace. */
function toolBurn(provider: ProviderUsage, buckets: HourBucket[], now: number): ToolBurn {
  const { source, name } = provider;
  const limits = liveLimits(provider);
  const measured = limits.flatMap((weekly) => {
    const burn = burnOf(weekly, buckets, now);
    return burn && burn.multiple !== null ? [{ weekly, burn, multiple: burn.multiple }] : [];
  });
  if (measured.length) {
    return { source, name, ...measured.reduce((top, m) => (m.multiple > top.multiple ? m : top)) };
  }
  const spent = limits.find((w) => w.limit.usedPercent >= 100);
  if (spent) return { source, name, weekly: spent, burn: null, why: "reached" };
  const used = limits.some((w) => w.limit.usedPercent > 0);
  return { source, name, weekly: null, burn: null, why: !limits.length ? "none" : used ? "unmeasured" : "unused" };
}

/** Every tool for the shared gauge, in the order given; null when at most one has a limit to show: the single gauge's job. */
export function toolBurns(providers: ProviderUsage[], buckets: HourBucket[], now: number): ToolBurn[] | null {
  if (providers.filter((p) => liveLimits(p).length > 0).length < 2) return null;
  return providers.map((p) => toolBurn(p, buckets, now));
}

/** The arc's right end, in times the sustainable pace. */
export const SCALE_END = 10;

/**
 * Where `multiple` sits on the arc, 0 (left) to 1 (right). The sustainable pace, 1×, is always
 * the top of the arc. The left half is even; the right half is logarithmic, so one tool at many
 * times its pace leaves the others room. Past the end stops at the end.
 */
export function scalePosition(multiple: number): number {
  if (multiple <= 1) return Math.max(0, multiple) / 2;
  return Math.min(1, 0.5 + Math.log(multiple) / Math.log(SCALE_END) / 2);
}

/** Needles closer than this share of the arc (about 6°) would hide each other's tips. */
const CLOSE = 0.035;

/**
 * How many steps each needle is shortened by, so needles that point (almost) the same way each
 * keep a visible tip: 0 for a needle with room, 1 for the next one beside it, and so on.
 */
export function needleSteps(positions: number[]): number[] {
  const steps: number[] = [];
  for (const [i, at] of positions.entries()) {
    const taken = steps.filter((_, j) => j < i && Math.abs(positions[j] - at) < CLOSE);
    let step = 0;
    while (taken.includes(step)) step++;
    steps.push(step);
  }
  return steps;
}
