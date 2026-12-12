/**
 * Self-check for live countdowns and reset-aligned reads (#79). Run: `node src/lib/liveResets.check.ts`.
 * Prints "liveResets checks passed" or throws on the first failure.
 */
import {
  countdownsOf,
  countdownText,
  countdownTickMs,
  liveSnapshot,
  MIN_RESET_GAP_SECS,
  nextResetRefresh,
  RESET_GRACE_SECS,
} from "./liveResets.ts";
import type { ProviderUsage, UsageLimit, UsageSnapshot } from "./types.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}
const now = 1_000_000;
const M = 60;
const H = 3600;
const D = 86_400;

// The same text Rust writes (format_resets_in_unix): whole minutes, rounded down.
assert(countdownText(14 * M + 59) === "14m", `14m59s: ${countdownText(14 * M + 59)}`);
assert(countdownText(2 * H + 52 * M) === "2h 52m", "2h 52m");
assert(countdownText(5 * D + 17 * H + 30 * M) === "5d 17h", "5d 17h");
assert(countdownText(0) === "now" && countdownText(-5) === "now", "a reset just passed reads now");
// The last minute counts seconds, never "0m"; 60 s is still "1m", so there is one threshold (#96).
assert(countdownText(59.9) === "59s", `59.9s: ${countdownText(59.9)}`);
assert(countdownText(45) === "45s" && countdownText(1) === "1s", "seconds in the last minute");
assert(countdownText(0.4) === "now", "under a second left reads now, not 0s");
assert(countdownText(60) === "1m" && countdownText(119) === "1m", "a minute or more: minutes");

const limit = (label: string, resetsAt: number | undefined, resetsIn = "stale"): UsageLimit => ({
  label,
  usedPercent: 40,
  resetsIn,
  resetsAt,
});
const tool = (source: ProviderUsage["source"], limits: UsageLimit[]): ProviderUsage => ({
  id: source,
  name: source,
  symbol: "",
  plan: "",
  source,
  limits,
  confidence: "high",
  status: "connected",
});
const snap = (providers: ProviderUsage[]) => ({ providers }) as unknown as UsageSnapshot;

// Countdowns tick from resetsAt; limits without one keep the provider's text.
{
  const before = snap([
    tool("codex", [limit("5-hour limit", now + 14 * M + 30, "15m"), limit("Monthly", undefined, "monthly")]),
  ]);
  const later = liveSnapshot(before, now + 10 * M);
  assert(later.providers[0].limits[0].resetsIn === "4m", `ten minutes later: ${later.providers[0].limits[0].resetsIn}`);
  assert(later.providers[0].limits[1].resetsIn === "monthly", "a limit with no reset time keeps its text");
  assert(before.providers[0].limits[0].resetsIn === "15m", "the snapshot as read is left untouched");
  const plain = snap([tool("codex", [limit("Weekly", undefined, "weekly")])]);
  assert(liveSnapshot(plain, now) === plain, "nothing to tick: the same snapshot, no redraw");
  // Within the same minute the text is the same, so the panel is not redrawn.
  assert(
    countdownsOf(liveSnapshot(before, now)) === countdownsOf(liveSnapshot(before, now + 20)),
    "20 s later, same minute: same text",
  );
  assert(
    countdownsOf(liveSnapshot(before, now)) !== countdownsOf(liveSnapshot(before, now + 40)),
    "40 s later the minute turns (14m30s left at the start): new text",
  );
}

// The issue's example: 14 minutes left on the 5-hour limit, refresh every 10 minutes.
{
  const s = snap([
    tool("codex", [limit("5-hour limit", now + 14 * M), limit("Weekly", now + 3 * D)]),
    tool("cursor", [limit("Cursor models", now + 18 * D)]),
  ]);
  assert(nextResetRefresh(s, now, null) === now + 14 * M + RESET_GRACE_SECS, "reads 5 s after the soonest reset");
}

// Limits resetting together share one read; a reset already passed is not chased.
{
  const s = snap([
    tool("cursor", [limit("Cursor models", now + H), limit("Other models", now + H), limit("Old", now - 10)]),
  ]);
  assert(nextResetRefresh(s, now, null) === now + H + RESET_GRACE_SECS, "two pools, one read");
}

// No storm: a provider that keeps reporting a reset seconds ahead is read at most every MIN_RESET_GAP_SECS.
{
  const s = snap([tool("codex", [limit("5-hour limit", now + 2)])]);
  assert(nextResetRefresh(s, now, now - 1) === now - 1 + MIN_RESET_GAP_SECS, "a read just happened: wait the gap");
}

// The clock is checked every second only while a limit is in (or about to enter) its last minute (#96).
{
  const s = (left: number) => snap([tool("codex", [limit("5-hour limit", now + left), limit("Weekly", now + 3 * D)])]);
  assert(countdownTickMs(s(14 * M), now) === 5_000, "14 minutes left: every 5 s");
  assert(countdownTickMs(s(64), now) === 1_000, "64 s left: every second, so 1m turns to 59s on time");
  assert(countdownTickMs(s(30), now) === 1_000, "30 s left: every second");
  assert(countdownTickMs(s(-3), now) === 5_000, "a reset already passed: back to 5 s");
  assert(countdownTickMs(snap([tool("codex", [limit("Weekly", undefined)])]), now) === 5_000, "no reset time");
  const last = snap([tool("codex", [limit("5-hour limit", now + 45)])]);
  assert(
    countdownsOf(liveSnapshot(last, now)) !== countdownsOf(liveSnapshot(last, now + 1)),
    "in the last minute every second is new text",
  );
  assert(liveSnapshot(last, now + 15).providers[0].limits[0].resetsIn === "30s", "45 s left, 15 s later: 30s");
}

// Nothing within a day: no timer (the periodic refresh comes first and schedules it later).
assert(nextResetRefresh(snap([tool("cursor", [limit("Monthly", now + 18 * D)])]), now, null) === null, "18 days out");
assert(nextResetRefresh(snap([tool("codex", [limit("Weekly", undefined)])]), now, null) === null, "no reset time");

if (failures.length) throw new Error(`liveResets checks failed:\n${failures.join("\n")}`);
console.log("liveResets checks passed");
