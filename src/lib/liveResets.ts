import type { UsageSnapshot } from "./types";

/** Seconds after a reset before reading again, so the provider's meter has turned over (#79). */
export const RESET_GRACE_SECS = 5;
/** A reset-aligned read never follows another one sooner than this, whatever a provider reports. */
export const MIN_RESET_GAP_SECS = 30;
/** Resets further out wait: a periodic refresh comes first and schedules them again. */
const HORIZON_SECS = 24 * 3600;

/** Under this many seconds left, a countdown counts seconds ("45s") instead of showing "0m" (#96). */
const SECONDS_BELOW = 60;
/** How often the shown countdowns are worked out again: every second in a limit's last minute. */
const TICK_MS = 5_000;
const LAST_MINUTE_TICK_MS = 1_000;

/**
 * "5d 17h", "2h 52m", "14m", "45s", "now": the countdown Rust writes into `resetsIn`
 * (`format_resets_in_unix`), worked out here so it can tick between reads.
 */
export function countdownText(secs: number): string {
  const whole = Math.floor(secs);
  if (whole <= 0) return "now";
  if (whole < SECONDS_BELOW) return `${whole}s`;
  const days = Math.floor(whole / 86_400);
  const hours = Math.floor((whole % 86_400) / 3600);
  const mins = Math.floor((whole % 3600) / 60);
  if (days > 0) return `${days}d ${hours}h`;
  if (hours > 0) return `${hours}h ${mins}m`;
  return `${mins}m`;
}

/**
 * Milliseconds until the countdowns should be worked out again: one second while any limit is
 * within a little over a minute of its reset, so "1m" turns into "59s" on time and the seconds
 * count down; otherwise `TICK_MS`.
 */
export function countdownTickMs(snapshot: UsageSnapshot, now: number): number {
  const soon = snapshot.providers.some((p) =>
    p.limits.some((l) => l.resetsAt && l.resetsAt > now && l.resetsAt - now <= SECONDS_BELOW + TICK_MS / 1000),
  );
  return soon ? LAST_MINUTE_TICK_MS : TICK_MS;
}

/**
 * The snapshot with every countdown worked out again for `now` from its `resetsAt`, so the
 * panel, Analytics and the tray count down between reads (#79). Limits without a reset time
 * keep the text the provider gave ("weekly", "unknown", …). Nothing is fetched.
 */
export function liveSnapshot(snapshot: UsageSnapshot, now: number): UsageSnapshot {
  if (!snapshot.providers.some((p) => p.limits.some((l) => l.resetsAt))) return snapshot;
  return {
    ...snapshot,
    providers: snapshot.providers.map((p) =>
      p.limits.some((l) => l.resetsAt)
        ? {
            ...p,
            limits: p.limits.map((l) => (l.resetsAt ? { ...l, resetsIn: countdownText(l.resetsAt - now) } : l)),
          }
        : p,
    ),
  };
}

/** Every countdown the snapshot shows, as one string: equal when nothing on screen would change. */
export function countdownsOf(snapshot: UsageSnapshot): string {
  return snapshot.providers.map((p) => p.limits.map((l) => l.resetsIn).join("\u0001")).join("\u0002");
}

/**
 * When to read again because a limit resets (#79): the soonest `resetsAt` still ahead, plus
 * `RESET_GRACE_SECS`, and never within `MIN_RESET_GAP_SECS` of the last such read. Every limit
 * of every tool that reported one counts; limits resetting together share one read. Null when
 * nothing resets within a day (the periodic refresh reschedules it later).
 */
export function nextResetRefresh(snapshot: UsageSnapshot, now: number, lastRead: number | null): number | null {
  const ahead = snapshot.providers
    .flatMap((p) => p.limits.map((l) => l.resetsAt ?? 0))
    .filter((at) => at > now && at - now <= HORIZON_SECS);
  if (!ahead.length) return null;
  const at = Math.min(...ahead) + RESET_GRACE_SECS;
  return lastRead === null ? at : Math.max(at, lastRead + MIN_RESET_GAP_SECS);
}
