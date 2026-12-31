/**
 * Self-check for the tools Checkup leaves out (issue 185). Run: `npx tsx src/lib/checkup.check.ts`.
 * Prints "checkup checks passed" or throws on the first failure.
 */
import { checkupInUse, checkupPending } from "./checkup.ts";
import type { Checkup, HourBucket, ProviderUsage, UsageHistory } from "./types.ts";

function same(got: unknown, want: unknown, what: string) {
  const [a, b] = [JSON.stringify(got), JSON.stringify(want)];
  if (a !== b) throw new Error(`${what}: got ${a}, want ${b}`);
}

type Tool = "claude" | "codex";
type Status = NonNullable<ProviderUsage["status"]>;

/** One failing check and its repair per tool. */
const read = (...tools: Tool[]): Checkup => ({
  checks: tools.map((tool) => ({
    id: `${tool}-context`,
    tool,
    name: "",
    value: "",
    target: "",
    ok: false,
    detail: "",
    repair: `${tool}-context`,
    file: "",
  })),
  repairs: tools.map((tool) => ({ id: `${tool}-context`, tool, label: "", detail: "" })),
  errors: [],
});
const BOTH = read("claude", "codex");

const snapshot = (claude: Status, codex: Status = "connected") => ({
  providers: (
    [
      ["claude", claude],
      ["codex", codex],
    ] as const
  ).map(
    ([source, status]): ProviderUsage => ({
      id: source,
      name: source,
      symbol: "",
      plan: "",
      source,
      limits: [],
      confidence: "high",
      status,
    }),
  ),
});

const history = (...measured: Tool[]): UsageHistory => ({
  buckets: measured.map(
    (source): HourBucket => ({
      source,
      model: "m",
      hour: 0,
      input: 10,
      output: 0,
      cacheRead: 0,
      cacheWrite: 0,
      requests: 1,
      cents: 0,
    }),
  ),
  sources: [],
  readAt: 0,
});

const tools = (rows: { tool: Tool }[]) => rows.map((row) => row.tool);

// A tool not set up and with no tokens is hidden: no rows, no repairs, no dot.
{
  const c = checkupInUse(BOTH, snapshot("not_set_up"), history("codex"), false);
  same(
    [tools(c.checks), tools(c.repairs), c.hidden],
    [["codex"], ["codex"], ["claude"]],
    "a tool not set up and with no tokens is hidden: no rows, no repairs, no dot",
  );
  same(checkupPending(c), 1, "a tool not set up and with no tokens is hidden: no rows, no repairs, no dot");
  same(
    checkupPending(checkupInUse(read("claude"), snapshot("not_set_up"), history(), false)),
    0,
    "a tool not set up and with no tokens is hidden: no rows, no repairs, no dot",
  );
}

// A tool not set up but with tokens stays (an API key alone is no sign-in).
{
  const c = checkupInUse(BOTH, snapshot("not_set_up"), history("claude"), false);
  same(
    [tools(c.checks), tools(c.repairs), c.hidden],
    [["claude", "codex"], ["claude", "codex"], []],
    "a tool not set up but with tokens stays (an API key alone is no sign-in)",
  );
}

// Connected, failing and still checking tools stay without tokens.
{
  const checking = { providers: [], pending: ["claude", "codex"] };
  for (const s of [snapshot("connected"), snapshot("error"), checking]) {
    for (const loading of [true, false]) {
      const c = checkupInUse(BOTH, s, history(), loading);
      same(
        [tools(c.checks), c.hidden, c.waiting],
        [["claude", "codex"], [], []],
        "connected, failing and still checking tools stay without tokens",
      );
    }
  }
}

// Both tools hidden leave nothing to count or fix.
{
  const c = checkupInUse(BOTH, snapshot("not_set_up", "not_set_up"), history(), false);
  same(
    [c.checks, c.repairs, c.hidden, checkupPending(c)],
    [[], [], ["claude", "codex"], 0],
    "both tools hidden leave nothing to count or fix",
  );
}

// A hidden tool's read error goes with it, and still counts as a folder found.
{
  const broken: Checkup = { ...read("codex"), errors: [{ tool: "claude", text: "not a JSON object" }] };
  const c = checkupInUse(broken, snapshot("not_set_up"), history(), false);
  same(
    [c.errors, c.hidden],
    [[], ["claude"]],
    "a hidden tool's read error goes with it, and still counts as a folder found",
  );
  same(
    checkupInUse(broken, snapshot("error"), history(), false).errors,
    broken.errors,
    "a hidden tool's read error goes with it, and still counts as a folder found",
  );
}

// A tool with no folder is never mentioned.
same(
  checkupInUse(read("codex"), snapshot("not_set_up"), history(), false).hidden,
  [],
  "a tool with no folder is never mentioned",
);

// While loading, a tool that may be in use waits instead of being called not connected.
for (const h of [null, history()]) {
  const c = checkupInUse(BOTH, snapshot("not_set_up"), h, true);
  same(
    [tools(c.checks), c.hidden, c.waiting],
    [["codex"], [], ["claude"]],
    "while loading, a tool that may be in use waits instead of being called not connected",
  );
}

// A history that could not be read hides nothing.
{
  const failed: UsageHistory = { ...history(), sources: [{ source: "claude", status: "error", note: "" }] };
  for (const h of [null, failed]) {
    const c = checkupInUse(BOTH, snapshot("not_set_up"), h, false);
    same([tools(c.checks), c.hidden], [["claude", "codex"], []], "a history that could not be read hides nothing");
  }
}

console.log("checkup checks passed");
