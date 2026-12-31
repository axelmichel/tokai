/**
 * Self-check for the All Sources burn gauge: each tool's needle and the scale (issue 187).
 * Run: `node --import tsx src/lib/burnNeedles.check.ts`.
 */
import { needleSteps, SCALE_END, scalePosition, type ToolBurn, toolBurns } from "./burnNeedles.ts";
import type { HourBucket, ProviderUsage, UsageLimit } from "./types.ts";

function check(ok: boolean, what: string) {
  if (!ok) throw new Error(`burn needles check failed: ${what}`);
}
function near(a: number, b: number, what: string) {
  check(Math.abs(a - b) <= 1e-9, `${what}: got ${a}, want ${b}`);
}

const HOUR = 3600;
const DAY = 24 * HOUR;
const now = 1_800_000_000 - (1_800_000_000 % HOUR);

type Source = ProviderUsage["source"];
const limit = (label: string, usedPercent: number, goneDays: number, days: number): UsageLimit => ({
  label,
  usedPercent,
  resetsIn: "",
  resetsAt: now + (days - goneDays) * DAY,
  windowSecs: days * DAY,
});
const tool = (source: Source, limits: UsageLimit[]): ProviderUsage => ({
  id: source,
  name: source,
  symbol: "",
  plan: "",
  source,
  limits,
  confidence: "high",
});
const bucket = (source: Source, hour: number, tokens: number): HourBucket => ({
  source,
  model: "m",
  hour,
  input: 0,
  output: tokens,
  cacheRead: 0,
  cacheWrite: 0,
  requests: 1,
  cents: 0,
});
/** `last` of a tool's 100 tokens fell in the last hour, so with 50% used it burns `last / 2` %/h. */
const tokens = (source: Source, last: number) => [
  bucket(source, now - 30 * HOUR, 100 - last),
  ...(last ? [bucket(source, now - HOUR, last)] : []),
];
const weekly = (used: number, goneDays = 3) => [limit("Weekly limit", used, goneDays, 7)];
const multiples = (burns: ToolBurn[] | null) => burns?.map((b) => (b.burn ? b.multiple : b.why));

// Equal paces: the same times-the-pace is the same place, though the %/h differ with the resets.
{
  // 96 h left for 50%: ideal 50/96. 48 h left: ideal 50/48, so twice the tokens are the same pace.
  const providers = [tool("claude", weekly(50, 3)), tool("codex", weekly(50, 5))];
  const burns = toolBurns(providers, [...tokens("claude", 2), ...tokens("codex", 4)], now)!;
  const [a, b] = burns;
  check(a.burn !== null && b.burn !== null, "both have a needle");
  if (a.burn && b.burn) {
    near(a.multiple, 1.92, "claude's pace");
    near(b.multiple, a.multiple, "equal paces");
    check(b.burn.ratePct > a.burn.ratePct * 1.9, "at different %/h");
    const steps = needleSteps([a, b].map((x) => scalePosition(x.multiple)));
    check(steps.join() === "0,1", `equal needles keep a tip each, got ${steps}`);
  }
}

// One far above: it stops at the end and the others stay apart; the true figure is kept.
{
  const providers = [tool("claude", weekly(50)), tool("codex", weekly(50)), tool("opencode", weekly(50))];
  const used = [...tokens("claude", 40), ...tokens("codex", 1), ...tokens("opencode", 1.25)];
  const [far, codex, opencode] = toolBurns(providers, used, now)!.map((b) => (b.burn ? b.multiple : Number.NaN));
  near(far, 38.4, "the true figure");
  check(scalePosition(far) === 1, "past the end stops at the end");
  near(codex, 0.96, "just under the pace");
  check(scalePosition(opencode) - scalePosition(codex) > 0.05, "0.96× and 1.2× are told apart beside 38×");
}

// Spent, unused, not measurable: no needle, no number, and the reason.
{
  const providers = [
    tool("claude", weekly(100)),
    tool("codex", weekly(0)),
    tool("opencode", weekly(30)),
    tool("agy", [{ label: "Requests", usedPercent: 10, resetsIn: "" }]),
  ];
  const got = multiples(toolBurns(providers, tokens("claude", 5), now));
  check(got?.join() === "reached,unused,unmeasured,none", `reasons, got ${got}`);
}
// An idle last hour is measured: the needle rests at 0.
{
  const providers = [tool("claude", weekly(50)), tool("codex", weekly(50))];
  const got = multiples(toolBurns(providers, [...tokens("claude", 0), ...tokens("codex", 1)], now));
  check(got?.[0] === 0, `idle is 0×, got ${got}`);
}

// Cursor: one needle, the limit burning fastest against its pace, not the most used or the first.
{
  const claude = tool("claude", weekly(50));
  // 12 of 30 days gone. 34%: (34/12) / (66/18) = 0.77×. 58%: 2.07×. Weekly, 6 of 7 days gone, 60%: 0.25×.
  const pools = [limit("Cursor models", 34, 12, 30), limit("Other models", 58, 12, 30)];
  const grok = limit("Grok Bot weekly", 60, 6, 7);
  const cursorOf = (limits: UsageLimit[]) => toolBurns([claude, tool("cursor", limits)], [], now)![1];
  const all = cursorOf([...pools, grok]);
  check(all.weekly?.limit === pools[1] && all.weekly.meterOnly === true, "the fastest limit, from its meter");
  if (all.burn) near(all.multiple, 58 / 12 / (42 / 18), "its pace");
  // A spent limit has no pace: the fastest of the others is shown, and "reached" only when none is left.
  const spent = limit("Other models", 100, 12, 30);
  check(cursorOf([pools[0], spent]).weekly?.limit === pools[0], "a spent limit is passed over");
  const over = cursorOf([limit("Cursor models", 0, 12, 30), spent]);
  check(over.burn === null && over.why === "reached" && over.weekly?.limit === spent, "nothing else to measure");
}

// One tool with a limit is the single gauge's, whatever else is connected.
check(toolBurns([tool("claude", weekly(50))], [], now) === null, "one tool only");
check(toolBurns([tool("claude", weekly(50)), tool("codex", [])], [], now) === null, "one tool with a limit");
check(toolBurns([], [], now) === null, "no tools");

// The scale: 1× at the top, always rising, nothing outside the arc.
near(scalePosition(0), 0, "0× at the left end");
near(scalePosition(1), 0.5, "1× at the top");
near(scalePosition(SCALE_END), 1, "the end");
const rising = [0, 0.5, 0.9, 1, 1.1, 2, 4, 9.9].map(scalePosition);
check(
  rising.every((p, i) => i === 0 || p > rising[i - 1]),
  "the scale rises",
);
check(needleSteps([0.2, 0.5, 0.8]).join() === "0,0,0", "needles with room keep their length");
check(needleSteps([1, 0.99, 0.3, 1]).join() === "0,1,0,2", "a crowd steps down one by one");

console.log("burn needles checks passed");
