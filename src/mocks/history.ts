import type { DayTotals, HourBucket, LeakSession, Span, ToolWork, UsageHistory } from "../lib/types";

/**
 * Browser-preview history only (never inside the app): a fixed, labelled
 * sample so the Analytics layout can be checked without local logs.
 * `?mock=leftover` has no Claude Code tokens (issue #185).
 */
export function sampleHistory(): UsageHistory {
  const history = everyTool();
  if (new URLSearchParams(window.location.search).get("mock") !== "leftover") return history;
  const kept = <T extends { source: string }>(rows: T[] = []) => rows.filter((row) => row.source !== "claude");
  return { ...history, buckets: kept(history.buckets), work: kept(history.work), leaks: kept(history.leaks) };
}

function everyTool(): UsageHistory {
  const now = Math.floor(Date.now() / 1000);
  const start = now - 30 * 86_400;
  const buckets: HourBucket[] = [];
  const models = sampleModels();
  for (let t = start - (start % 3600); t <= now; t += 3600) {
    const d = new Date(t * 1000);
    const working = d.getHours() >= 9 && d.getHours() <= 19 && d.getDay() % 6 !== 0;
    // Work hours, plus a lighter last few hours so the live views always have a recent rate.
    const recent = t >= now - 6 * 3600;
    if (!working && !recent) continue;
    const quiet = recent ? 0.15 : 1;
    for (const [i, sample] of models.entries())
      buckets.push(sampleBucket(sample, t, (0.5 + 0.5 * Math.sin(t / 50_000 + i)) * quiet));
  }
  return {
    buckets,
    sources: [
      { source: "claude", status: "ok", note: "Sample data (browser preview)" },
      { source: "codex", status: "ok", note: "Sample data (browser preview)" },
      { source: "cursor", status: "ok", note: "Sample data (browser preview)" },
      { source: "opencode", status: "ok", note: "Sample data (browser preview)" },
      { source: "agy", status: "ok", note: "Sample data (browser preview)" },
    ],
    readAt: now,
    ...sampleInsights(now),
  };
}

/** One made-up hour of a model, scaled by `wave`. */
function sampleBucket([source, model, base, tokS, account]: SampleModel, t: number, wave: number): HourBucket {
  // Most replies are timed; tool acknowledgements are not.
  const timedOutput = tokS ? Math.round(base * 0.3 * wave * 0.85) : 0;
  return {
    source,
    ...(account ? { account } : {}),
    model,
    hour: t,
    input: Math.round(base * 0.02 * wave),
    output: Math.round(base * 0.3 * wave),
    cacheRead: Math.round(base * 20 * wave),
    cacheWrite: Math.round(base * 0.4 * wave),
    requests: Math.round(20 * wave),
    cents: 0,
    timedOutput,
    timedMs: tokS ? Math.round((timedOutput / (tokS * (0.9 + 0.2 * Math.sin(t / 9_000)))) * 1000) : 0,
  };
}

/** Source, model, tokens per hour, tokens per second (0: the tool's logs time no turn), and a Claude account. */
type SampleModel = [HourBucket["source"], string, number, number, string?];

/** Each made-up model; `?mock=accounts` adds a second Claude account ("work", key 0a1b2c3d) with tokens of its own. */
function sampleModels(): SampleModel[] {
  const accounts = new URLSearchParams(globalThis.location?.search ?? "").get("mock") === "accounts";
  return [
    ["claude", "claude-opus-5-5", 900_000, 52],
    ["claude", "claude-fable-5-2", 120_000, 74],
    ...(accounts ? [["claude", "claude-opus-5-5", 300_000, 52, "0a1b2c3d"] as SampleModel] : []),
    ["codex", "gpt-6.1-terra", 260_000, 38],
    ["cursor", "default", 80_000, 0],
    ["opencode", "opencode-go/deepseek-v4.1-flash", 110_000, 106],
    ["agy", "gemini-4-neon", 190_000, 0],
  ];
}

/** Two years of made-up finished days for the preview's long ranges; each tool starts at its own time. */
export function sampleDays(): DayTotals[] {
  const days: DayTotals[] = [];
  // Source, model, fresh tokens on a full day, and how many days ago it started and stopped.
  const models: [DayTotals["source"], string, number, number, number][] = [
    ["cursor", "default", 2_400_000, 700, 0],
    ["claude", "claude-sonnet-4-5", 7_000_000, 430, 170],
    ["claude", "claude-opus-5-5", 6_500_000, 170, 0],
    ["codex", "gpt-6.1-terra", 2_600_000, 250, 0],
    ["opencode", "opencode-go/deepseek-v4.1-flash", 1_100_000, 140, 0],
    ["agy", "gemini-4-neon", 1_900_000, 80, 0],
  ];
  const now = new Date();
  for (let ago = 700; ago > 0; ago--) {
    const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() - ago);
    if (d.getDay() % 6 === 0) continue;
    const day = [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((n) => String(n).padStart(2, "0")).join("-");
    for (const [i, [source, model, full, from, to]] of models.entries()) {
      if (ago > from || ago <= to) continue;
      // Grows over the first months, with slow and busy weeks.
      const tokens = full * Math.min(1, 0.25 + (from - ago) / 160) * (0.7 + 0.3 * Math.sin(ago / 11 + i));
      days.push({
        day,
        source,
        model,
        input: Math.round(tokens * 0.03),
        output: Math.round(tokens * 0.42),
        cacheRead: Math.round(tokens * 28),
        cacheWrite: Math.round(tokens * 0.55),
        requests: Math.round(tokens / 36_000),
      });
    }
  }
  return days;
}

/** Made-up stretches of agent work: long ones on working days, a short evening one, little at weekends. */
function sampleWork(now: number): ToolWork[] {
  const tool = (source: ToolWork["source"], seed: number, busy: number): ToolWork => {
    const spans: Span[] = [];
    for (let ago = 7; ago >= 0; ago--) {
      const d = new Date(now * 1000);
      const hour = (h: number) =>
        new Date(d.getFullYear(), d.getMonth(), d.getDate() - ago).getTime() / 1000 + h * 3600;
      const weekend = new Date(hour(12) * 1000).getDay() % 6 === 0;
      const [from, to] = weekend ? [hour(15), hour(17)] : [hour(8.5), hour(ago % 3 ? 18.5 : 22)];
      for (let t = from + seed * 700, i = seed; t < Math.min(to, now); i++) {
        const length = busy * (900 + 800 * Math.sin(i * 2.4 + ago));
        spans.push([Math.round(t), Math.round(Math.min(t + length, now))]);
        t += length + 500 + 450 * Math.sin(i * 1.7 + seed);
      }
    }
    return { source, spans };
  };
  return [tool("claude", 1, 1.6), tool("codex", 4, 0.7), tool("opencode", 9, 0.3)];
}

/** Made-up agent activity and past leaks for the preview. */
function sampleInsights(now: number): Pick<UsageHistory, "activity" | "leaks" | "leakWeight" | "work"> {
  const activity: { slot: number; sessions: number }[] = [];
  for (let slot = now - (now % 900) - 30 * 86_400; slot <= now; slot += 900) {
    const d = new Date(slot * 1000);
    if (d.getHours() < 9 || d.getHours() > 19 || d.getDay() % 6 === 0) continue;
    const day = Math.floor(slot / 86_400);
    activity.push({ slot, sessions: Math.max(1, Math.round(3 + 3 * Math.sin(day) + 2 * Math.sin(slot / 7_000))) });
  }
  const leak = (
    source: "claude" | "codex",
    project: string,
    daysAgo: number,
    weight: number,
    counts: [peakContext: number, reads: number, wakeups: number, turns: number, prompts: number],
    kinds: LeakSession["kinds"],
  ) => ({
    source,
    path: `/home/you/.${source}/sessions/${project}-${daysAgo}.jsonl`,
    project,
    firstAt: now - daysAgo * 86_400 - 5 * 3600,
    lastAt: now - daysAgo * 86_400,
    weight,
    peakContext: counts[0],
    reads: counts[1],
    wakeups: counts[2],
    turns: counts[3],
    prompts: counts[4],
    kinds,
  });
  return {
    activity,
    work: sampleWork(now),
    leaks: [
      leak("codex", "sync-worker", 2, 9_000_000, [312_000, 1_210, 0, 1_900, 6], ["context", "reads", "loop"]),
      leak("claude", "storefront", 4, 7_500_000, [366_000, 940, 64, 1_280, 40], ["reads", "wakeups"]),
      leak("claude", "world-editor", 1, 4_200_000, [452_000, 120, 0, 610, 12], ["context", "reads"]),
      leak("codex", "data-pipeline", 9, 2_100_000, [180_000, 30, 0, 820, 3], ["loop"]),
    ],
    leakWeight: 150_000_000,
  };
}
