/**
 * Self-check for several Claude accounts: each entry keeps its own figures,
 * tokens, tray ring and rank. Run: `node --import tsx src/lib/accounts.check.ts`.
 */

import { accountLabel, accountOf, claudeView, owns, pendingFor, withAccount } from "./accounts.ts";
import { tokensBetween, weeklyOf } from "./burn.ts";
import { byModel } from "./history.ts";
import { columns } from "./historyColumns.ts";
import { chartSeries, seriesShares } from "./series.ts";
import { trayRings } from "./trayRings.ts";
import type { HourBucket, ProviderUsage, UsageSnapshot } from "./types.ts";
import { keepLastFigures, sourceStatus } from "./usageRows.ts";
import { orderByUseFirst, type UseFirst } from "./useFirst.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}

const now = 1_800_000_000;
const weekly = (usedPercent: number) => ({
  label: "Weekly · all models",
  usedPercent,
  resetsIn: "3d",
  resetsAt: now + 3 * 86_400,
  windowSecs: 7 * 86_400,
});
const claude = (id: string, name: string, extra: Partial<ProviderUsage> = {}): ProviderUsage => ({
  id,
  name,
  symbol: "*",
  plan: "Max",
  source: "claude",
  limits: [weekly(40)],
  confidence: "high",
  status: "connected",
  fetchedAt: now - 60,
  ...extra,
});
const main = claude("claude-code", "Claude Code · default");
const work = claude("claude-code@e2f85c65", "Claude Code · work", { limits: [weekly(80)] });
const view = (provider: string, key: string, planLabel: string) => ({
  provider,
  key,
  label: key ? "work" : "default",
  folder: key ? "~/.claude-work" : "~/.claude",
  account: { mode: "individual", tier: "max", planLabel, planMode: "on_plan", planModeNote: "", pockets: [] },
  kpis: { primaryLabel: "Weekly · all models", primaryUsedPercent: key ? 80 : 40 },
  models: [],
});
const snap = (providers: ProviderUsage[], pending: string[] = []) =>
  ({
    providers,
    pending,
    account: view("claude-code", "", "Max").account,
    kpis: {},
    models: [],
    claudeAccounts: [view("claude-code", "", "Max"), view(work.id, "e2f85c65", "Pro")],
  }) as unknown as UsageSnapshot;

// Names and keys.
assert(accountOf(work) === "e2f85c65" && accountOf(main) === "", "account key of an entry");
assert(accountLabel(work) === "work" && accountLabel({ name: "Codex" }) === "", "account label from the name");
assert(withAccount("Claude", work) === "Claude · work", "a second account is named");
assert(withAccount("Claude", { name: "Claude Code" }) === "Claude", "a single account is not");

// Each entry's view, and a pending second account still means Claude is being checked.
const both = snap([main, work]);
assert(claudeView(both, work).account.planLabel === "Pro", "the work entry lost its own account");
assert(claudeView(both).provider === "claude-code", "no entry picks the first account");
assert(pendingFor(snap([main], ["claude-code@e2f85c65"]), "claude"), "a pending Claude account is not checking");
assert(sourceStatus(snap([], ["claude-code"]), "claude") === "checking", "a pending default account is not checking");

// Tokens and sessions count for their own account only.
const bucket = (account: string | undefined, output: number): HourBucket => ({
  source: "claude",
  account,
  model: "m",
  hour: now - 3600,
  input: 0,
  output,
  cacheRead: 0,
  cacheWrite: 0,
  requests: 1,
  cents: 0,
});
const buckets = [bucket(undefined, 10), bucket("e2f85c65", 7)];
const mainWeek = weeklyOf(main);
const workWeek = weeklyOf(work);
assert(mainWeek && workWeek && mainWeek.id !== workWeek.id, "two accounts draw one limit");
assert(
  mainWeek && tokensBetween(buckets, "claude", mainWeek.start, now, mainWeek.account) === 10,
  "the default account counted another account's tokens",
);
assert(
  workWeek && tokensBetween(buckets, "claude", workWeek.start, now, workWeek.account) === 7,
  "the work account missed its own tokens",
);
assert(owns(work, { source: "claude", account: "e2f85c65" }) && !owns(work, { source: "claude" }), "owns");

// A failed read keeps that account's last figures, not the other's.
const failedWork = claude(work.id, work.name, { status: "error", limits: [], note: "expired" });
const kept = keepLastFigures(both, snap([main, failedWork]));
assert(kept.providers[1].limits[0]?.usedPercent === 80, "the work account lost its last figures");
assert(kept.providers[1].status === "error", "the kept work row does not say it failed");

// Tray rings: the default keeps its id, a second account gets its own.
const rings = trayRings(both, [], now);
assert(rings.map((r) => r.id).join() === "claude,claude@e2f85c65", `tray ring ids: ${rings.map((r) => r.id)}`);

// Use-first ranks cards by entry.
const first = { id: work.id } as UseFirst;
assert(orderByUseFirst(["claude-code", work.id, "codex"], [first])[0] === work.id, "use-first ranks by entry");

// Tokens by day, share and models split by account.
const today = new Date(now * 1000);
const series = chartSeries(both, buckets, "claude", null);
assert(
  series.map((x) => `${x.key}:${x.name}`).join() === "claude:Claude Code · default,claude@e2f85c65:Claude Code · work",
  `series: ${series.map((x) => x.key)}`,
);
assert(series[1].alt === 1, "the second account keeps the first's color");
const day = columns(buckets, "7d", today).find((c) => c.total > 0);
assert(day?.bySource.claude === 10 && day.bySource["claude@e2f85c65"] === 7, "a day column mixed the accounts");
assert(byModel(buckets).length === 2, "one model row per account");
assert(
  seriesShares(buckets, series)
    .map((p) => p.tokens)
    .join() === "10,7",
  "share by account",
);
assert(chartSeries(both, buckets, "claude", "e2f85c65").length === 1, "a picked account draws only itself");

if (failures.length) throw new Error(`accounts checks failed:\n${failures.join("\n")}`);
console.log("accounts checks passed");
