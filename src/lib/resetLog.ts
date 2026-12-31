/**
 * What each limit had left at each reset (issue 168). Rust notes the last reading of every window
 * (`reset_log.rs`); this lines them up per limit, with a gap where nobody was looking.
 * Pure, so `node src/lib/resetLog.check.ts` can check it.
 */
import { t } from "./i18n.ts";
import { resetTime } from "./resetClock.ts";
import type { ProviderUsage, ResetWindow, SourceId } from "./types.ts";
import { isMoney } from "./useFirst.ts";

const DAY = 86_400;
/** Resets drawn per limit. */
export const SHOWN = 12;
/** A reading this close to the reset (share of the window) says what was left at it. */
const CLOSE = 0.05;

export type ResetSlot =
  | { kind: "read" | "early"; window: ResetWindow; left: number }
  /** A reset between two others, or since the last one, that Tokai did not see. */
  | { kind: "unknown"; resetsAt: number };

export type ResetSeries = {
  source: ResetWindow["source"];
  label: string;
  windowSecs: number;
  slots: ResetSlot[];
  /** Mean % left over the slots read close to their reset; null when there is none. */
  average: number | null;
  /** How many slots that mean is over. */
  read: number;
};

function slotOf(window: ResetWindow): ResetSlot {
  const close = window.resetsAt - window.seenAt <= window.windowSecs * CLOSE;
  return { kind: close ? "read" : "early", window, left: Math.max(0, 100 - window.usedPercent) };
}

/** Whole windows missing between two resets. Short windows start on use, so a gap there is only idle time. */
function missing(from: number, to: number, windowSecs: number): ResetSlot[] {
  if (windowSecs < DAY) return [];
  const count = Math.min(SHOWN, Math.round((to - from) / windowSecs) - 1);
  return Array.from({ length: Math.max(0, count) }, (_, i) => ({
    kind: "unknown" as const,
    resetsAt: to - (count - i) * windowSecs,
  }));
}

/** One limit's resets, oldest first. */
function series(windows: ResetWindow[], now: number): ResetSeries {
  const sorted = [...windows].sort((a, b) => a.resetsAt - b.resetsAt);
  const last = sorted[sorted.length - 1];
  const all = sorted.flatMap((w, i) => [
    ...(i ? missing(sorted[i - 1].resetsAt, w.resetsAt, w.windowSecs) : []),
    slotOf(w),
  ]);
  // Resets since the last row: the window running now ends less than one window from now.
  const since = Math.floor((now - last.resetsAt) / last.windowSecs);
  if (since > 0) all.push(...missing(last.resetsAt, last.resetsAt + (since + 1) * last.windowSecs, last.windowSecs));
  const slots = all.slice(-SHOWN);
  const read = slots.flatMap((s) => (s.kind === "read" ? [s.left] : []));
  return {
    source: last.source,
    label: last.label,
    windowSecs: last.windowSecs,
    slots,
    average: read.length ? Math.round(read.reduce((a, b) => a + b, 0) / read.length) : null,
    read: read.length,
  };
}

/** Every limit with a reset on record, for the picked source: tools in their usual order, longest window first. */
export function resetSeries(
  log: ResetWindow[],
  source: SourceId,
  order: readonly ResetWindow["source"][],
  now = Date.now() / 1000,
): ResetSeries[] {
  const groups = new Map<string, ResetWindow[]>();
  for (const w of log) {
    if (source !== "all" && w.source !== source) continue;
    const key = `${w.source}\u0000${w.label}`;
    groups.set(key, [...(groups.get(key) ?? []), w]);
  }
  return [...groups.values()]
    .map((windows) => series(windows, now))
    .sort((a, b) => order.indexOf(a.source) - order.indexOf(b.source) || b.windowSecs - a.windowSecs);
}

/** "2d", "5h", "20m": how long before its reset a window was last read. */
function spanBefore(secs: number): string {
  if (secs >= DAY) return `${Math.round(secs / DAY)}d`;
  if (secs >= 3600) return `${Math.round(secs / 3600)}h`;
  return `${Math.max(1, Math.round(secs / 60))}m`;
}

export function slotTitle(slot: ResetSlot, now = Date.now() / 1000): string {
  if (slot.kind === "unknown") return t("resetLog.unseen", { when: resetTime(slot.resetsAt, now) });
  const { resetsAt, seenAt, usedPercent } = slot.window;
  const [when, left] = [resetTime(resetsAt, now), slot.left];
  if (slot.kind === "read") return t("resetLog.read", { when, left, used: usedPercent });
  return t("resetLog.early", { when, left, time: spanBefore(resetsAt - seenAt) });
}

/** The soonest reset still ahead that will give a limit its first column: what an empty card says to expect. */
export function firstReset(providers: ProviderUsage[], now = Date.now() / 1000) {
  const ahead = providers.flatMap((p) =>
    p.limits.flatMap((l) =>
      !isMoney(l) && l.resetsAt && l.resetsAt > now && (l.windowSecs ?? 0) >= DAY
        ? [{ source: p.source, label: l.label, at: l.resetsAt }]
        : [],
    ),
  );
  return ahead.sort((a, b) => a.at - b.at)[0] ?? null;
}
