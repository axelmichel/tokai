/**
 * Self-check for the Analytics calendar and cache. Run: `node src/lib/history.check.ts`
 * (Node 22.18+ strips the types). Prints "history checks passed" or throws on the first failure.
 */
import { dayBuckets, fillText, recordStarts } from "./dailyTotals.ts";
import { inRange, mergeHistory, sourceNotes } from "./history.ts";
import { columns } from "./historyColumns.ts";
import { type RangeKey, rangeStart } from "./historyRanges.ts";
import { presentSources } from "./presentSources.ts";
import type { HourBucket, ProviderUsage, UsageHistory } from "./types.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}

const bucket = (source: HourBucket["source"], hour: number, input: number): HourBucket => ({
  source,
  model: "m",
  hour,
  input,
  output: 0,
  cacheRead: 0,
  cacheWrite: 0,
  requests: 1,
  cents: 0,
});
// Node only: the check switches time zones by setting TZ.
const env = (globalThis as unknown as { process: { env: Record<string, string> } }).process.env;
const at = (iso: string) => Math.floor(Date.parse(iso) / 1000);

// H03: Kolkata (UTC+5:30). Buckets are 15-minute slots, so local midnight
// (18:30Z) is a slot edge: 23:45 local stays yesterday, 00:10 local is today.
env.TZ = "Asia/Kolkata";
{
  const now = new Date("2026-12-07T00:30:00+05:30");
  const late = bucket("claude", at("2026-12-06T18:15:00Z"), 7); // 23:45-00:00 local, yesterday
  assert(inRange([late], "today", "all", now).length === 0, "Kolkata: 23:45 yesterday counted as today");
  const b = bucket("claude", at("2026-12-06T18:30:00Z"), 100); // 00:00-00:15 local
  assert(inRange([b], "today", "all", now).length === 1, "Kolkata: Today drops the 00:10 bucket");
  const cols = columns([b], "today", now);
  assert(cols[0].total === 100, `Kolkata: first hour column holds ${cols[0].total}, want 100`);
  const week = columns([b], "7d", now);
  assert(week[week.length - 1].total === 100, "Kolkata: the 7d chart puts the bucket on the wrong day");
}

// H03: Kathmandu (UTC+5:45): midnight is 18:15Z, also a slot edge.
env.TZ = "Asia/Kathmandu";
{
  const now = new Date("2026-12-07T00:30:00+05:45");
  const late = bucket("claude", at("2026-12-06T18:00:00Z"), 5); // 23:45 local, yesterday
  const early = bucket("claude", at("2026-12-06T18:15:00Z"), 9); // 00:00 local, today
  assert(
    inRange([late, early], "today", "all", now)
      .map((b) => b.input)
      .join() === "9",
    "Kathmandu: the slots around midnight land on the wrong day",
  );
}

// H03: a fall-back day (Los Angeles; Vancouver now keeps daylight time) has two 01:00 hours. They must stay two columns.
env.TZ = "America/Los_Angeles";
{
  const now = new Date("2026-11-01T12:00:00-08:00");
  const pdt = bucket("claude", at("2026-11-01T08:00:00Z"), 10); // 01:00 PDT
  const pst = bucket("claude", at("2026-11-01T09:00:00Z"), 20); // 01:00 PST
  const cols = columns([pdt, pst], "today", now);
  assert(cols.length === 25, `Fall-back: ${cols.length} hourly columns, want 25`);
  assert(cols[1].total === 10 && cols[2].total === 20, "Fall-back: the repeated hour merged into one column");
  assert(cols[1].title !== cols[2].title, "Fall-back: the repeated hour has the same tooltip twice");
  assert(cols.reduce((n, c) => n + c.total, 0) === 30, "Fall-back: day total changed");
}

// H05: a source that fails this read keeps its last good buckets and their read time.
{
  const prev: UsageHistory = {
    buckets: [bucket("cursor", 3600, 1234), bucket("claude", 3600, 5)],
    sources: [
      { source: "cursor", status: "ok", note: "" },
      { source: "claude", status: "ok", note: "" },
    ],
    readAt: 1000,
  };
  const next: UsageHistory = {
    buckets: [bucket("claude", 3600, 7)],
    sources: [
      { source: "cursor", status: "error", note: "HTTP 500" },
      { source: "claude", status: "ok", note: "" },
    ],
    readAt: 2000,
  };
  const merged = mergeHistory(prev, next);
  const cursor = merged.buckets.filter((b) => b.source === "cursor");
  assert(cursor.length === 1 && cursor[0].input === 1234, "H05: the failed source lost its last buckets");
  const claude = merged.buckets.filter((b) => b.source === "claude");
  assert(claude.length === 1 && claude[0].input === 7, "H05: a working source kept old buckets");
  const src = merged.sources.find((s) => s.source === "cursor")!;
  assert(src.status === "error" && src.readAt === 1000, "H05: the failed source is not marked with its last read time");
  // A second failure keeps the first read time.
  const again = mergeHistory(merged, { ...next, readAt: 3000 });
  assert(again.sources.find((s) => s.source === "cursor")!.readAt === 1000, "H05: read time moved on a repeat failure");
  // Not set up is not a failure: nothing is carried.
  const gone = mergeHistory(prev, {
    ...next,
    sources: [{ source: "cursor", status: "not_set_up", note: "" }, next.sources[1]],
  });
  assert(!gone.buckets.some((b) => b.source === "cursor"), "H05: a source that is not set up kept buckets");
}

// A source that fails with nothing earlier to show is still named beside the totals.
{
  const names = { cursor: "Cursor", codex: "Codex" };
  const notes = sourceNotes([{ source: "cursor", status: "error", note: "HTTP 500" }], names, 0);
  assert(notes.includes("Cursor failed"), `a first-read failure is not mentioned: "${notes}"`);
  const ok = sourceNotes([{ source: "codex", status: "ok", note: "3 sessions read" }], names, 0);
  assert(ok === "", `an ok source adds a note: "${ok}"`);
}

// #75: legends and the sidebar list only the tools the user has.
{
  const provider = (source: ProviderUsage["source"], status: ProviderUsage["status"]): ProviderUsage => ({
    id: source,
    name: source,
    symbol: "",
    plan: "",
    source,
    limits: [],
    confidence: "high",
    status,
  });
  const providers = [
    provider("claude", "not_set_up"),
    provider("codex", "connected"),
    provider("cursor", "connected"),
    provider("opencode", "not_set_up"),
    provider("agy", "error"),
  ];
  const quiet = presentSources({ providers }, [bucket("codex", 0, 10)]);
  assert(
    quiet.join() === "codex,cursor,agy",
    `set up tools (even with no tokens, even failing) and no others, got ${quiet.join()}`,
  );
  const left = presentSources({ providers }, [bucket("claude", 0, 5)]);
  assert(left.includes("claude"), "a tool that is not set up but left tokens lost its legend entry");
  const missing = presentSources({ providers: [provider("codex", "connected")] }, []);
  assert(missing.join() === "codex", `a tool missing from a loaded snapshot is not set up, got ${missing.join()}`);
  const checking = presentSources({ providers: [provider("codex", "connected")], pending: ["cursor"] }, []);
  assert(checking.includes("cursor"), "a tool still being checked dropped out");
  const first = presentSources({ providers: [] }, []);
  assert(first.length === 5, "with no snapshot yet every tool counts");
}

// Issue 154: long ranges start on a whole week or month, and every day lands in its own.
{
  env.TZ = "America/Los_Angeles";
  const now = new Date("2026-12-19T22:00:00-08:00"); // a Saturday
  const day = (d: string, input: number) => ({ ...bucket("claude", 0, input), day: d });
  const start = (range: RangeKey) => new Date(rangeStart(range, now) * 1000).toDateString();
  assert(start("90d") === "Mon Sep 21 2026", `90D starts ${start("90d")}`);
  assert(start("12m") === "Mon Dec 15 2025", `12M starts ${start("12m")}`);
  assert(start("24m") === "Wed Jan 01 2025", `24M starts ${start("24m")}`);

  const rows = ["2025-01-01", "2025-12-31", "2026-01-01", "2026-10-31", "2026-11-01", "2026-12-13", "2026-12-14"];
  const buckets = dayBuckets(rows.map((d, n) => day(d, 10 ** n)));
  const months = columns(buckets, "24m", now);
  const total = (title: string) => months.find((c) => c.title === title)?.total;
  assert(months.length === 24, `24M draws ${months.length} columns`);
  assert(total("December 2025") === 10 && total("January 2026") === 100, "a year's edge days changed months");
  assert(total("October 2026") === 1_000 && total("November 2026") === 10_000, "the fall-back day changed months");
  assert(months[23].title === "December 2026 (so far)", `the month running now reads "${months[23].title}"`);

  const weeks = columns(inRange(buckets, "90d", "all", now), "90d", now);
  assert(weeks.length === 13, `90D draws ${weeks.length} columns`);
  assert(weeks[12].total === 1_000_000 && weeks[11].total === 100_000, "Sunday and Monday share a week");
  assert(weeks[12].title === "Dec 14 – Dec 20 (so far)", `the week running now reads "${weeks[12].title}"`);
  const year = columns(inRange(buckets, "12m", "all", now), "12m", now);
  const labels = year.filter((c) => c.label).map((c) => c.label);
  assert(year.length === 53 && labels.length === 12, `12M draws ${year.length} weeks and ${labels.length} labels`);
  assert(labels[0] === "2026", `January is labelled "${labels[0]}", not with its year`);

  // A tool whose records begin inside the range says so; one that fills it does not.
  const since = rangeStart("24m", now);
  const codex = dayBuckets([{ ...day("2026-12-05", 1), source: "codex" }]);
  const starts = recordStarts([...buckets, ...codex], ["claude", "codex", "cursor"], since);
  assert(starts.map((s) => s.source).join() === "codex", `record starts: ${starts.map((s) => s.source).join()}`);
  const names = { claude: "Claude Code", codex: "Codex", cursor: "Cursor", opencode: "OpenCode", agy: "Antigravity" };
  const steps = [
    { source: "claude" as const, done: 1, total: 1 },
    { source: "cursor" as const, done: 5, total: 25 },
  ];
  const text = fillText(steps, names);
  assert(text?.endsWith(": Cursor (5 of 25 months)"), `progress reads "${text}"`);
  assert(fillText([steps[0]], names) === null, "a finished read still shows progress");
}

if (failures.length) throw new Error(`history checks failed:\n${failures.join("\n")}`);
console.log("history checks passed");
