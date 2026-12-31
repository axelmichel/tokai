/**
 * Self-check for when the panel reads again outside the user's interval (issue 145). Run:
 * `node src/lib/readAgain.check.ts` (Node 22.18+ strips the types).
 */

import { offlineRetryMs, sleptBetween, WAKE_TICK_MS } from "./readAgain.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}

const FIVE_MIN = 300_000;
assert(offlineRetryMs(0, FIVE_MIN) === 30_000, "the first retry after no connection is not 30 s");
assert(offlineRetryMs(1, FIVE_MIN) === 60_000, "retries do not back off");
assert(offlineRetryMs(2, FIVE_MIN) === 120_000, "retries do not keep backing off");
assert(offlineRetryMs(9, FIVE_MIN) === FIVE_MIN, "a retry waits past the user's interval");
assert(
  offlineRetryMs(0, 60_000) === 30_000 && offlineRetryMs(3, 60_000) === 60_000,
  "a 1-minute interval caps retries",
);

const t = 1_000_000;
assert(!sleptBetween(t, t + WAKE_TICK_MS), "an on-time tick looks like a sleep");
assert(!sleptBetween(t, t + 2 * 60_000), "a throttled hidden-window tick looks like a sleep");
assert(sleptBetween(t, t + 15 * 3_600_000), "15 hours of hibernation went unnoticed");

if (failures.length) throw new Error(`readAgain checks failed:\n${failures.join("\n")}`);
console.log("readAgain checks passed");
