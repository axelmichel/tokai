/**
 * Self-check for the "use first" suggestion. Run:
 * `node src/lib/useFirst.check.ts` (Node 22.18+ strips the types).
 */

import type { ProviderUsage, UsageLimit } from "./types.ts";
import { mainLimit, useFirstNext, useFirstPlan, useFirstTitle } from "./useFirst.ts";

const order = (tools: ProviderUsage[]) => useFirstPlan(tools, now).order;

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}

const HOUR = 3600;
const DAY = 24 * HOUR;
const WEEK = 7 * DAY;
const now = 1_800_000_000;

/** A limit `elapsed` seconds into its window, `used`% used. */
function limit(label: string, used: number, elapsed: number, windowSecs = WEEK, detail?: string): UsageLimit {
  return {
    label,
    usedPercent: used,
    resetsIn: "",
    resetsAt: now - elapsed + windowSecs,
    windowSecs,
    detail: detail ?? null,
  };
}

function tool(
  source: ProviderUsage["source"],
  limits: UsageLimit[],
  extra: Partial<ProviderUsage> = {},
): ProviderUsage {
  return {
    id: source,
    name: source,
    symbol: "",
    plan: "",
    source,
    limits,
    confidence: "high",
    status: "connected",
    ...extra,
  };
}

// Soonest reset with room comes first; the figures are the limit's own.
{
  const plan = useFirstPlan(
    [
      tool("claude", [limit("Weekly · all models", 20, 2 * DAY)]), // resets in 5d
      tool("codex", [limit("5-hour limit", 10, HOUR, 5 * HOUR), limit("Weekly limit", 30, 6 * DAY)]), // resets in 1d
    ],
    now,
  );
  assert(plan.order[0]?.source === "codex", `soonest reset first, got ${plan.order.map((o) => o.source)}`);
  assert(plan.order.length === 2, "both tools have room");
  assert(plan.order[0]?.leftNow === 70, `codex room now, got ${plan.order[0]?.leftNow}`);
  // 30% in 6 days -> 35% at reset -> 65% unused (estimate, tooltip only).
  assert(plan.order[0]?.leftAtReset === 65, `codex left at reset, got ${plan.order[0]?.leftAtReset}`);
  // Issue 166: line 2 is what comes next, nothing else; the figures stay on the cards and in the tooltip.
  assert(useFirstNext(plan, now) === "Next: claude", `next line, got ${useFirstNext(plan, now)}`);
  const title = useFirstTitle(plan.order[0], now);
  assert(title.startsWith("codex · Weekly limit: 30% used, resets in 1d 0h. At its"), `tooltip figures, got ${title}`);
}

// #32: Codex weekly at 92% resets this week; Cursor's monthly pools reset in 29 days.
// Codex is the one to spend now, Grok Bot weekly is only a caveat on Cursor.
{
  const plan = useFirstPlan(
    [
      tool("codex", [limit("5-hour limit", 10, HOUR, 5 * HOUR), limit("Weekly limit", 92, 5 * DAY)]),
      tool(
        "cursor",
        [
          limit("Cursor models", 2, 1 * DAY, 30 * DAY),
          limit("Other models", 4, 1 * DAY, 30 * DAY),
          limit("Grok Bot weekly", 94, 4 * DAY),
        ],
        { heroLabel: "Other models" },
      ),
      tool("agy", [limit("Gemini weekly", 100, 3 * DAY), limit("Claude and GPT weekly", 100, 3 * DAY)]),
    ],
    now,
  );
  assert(plan.order[0]?.source === "codex", `#32: Codex now, got ${plan.order.map((o) => o.source)}`);
  assert(plan.order[0]?.leftNow === 8, `#32: Codex 8% left, got ${plan.order[0]?.leftNow}`);
  assert(plan.order[1]?.source === "cursor", "#32: Cursor next");
  assert(plan.order[1]?.label === "Cursor models", `#32: Cursor's pool with room, got ${plan.order[1]?.label}`);
  assert(plan.order[1]?.caveat?.label === "Grok Bot weekly", "#32: Grok Bot named as a caveat");
  const title = useFirstTitle(plan.order[1], now);
  assert(title.includes("Grok Bot weekly is at 94%."), `#32: nearly full caveat in the tooltip, got ${title}`);
  assert(!plan.order.some((o) => o.source === "agy"), "#32: spent Antigravity not suggested");
}

// #34: Grok Bot weekly and Gemini weekly at 100%, Codex nearly unused.
// Cursor stays usable (side pool), Antigravity's only group is spent.
{
  const plan = useFirstPlan(
    [
      tool("codex", [limit("5-hour limit", 2, HOUR, 5 * HOUR), limit("Weekly limit", 0, HOUR)]),
      tool(
        "cursor",
        [limit("Cursor models", 2, 1 * DAY, 30 * DAY), limit("Grok Bot weekly", 100, 7 * DAY - 3 * HOUR)],
        { heroLabel: "Cursor models" },
      ),
      tool("agy", [limit("Gemini weekly", 100, 3 * DAY)]),
    ],
    now,
  );
  assert(plan.order[0]?.source === "codex", `#34: Codex now, got ${plan.order.map((o) => o.source)}`);
  assert(plan.order[1]?.source === "cursor", "#34: a full side pool does not block Cursor");
  const cursorOnly = useFirstPlan(
    [
      tool("codex", [limit("Weekly limit", 100, 3 * DAY)]),
      tool("cursor", [limit("Cursor models", 2, 1 * DAY, 30 * DAY), limit("Grok Bot weekly", 100, 7 * DAY - 3 * HOUR)]),
    ],
    now,
  );
  assert(
    useFirstNext(cursorOnly, now) === "Next: codex, back in 4d 0h",
    `#34: come-back on line 2, got ${useFirstNext(cursorOnly, now)}`,
  );
  // Issue 166: the full side pool moved from line 2 to the tooltip; it is still named.
  const title = useFirstTitle(cursorOnly.order[0], now);
  assert(title.includes("Grok Bot weekly is full, resets in 3h 0m."), `#34: caveat in the tooltip, got ${title}`);
}

// One usable tool still gets "now", and "next" says when a spent one comes back.
{
  const plan = useFirstPlan(
    [tool("codex", [limit("Weekly limit", 10, DAY)]), tool("agy", [limit("Gemini weekly", 100, 7 * DAY - 2 * HOUR)])],
    now,
  );
  assert(plan.order.length === 1 && plan.order[0].source === "codex", "one usable tool is suggested");
  assert(useFirstNext(plan, now) === "Next: agy, back in 2h 0m", `come-back, got ${useFirstNext(plan, now)}`);
}

// Only one tool at all: nothing to choose between.
assert(order([tool("claude", [limit("Weekly · all models", 20, 2 * DAY)])]).length === 0, "one tool");

// Nothing usable: no suggestion.
assert(
  order([tool("claude", [limit("Weekly · all models", 100, 2 * DAY)]), tool("codex", [limit("Weekly limit", 97, DAY)])])
    .length === 0,
  "all spent",
);

// A spent 5-hour window blocks the whole tool, whatever its weekly room.
{
  const plan = useFirstPlan(
    [
      tool("claude", [limit("Weekly · all models", 20, 2 * DAY)]),
      tool("codex", [limit("5-hour limit", 100, 4 * HOUR, 5 * HOUR), limit("Weekly limit", 30, 6 * DAY)]),
    ],
    now,
  );
  assert(plan.order.length === 1 && plan.order[0].source === "claude", "a 5-hour stop blocks the tool");
  assert(
    useFirstNext(plan, now) === "Next: codex, back in 1h 0m",
    `back after the 5-hour, got ${useFirstNext(plan, now)}`,
  );
}

// A per-model side pool (Fable weekly) at 100% does not block Claude.
assert(
  order([
    tool("claude", [limit("Weekly · all models", 20, 2 * DAY), limit("Fable weekly", 100, 2 * DAY)]),
    tool("codex", [limit("Weekly limit", 30, DAY)]),
  ]).some((o) => o.source === "claude"),
  "a side pool does not block",
);

// A failing tool is skipped: its figures are old.
assert(
  order([
    tool("claude", [limit("Weekly · all models", 20, 2 * DAY)]),
    tool("codex", [limit("Weekly limit", 30, 6 * DAY)], { status: "error" }),
  ]).every((o) => o.source !== "codex"),
  "a failing tool is not usable",
);

// Within a week, soonest reset first; past it (a monthly plan), by room left.
{
  const got = order([
    tool("cursor", [limit("Cursor models", 10, 2 * DAY, 30 * DAY)], { heroLabel: "Cursor models" }),
    tool("claude", [limit("Weekly · all models", 60, 6 * DAY)]),
    tool("opencode", [limit("Weekly limit", 10, 1 * DAY), limit("Monthly limit", 20, DAY, 30 * DAY)]),
  ]).map((o) => o.source);
  assert(got.join() === "claude,opencode,cursor", `horizon order, got ${got}`);
}

// Monthly plan: the pool with most room; money rows never count.
{
  const cursor = tool(
    "cursor",
    [
      limit("Cursor models", 14, 12 * DAY, 30 * DAY),
      limit("Other models", 30, 12 * DAY, 30 * DAY),
      limit("On-demand", 100, 12 * DAY, 30 * DAY, "$40.00 / $40.00"),
    ],
    { heroLabel: "Other models" },
  );
  assert(mainLimit(cursor, now)?.label === "Cursor models", "monthly plan uses its pool with most room");
  assert(order([cursor, tool("claude", [limit("Weekly · all models", 10, 1 * DAY)])]).length === 2, "money ignored");
}

// A group that has not started (0%, no reset yet) has all its room.
{
  const agy = tool("agy", [
    limit("Gemini weekly", 100, 2 * DAY),
    { label: "Claude and GPT weekly", usedPercent: 0, resetsIn: "n/a", windowSecs: WEEK },
  ]);
  const got = order([agy, tool("claude", [limit("Weekly · all models", 10, 1 * DAY)])]);
  const a = got.find((o) => o.source === "agy");
  assert(a?.label === "Claude and GPT weekly" && a.leftNow === 100, "unstarted group is usable");
  assert(a?.caveat?.label === "Gemini weekly", "the spent group is a caveat");
}

if (failures.length) throw new Error(`useFirst checks failed:\n${failures.join("\n")}`);
console.log("useFirst checks passed");
