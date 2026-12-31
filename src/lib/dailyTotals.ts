/**
 * Long ranges (90D, 12M, 24M; issue 154) are drawn from daily totals, because
 * Claude Code deletes its transcripts after 30 days. Rust keeps them
 * (`history/daily.rs`); this turns them into buckets the charts already take.
 */
import { invoke } from "@tauri-apps/api/core";
import { createSignal } from "solid-js";
import { t } from "./i18n.ts";
import type { DayTotals, HourBucket, SourceId } from "./types";

type ProviderSource = Exclude<SourceId, "all">;

/** How far one tool's older records are read; Cursor's come month by month. */
export type FillStep = { source: ProviderSource; done: number; total: number };

/** Changes when the saved totals are deleted, so an open chart reads them again. */
const [deletions, setDeletions] = createSignal(0);

export { deletions };

/** Settings → Your data → Delete. */
export async function deleteDailyTotals(): Promise<void> {
  await invoke("delete_daily_totals");
  setDeletions((n) => n + 1);
}

/** Half a chart slot (`SLOT` in history.ts): a bucket's middle decides its day. */
const HALF_SLOT = 450;

/** Each day's totals as one bucket in the middle of that day. */
export function dayBuckets(days: DayTotals[]): HourBucket[] {
  const noons = new Map<string, number>();
  return days.map(({ day, cents, ...row }) => {
    let noon = noons.get(day);
    if (noon === undefined) {
      const [y, m, d] = day.split("-").map(Number);
      noon = Math.floor(new Date(y, m - 1, d, 12).getTime() / 1000);
      noons.set(day, noon);
    }
    return { ...row, cents: cents ?? 0, hour: noon - HALF_SLOT };
  });
}

/** Each source's first bucket with usage, for the sources whose records begin inside the range. */
export function recordStarts(
  buckets: HourBucket[],
  sources: ProviderSource[],
  since: number,
): { source: ProviderSource; at: number }[] {
  const first = new Map<ProviderSource, number>();
  for (const b of buckets) first.set(b.source, Math.min(first.get(b.source) ?? Number.POSITIVE_INFINITY, b.hour));
  // A week without use at the start of a range is not a missing record.
  const late = since + 7 * 86_400;
  return sources.flatMap((source) => {
    const at = first.get(source);
    return at !== undefined && at >= late ? [{ source, at }] : [];
  });
}

/** "Reading older records: Claude Code, Cursor (5 of 25 months)", or null when nothing is left to read. */
export function fillText(steps: FillStep[], names: Record<ProviderSource, string>): string | null {
  const left = steps.filter((s) => s.done < s.total);
  if (!left.length) return null;
  const tools = left.map((s) =>
    s.total > 1 ? t("long.months", { tool: names[s.source], done: s.done, total: s.total }) : names[s.source],
  );
  return t("long.reading", { tools: tools.join(", ") });
}
