/**
 * Self-check for the per-tool tray rings: daily budget, alert badge, hover text.
 * Run: `node src/lib/trayRings.check.ts` (Node 22.18+ strips the types).
 */

import { setLanguage } from "./language.ts";
import { resetTime } from "./resetClock.ts";
import { dayBudget, trayRing, trayRings } from "./trayRings.ts";
import type { ProviderUsage, UsageLimit, UsageSnapshot } from "./types.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}

const DAY = 86_400;
const WEEK = 7 * DAY;
// Local noon, so "end of today" is 12 hours away in any timezone.
const noon = new Date(2026, 11, 10, 12, 0, 0).getTime() / 1000;
const midnight = noon + DAY / 2;
/** The clock text of a reset `secs` after tonight's midnight, in this computer's locale (issue 155). */
const at = (secs: number) => resetTime(midnight + secs, noon);

/** A limit whose window started `daysIn` days before tonight's midnight. */
function limit(label: string, used: number, daysIn: number, windowSecs = WEEK): UsageLimit {
  const start = midnight - daysIn * DAY;
  return { label, usedPercent: used, resetsIn: "4d 12h", resetsAt: start + windowSecs, windowSecs };
}

function tool(source: ProviderUsage["source"], name: string, limits: UsageLimit[]): ProviderUsage {
  return { id: source, name, symbol: "", plan: "", source, limits, confidence: "high", status: "connected" };
}

// Day 3 of 7 ends at 3/7 = 43%: the dent.
assert(dayBudget(limit("Weekly", 10, 3), noon) === 43, "day 3 of a week allows 43%");
assert(dayBudget(limit("Weekly", 10, 7), noon) === 100, "the last day allows everything");
assert(dayBudget(limit("5-hour", 10, 0.1, 5 * 3600), noon) === null, "a 5-hour window has no daily budget");

// Under budget: green, no badge; the weekly limit drives the ring even when the 5-hour is fuller.
{
  const r = trayRing(tool("claude", "Claude", [limit("5-hour", 70, 0.1, 5 * 3600), limit("Weekly", 30, 3)]), noon);
  assert(r?.used === 30 && r.budget === 43 && !r.alert, `under budget: ${JSON.stringify(r)}`);
  assert(r?.tone === "good" && r.summary === "on budget (Weekly 30%, today's budget 43%)", `summary: ${r?.summary}`);
  assert(r?.lines[0] === "🟢 Claude: on budget (Weekly 30%, today's budget 43%)", `first menu line: ${r?.lines[0]}`);
  assert(
    r?.lines[1] === `Weekly 30% · today's budget 43% · resets in 4d 12h · ${at(WEEK - 3 * DAY)}`,
    `head line: ${r?.lines[1]}`,
  );
  assert(r?.lines[2] === "5-hour 70%", `other limits follow: ${r?.lines[2]}`);
}

// The ring's color is how fast the limit burns, not how full it is. Noon of day 3: the even pace is 36%.
// Green within 10 points of it, amber further ahead, red at twice it (71%) or more.
{
  const toneAt = (used: number) => trayRing(tool("codex", "Codex", [limit("Weekly limit", used, 3)]), noon)?.tone;
  assert(toneAt(45) === "good" && toneAt(46) === "warn", `amber past pace + 10: ${toneAt(45)}, ${toneAt(46)}`);
  assert(toneAt(71) === "warn" && toneAt(72) === "bad", `red at twice the pace: ${toneAt(71)}, ${toneAt(72)}`);
  // Late in the window (day 7: pace 93%) a full limit on pace stays green; a fill level alone never turns it amber.
  const late = trayRing(tool("codex", "Codex", [limit("Weekly limit", 90, 7)]), noon);
  assert(late?.tone === "good" && !late.alert, `90% on day 7 is on pace: ${JSON.stringify(late)}`);
  // Its card row keeps the bar's red dot and says why the ring is green.
  assert(
    late?.tip.rows[1].tone === "bad" &&
      late.tip.rows[1].text === `Weekly limit 90% · on pace · resets in 4d 12h · ${at(0)}`,
    `late card row: ${JSON.stringify(late?.tip.rows[1])}`,
  );
  // A green ring above a green bar needs no note.
  const calm = trayRing(tool("codex", "Codex", [limit("Weekly limit", 30, 3)]), noon);
  assert(
    calm?.tip.rows[1].text === `Weekly limit 30% · resets in 4d 12h · ${at(WEEK - 3 * DAY)}`,
    `calm row: ${calm?.tip.rows[1].text}`,
  );
  // Under pace and past half: green (the old fill rule made it amber).
  assert(toneAt(30) === "good", `30% on day 3: ${toneAt(30)}`);
  const half = trayRing(tool("claude", "Claude", [limit("Weekly", 64, 4.9)]), noon);
  assert(half?.tone === "good", `64% at 63% of the week: ${JSON.stringify(half)}`);
  // A 5-hour window paces too: 80% used one hour in is red.
  const five = trayRing(
    tool("opencode", "OpenCode", [{ ...limit("5-hour", 80, 0), resetsAt: noon + 4 * 3600, windowSecs: 5 * 3600 }]),
    noon,
  );
  assert(five?.tone === "bad" && !five.alert, `fast 5-hour: ${JSON.stringify(five)}`);
}

// Slightly above the even pace now (noon of day 3: 36%) is still on pace: green, said as on budget.
{
  const r = trayRing(tool("agy", "Antigravity", [limit("Gemini weekly", 40, 3)]), noon);
  assert(r?.tone === "good" && !r.alert, `near pace: ${JSON.stringify(r)}`);
  assert(r?.summary === "on budget (Gemini weekly 40%, today's budget 43%)", `near pace summary: ${r?.summary}`);
  assert(r?.tip.text.startsWith("✅ Tokai: Antigravity\n🟢 On budget"), `near pace text: ${r?.tip.text}`);
  // Past today's budget (43%) but within 10 points of the even pace (36%): still green, and the words
  // say so. A green ring never says "over today's budget".
  const past = trayRing(tool("codex", "Codex", [limit("Weekly limit", 45, 3)]), noon);
  assert(past?.tone === "good", `45% on day 3 is green: ${JSON.stringify(past)}`);
  assert(
    past?.summary === "on pace (Weekly limit 45%, pace now 36%, today's budget 43%)",
    `green past budget summary: ${past?.summary}`,
  );
  assert(past?.tip.text.startsWith("✅ Tokai: Codex\n🟢 On pace"), `green past budget text: ${past?.tip.text}`);
}

// Over today's budget: amber and said in words. The tool still works, so no badge.
{
  const r = trayRing(tool("codex", "Codex", [limit("Weekly limit", 50, 3)]), noon);
  assert(r?.tone === "warn" && !r.alert, `over budget: ${JSON.stringify(r)}`);
  assert(r?.summary === "over today's budget (Weekly limit 50%, today's budget 43%)", `over summary: ${r?.summary}`);
  // 30% at noon of day 1 (pace 7%): over four times the even pace, amber, where the level alone would be
  // green. Red waits until the limit is half used: early in a window any use is twice the tiny even share.
  const early = trayRing(tool("codex", "Codex", [limit("Weekly limit", 30, 1)]), noon);
  assert(early?.tone === "warn" && !early.alert, `early and fast: ${JSON.stringify(early)}`);
  const earlyHalf = trayRing(tool("codex", "Codex", [limit("Weekly limit", 50, 1)]), noon);
  assert(earlyHalf?.tone === "bad" && !earlyHalf.alert, `early, fast and half used: ${JSON.stringify(earlyHalf)}`);
  // Six hours after a weekly reset (pace 4%): 15% is amber, not red.
  const fresh = { ...limit("Weekly limit", 15, 0), resetsAt: noon + WEEK - 6 * 3600 };
  assert(trayRing(tool("codex", "Codex", [fresh]), noon)?.tone === "warn", "15% six hours in is amber");
  const ahead = trayRing(tool("agy", "Antigravity", [limit("Gemini weekly", 50, 3)]), noon);
  assert(ahead?.tip.text.startsWith("⚠️ Tokai: Antigravity\n🟡 Over today's budget"), `ahead text: ${ahead?.tip.text}`);
}

// A spent whole-tool limit blocks the tool: red, the badge, and when it comes back.
{
  const five = { ...limit("5-hour", 100, 0.1, 5 * 3600), resetsAt: noon + 2 * 3600 + 600 };
  const r = trayRing(tool("claude", "Claude", [five, limit("Weekly", 20, 3)]), noon);
  assert(r?.alert && r.tone === "bad", `blocked: ${JSON.stringify(r)}`);
  assert(r?.summary === "5-hour reached, back in 2h 10m", `spent limit: ${r?.summary}`);
  assert(r?.tip.title === "Tokai: Claude alert" && r.tip.alert, `blocked card: ${r?.tip.title}`);
  // The main limit spent blocks it too.
  const main = trayRing(tool("codex", "Codex", [limit("Weekly limit", 100, 3)]), noon);
  assert(main?.alert && main.tone === "bad", `main limit spent: ${JSON.stringify(main)}`);
  // A tool with only a session window, spent.
  const only = trayRing(tool("opencode", "OpenCode", [five]), noon);
  assert(only?.alert, `only a session limit, spent: ${JSON.stringify(only)}`);
}

// A full side pool is a caveat, never a block: no badge, and the ring keeps its limit's color.
{
  const side = trayRing(tool("claude", "Claude", [limit("Weekly", 20, 3), limit("Fable weekly", 100, 3)]), noon);
  assert(side && !side.alert && side.tone === "good", `side pool: ${JSON.stringify(side)}`);
  assert(
    side?.tip.rows.some((row) => row.tone === "bad" && row.text.startsWith("Fable weekly 100%")),
    "its row is red",
  );
  // Cursor: one monthly pool full, the other nearly empty. The ring shows the full one in red, with no badge.
  const month = 30 * DAY;
  const cursor = trayRing(
    tool("cursor", "Cursor", [limit("Cursor models", 3, 19, month), limit("Other models", 100, 19, month)]),
    noon,
  );
  assert(cursor?.used === 100 && cursor.tone === "bad" && !cursor.alert, `cursor: ${JSON.stringify(cursor)}`);
}

// Each ring has its own card: its status, then its limits, main one first, each with its bar's dot.
{
  const ok = trayRing(tool("claude", "Claude", [limit("5-hour", 85, 0.1, 5 * 3600), limit("Weekly", 10, 3)]), noon);
  const over = trayRing(tool("codex", "Codex", [limit("Weekly limit", 60, 3)]), noon);
  if (!ok || !over) throw new Error("rings expected");
  assert(over.tip.title === "Tokai: Codex" && !over.tip.alert, `calm title: ${over.tip.title}`);
  assert(ok.tip.title === "Tokai: Claude" && !ok.tip.alert, `calm card: ${ok.tip.title}`);
  assert(
    over.tip.text ===
      `⚠️ Tokai: Codex\n🟡 Over today's budget (Weekly limit 60%, today's budget 43%)\n🟡 Weekly limit 60% · resets in 4d 12h · ${at(WEEK - 3 * DAY)}`,
    `over text: ${JSON.stringify(over.tip.text)}`,
  );
  assert(
    ok.tip.rows.map((r) => `${r.tone} ${r.text}`).join(" | ") ===
      `good On budget (Weekly 10%, today's budget 43%) | good Weekly 10% · resets in 4d 12h · ${at(WEEK - 3 * DAY)} | bad 5-hour 85% · resets in 4d 12h · ${at(5 * 3600 - 0.1 * DAY)}`,
    `rows: ${JSON.stringify(ok.tip.rows)}`,
  );
}

// Hidden and failing tools get no ring.
{
  const failing = { ...tool("cursor", "Cursor", [limit("Monthly", 5, 3, 30 * DAY)]), status: "error" as const };
  const snap = {
    providers: [
      tool("claude", "Claude", [limit("Weekly", 5, 3)]),
      tool("codex", "Codex", [limit("Weekly", 5, 3)]),
      failing,
    ],
  } as unknown as UsageSnapshot;
  const rings = trayRings(snap, ["codex"], noon);
  assert(rings.length === 1 && rings[0].source === "claude", `hidden/failing skipped: ${rings.map((r) => r.source)}`);
}

// The menu, the hover card and the tooltip line in another language.
{
  setLanguage("pt-BR");
  const r = trayRing(
    tool("codex", "Codex", [limit("Weekly limit", 30, 3), limit("5-hour limit", 0, 0.1, 5 * 3600)]),
    noon,
  );
  assert(r?.lines[0] === "🟢 Codex: dentro da cota (Limite semanal 30%, cota de hoje 43%)", `pt: ${r?.lines[0]}`);
  assert(r?.lines[1].startsWith("Limite semanal 30% · cota de hoje 43% · reinicia em 4d 12h · "), `pt: ${r?.lines[1]}`);
  assert(r?.lines[2] === "Limite de 5 horas 0%", `pt: ${r?.lines[2]}`);
  setLanguage("en");
}

if (failures.length) throw new Error(`trayRings checks failed:\n${failures.join("\n")}`);
console.log("trayRings checks passed");
