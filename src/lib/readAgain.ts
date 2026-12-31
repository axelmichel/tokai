/**
 * When the panel reads again outside the user's interval (issue 145): soon after a read that found no
 * connection, and shortly after the computer wakes or the network comes back. A computer woken from
 * sleep runs its overdue reads at once, often before Wi-Fi is back, and the next one would wait a
 * whole interval. No imports, so the unit check runs it in Node.
 */

/** The first read after one that found no connection; each further one waits twice as long. */
const OFFLINE_RETRY_MS = 30_000;
/** How often the panel looks at the clock for a sleep its timers did not see. */
export const WAKE_TICK_MS = 30_000;
/** A tick this late means the computer slept: a hidden window may run timers only once a minute. */
const SLEPT_AFTER_MS = 3 * 60_000;
/** The wait after a wake or a network change before reading: the connection is often still settling. */
export const SETTLE_MS = 5_000;

/** The wait before the next read after `attempt` reads in a row found no connection; never past the interval. */
export function offlineRetryMs(attempt: number, refreshMs: number): number {
  return Math.min(OFFLINE_RETRY_MS * 2 ** attempt, refreshMs);
}

/** Whether the clock moved so much more than a tick that the computer slept in between. */
export function sleptBetween(lastTickMs: number, nowMs: number): boolean {
  return nowMs - lastTickMs > SLEPT_AFTER_MS;
}
