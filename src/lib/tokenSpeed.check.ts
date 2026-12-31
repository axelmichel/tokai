/**
 * Self-check for token speed (issue 101). Run: `node src/lib/tokenSpeed.check.ts`
 * (Node 22.18+ strips the types).
 */
import { byModel } from "./history.ts";
import { IDLE_SECS, liveSpeed, modelSpeed, speedText, tokPerSec } from "./tokenSpeed.ts";
import type { ActiveSession, HourBucket } from "./types.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}

// S1: the figure and its rounding.
assert(tokPerSec(1_500, 30_000) === 50, "S1: 1,500 tokens in 30 s is 50 tok/s");
assert(tokPerSec(0, 5_000) === undefined && tokPerSec(500, 0) === undefined, "S1: no output or no time is no speed");
assert(speedText(48.26) === "48 t/s", `S1: rounded above 10, got ${speedText(48.26)}`);
assert(speedText(7.45) === "7.5 t/s" || speedText(7.45) === "7.4 t/s", "S1: one decimal below 10");
assert(speedText(undefined) === "—", "S1: a dash, never a zero");

// S2: a model's average weights by time: a short burst cannot pull it up.
const bucket = (model: string, timedOutput: number, timedMs: number): HourBucket => ({
  source: "claude",
  model,
  hour: 0,
  input: 0,
  output: timedOutput,
  cacheRead: 0,
  cacheWrite: 0,
  requests: 1,
  cents: 0,
  timedOutput,
  timedMs,
});
const [row] = byModel([bucket("opus", 25, 200), bucket("opus", 1_500, 30_000)]);
assert(row.timedOutput === 1_525 && row.timedMs === 30_200, "S2: timed sums per model");
assert(modelSpeed(row).text === "50 t/s", `S2: weighted, not the mean of 125 and 50: ${modelSpeed(row).text}`);
assert(modelSpeed(row).title.includes("End to end"), "S2: the tooltip says the figure is end to end");

// S3: old buckets (before timing) and tools without timing show a dash with the reason.
const old = { ...bucket("opus", 0, 0), timedOutput: undefined, timedMs: undefined };
assert(modelSpeed(old).text === "—", "S3: a range of untimed buckets is a dash");
assert(/no timed turn/i.test(modelSpeed(old).title), "S3: a timed tool's dash says why");
assert(/Cursor does not record/.test(modelSpeed({ source: "cursor" }).title), "S3: Cursor's dash names Cursor");

// S4: Live shows the newest turn, with its breakdown, and fades after two idle minutes.
const now = 1_800_000_000;
const session = (extra: Partial<ActiveSession>): ActiveSession => ({
  source: "claude",
  id: "s",
  title: "t",
  project: "p",
  model: "m",
  startedAt: now - 3_600,
  lastAt: now - 10,
  hourTokens: 0,
  contextTokens: 0,
  reads: 0,
  wakeups: 0,
  turns: 0,
  prompts: 0,
  subagents: [],
  subagentCount: 0,
  ...extra,
});
const busy = session({
  lastTurnTokS: 48.3,
  lastTurnOutput: 1_420,
  lastTurnMs: 29_400,
  lastTurnAt: now - 10,
  recentTokS: 61.5,
  burnPerMin: 2_840,
});
const live = liveSpeed(busy, now);
assert(live.text === "48 t/s" && !live.idle, `S4: live text ${live.text}`);
assert(live.title.includes("1,420 out in 29.4 s"), `S4: last turn breakdown: ${live.title}`);
assert(live.title.includes("Recent average: 62 t/s"), "S4: recent average");
assert(live.title.includes("2,840 tokens/min"), "S4: 5-minute burn");
const quiet = liveSpeed({ ...busy, lastTurnAt: now - IDLE_SECS - 60 }, now);
assert(quiet.idle && quiet.title.includes("Idle 3m"), `S4: idle after two minutes: ${quiet.title}`);
const agy = liveSpeed(session({ source: "agy" }), now);
assert(agy.text === "—" && agy.title.startsWith("Antigravity does not record"), "S4: Antigravity shows a dash");

if (failures.length) throw new Error(`token speed checks failed:\n${failures.join("\n")}`);
console.log("token speed checks passed");
