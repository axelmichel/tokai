/**
 * Self-check for the tray tooltip and warning dot. Run:
 * `node src/lib/trayStatus.check.ts` (Node 22.18+ strips the types).
 */

import { resetTime } from "./resetClock.ts";
import { cadence, TOOLTIP_MAX, trayStatus } from "./trayStatus.ts";
import type { ProviderUsage, UsageLimit, UsageSnapshot } from "./types.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}

function limit(label: string, used: number, detail?: string, resetsIn = ""): UsageLimit {
  return { label, usedPercent: used, resetsIn, detail: detail ?? null };
}

function tool(
  source: ProviderUsage["source"],
  name: string,
  limits: UsageLimit[],
  extra: Partial<ProviderUsage> = {},
): ProviderUsage {
  return { id: source, name, symbol: "", plan: "", source, limits, confidence: "high", status: "connected", ...extra };
}

const snap = (providers: ProviderUsage[]) => ({ providers }) as unknown as UsageSnapshot;

// Issue #28: Grok Bot weekly at 94% is named, not shown as Cursor's figure.
{
  const { menu, warn } = trayStatus(
    snap([
      tool("codex", "Codex", [limit("5-hour limit", 20), limit("Weekly limit", 83)], { heroLabel: "Weekly limit" }),
      tool(
        "cursor",
        "Cursor",
        [
          limit("Cursor models", 2),
          limit("Other models", 4),
          limit("On-demand", 0, "$0.00 / $50.00"),
          limit("Grok Bot weekly", 94),
        ],
        { heroLabel: "Other models" },
      ),
      tool("agy", "Antigravity", [limit("Gemini weekly", 100), limit("Claude and GPT weekly", 0)], {
        heroLabel: "Gemini weekly",
      }),
    ]),
  );
  assert(menu === "Codex 83%, Cursor 4% (Grok Bot weekly 94%), Antigravity 100%", `#28 menu, got ${menu}`);
  assert(warn, "#28: limits at 80% or more light the dot");
}

// Only a side pool is hot: the dot lights, and the tooltip names it.
{
  const { menu, warn } = trayStatus(
    snap([
      tool("cursor", "Cursor", [limit("Cursor models", 10), limit("Grok Bot weekly", 85)], {
        heroLabel: "Cursor models",
      }),
    ]),
  );
  assert(warn && menu === "Cursor 10% (Grok Bot weekly 85%)", `side pool, got ${menu}`);
}

// A spend cap at 100% lights the dot and is named too.
{
  const { menu, warn } = trayStatus(
    snap([
      tool("cursor", "Cursor", [limit("Cursor models", 10), limit("On-demand", 100, "$50.00 / $50.00")], {
        heroLabel: "Cursor models",
      }),
    ]),
  );
  assert(warn && menu === "Cursor 10% (On-demand 100%)", `spend cap, got ${menu}`);
}

// Claude has no heroLabel: its fullest whole-account limit, not the per-model pool.
{
  const { menu, warn } = trayStatus(
    snap([
      tool("claude", "Claude Code", [
        limit("Current Session", 42),
        limit("Weekly · all models", 30),
        limit("Fable weekly", 60),
      ]),
    ]),
  );
  assert(!warn && menu === "Claude 42%", `claude main, got ${menu}`);
}

// Nothing hot: no dot. Failing tools and tools with no limits are left out.
{
  const { menu, warn } = trayStatus(
    snap([
      tool("codex", "Codex", [limit("Weekly limit", 40)], { heroLabel: "Weekly limit" }),
      tool("cursor", "Cursor", [limit("Cursor models", 99)], { status: "error" }),
      tool("opencode", "OpenCode", []),
    ]),
  );
  assert(!warn && menu === "Codex 40%", `quiet, got ${menu}`);
}

{
  const none = trayStatus(snap([]));
  assert(none.tooltip === "Tokai" && none.menu === "No limits to show" && !none.warn, "no tools");
}

// The tooltip: "Tokai", then one line per tool with its reset.
{
  const { tooltip } = trayStatus(
    snap([
      tool("claude", "Claude Code", [limit("Weekly · all models", 33, undefined, "3d 4h")]),
      tool(
        "cursor",
        "Cursor",
        [limit("Other models", 100, undefined, "18d 2h"), limit("On-demand", 100, "$509.01 / $200.00", "18d 2h")],
        {
          heroLabel: "Other models",
        },
      ),
    ]),
  );
  assert(
    tooltip === "Tokai\nClaude 33% · resets in 3d 4h\nCursor 100% (On-demand 100%) · resets in 18d 2h",
    `multi-line tooltip, got ${JSON.stringify(tooltip)}`,
  );
}

// Five tools with side pools never pass Windows' 127 units: resets go first, then extra side limits.
{
  const busy = (source: ProviderUsage["source"], name: string) =>
    tool(
      source,
      name,
      [
        limit("Weekly limit", 91, undefined, "6d 23h"),
        limit("Grok Bot weekly", 94, undefined, "2d 9h"),
        limit("Claude and GPT weekly", 88, undefined, "2d 9h"),
      ],
      { heroLabel: "Weekly limit" },
    );
  const five = snap([
    busy("claude", "Claude Code"),
    busy("codex", "Codex"),
    busy("cursor", "Cursor"),
    busy("opencode", "OpenCode"),
    busy("agy", "Antigravity"),
  ]);
  const { tooltip, menu, warn } = trayStatus(five);
  assert(tooltip.length <= TOOLTIP_MAX, `tooltip fits Windows, got ${tooltip.length}: ${JSON.stringify(tooltip)}`);
  assert(tooltip.startsWith("Tokai\nClaude 91%"), `tooltip keeps the main figures, got ${JSON.stringify(tooltip)}`);
  assert(!tooltip.includes("resets in"), "resets are dropped first");
  assert(warn, "busy tools light the dot");
  assert(
    menu.includes("Antigravity 91% (Grok Bot weekly 94%, Claude and GPT weekly 88%)"),
    "the menu keeps every side limit",
  );
}

// Side limits with long names fall back to a count, then to the bare figures: no tool is cut off.
{
  const long = (source: ProviderUsage["source"], name: string) =>
    tool(source, name, [limit("Weekly limit", 91), limit("A very long side pool name that goes on weekly", 99)], {
      heroLabel: "Weekly limit",
    });
  const { tooltip } = trayStatus(
    snap([
      long("claude", "Claude Code"),
      long("codex", "Codex"),
      long("cursor", "Cursor"),
      long("opencode", "OpenCode"),
      long("agy", "Antigravity"),
    ]),
  );
  assert(tooltip.length <= TOOLTIP_MAX, `long names fit, got ${tooltip.length}`);
  assert(!tooltip.includes("…"), `nothing is cut, got ${JSON.stringify(tooltip)}`);
  for (const name of ["Claude 91%", "Codex 91%", "Cursor 91%", "OpenCode 91%", "Antigravity 91%"]) {
    assert(tooltip.includes(name), `${name} stays in the tooltip, got ${JSON.stringify(tooltip)}`);
  }
  assert(tooltip.includes("(+1 ≥80%)"), `a count stands in for the name, got ${JSON.stringify(tooltip)}`);
}

// Two tools that fit keep their resets.
{
  const { tooltip } = trayStatus(
    snap([tool("codex", "Codex", [limit("Weekly limit", 40, undefined, "4d 1h")], { heroLabel: "Weekly limit" })]),
  );
  assert(tooltip === "Tokai\nCodex 40% · resets in 4d 1h", `one tool, got ${JSON.stringify(tooltip)}`);
}

// #74: the reset's kind follows the countdown, from the main limit's own window.
{
  const H = 3600;
  const D = 24 * H;
  assert(cadence(5 * H) === "5-hour", `5 h window: ${cadence(5 * H)}`);
  assert(cadence(D) === "daily" && cadence(7 * D) === "weekly", "a day and a week");
  assert(cadence(30 * D) === "monthly" && cadence(28 * D) === "monthly" && cadence(31 * D) === "monthly", "a month");
  assert(cadence(undefined) === null && cadence(0) === null, "unknown window: no tag");
  assert(cadence(14 * D) === null, "a two-week window is none of the kinds: no tag rather than a guess");

  const timed = (label: string, used: number, resetsIn: string, windowSecs?: number): UsageLimit => ({
    ...limit(label, used, undefined, resetsIn),
    windowSecs,
  });
  const three = [
    tool("codex", "Codex", [timed("5-hour limit", 3, "3h 30m", 5 * H), timed("Weekly limit", 1, "6d", 7 * D)], {
      heroLabel: "5-hour limit",
    }),
    tool("cursor", "Cursor", [timed("Cursor models", 5, "28d 11h", 30 * D)], { heroLabel: "Cursor models" }),
    tool("agy", "Antigravity", [timed("Gemini weekly", 100, "2d 4h", 7 * D)], { heroLabel: "Gemini weekly" }),
  ];
  const { tooltip, menu } = trayStatus(snap(three));
  assert(
    tooltip ===
      "Tokai\nCodex 3% · resets in 3h 30m (5-hour)\nCursor 5% · resets in 28d 11h (monthly)\nAntigravity 100% · resets in 2d 4h (weekly)",
    `the screenshot's three tools, got ${JSON.stringify(tooltip)}`,
  );
  assert(!menu.includes("("), `the Linux menu line stays compact: ${menu}`);
  // No window known: the countdown alone.
  const bare = trayStatus(snap([tool("codex", "Codex", [limit("Weekly limit", 40, undefined, "4d 1h")])])).tooltip;
  assert(bare === "Tokai\nCodex 40% · resets in 4d 1h", `no window, no tag: ${JSON.stringify(bare)}`);
  // Too long with the kinds: they go first; the countdowns and a full side pool stay.
  const grok = timed("Grok Bot weekly", 94, "2d 9h", 7 * D);
  const crowded = trayStatus(snap([three[0], { ...three[1], limits: [...three[1].limits, grok] }, three[2]])).tooltip;
  assert(crowded.length <= TOOLTIP_MAX, `crowded tooltip is ${crowded.length} long`);
  assert(crowded.includes("Grok Bot weekly 94%"), `a limit at the warning line is still named: ${crowded}`);
  assert(!crowded.includes("(weekly)") && crowded.includes("resets in"), `kinds dropped before resets: ${crowded}`);
}

// issue 155: the reset on the clock follows the countdown, and is the first thing dropped when it does not fit.
{
  const noon = new Date(2026, 11, 10, 12, 0, 0).getTime() / 1000;
  const at = noon + 4 * 86_400;
  const weekly = { ...limit("Weekly limit", 40, undefined, "4d 0h"), resetsAt: at, windowSecs: 7 * 86_400 };
  const one = trayStatus(snap([tool("codex", "Codex", [weekly])]), noon);
  assert(
    one.tooltip === `Tokai\nCodex 40% · resets in 4d 0h (weekly) · ${resetTime(at, noon)}`,
    `the clock, got ${JSON.stringify(one.tooltip)}`,
  );
  assert(one.menu === "Codex 40%", `the menu line stays compact: ${one.menu}`);
  const three = (["codex", "cursor", "agy"] as const).map((id) => tool(id, "Antigravity", [weekly]));
  const { tooltip } = trayStatus(snap(three), noon);
  assert(tooltip.length <= TOOLTIP_MAX, `three tools fit, got ${tooltip.length}`);
  assert(tooltip.split("(weekly)").length === 4, `the clocks go before the kinds: ${JSON.stringify(tooltip)}`);
  assert(!tooltip.includes(resetTime(at, noon)), `every clock goes, not some: ${JSON.stringify(tooltip)}`);
}

if (failures.length) throw new Error(`trayStatus checks failed:\n${failures.join("\n")}`);
console.log("trayStatus checks passed");
