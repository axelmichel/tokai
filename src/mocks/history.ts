import type { HourBucket, LeakSession, UsageHistory } from "../lib/types";

/**
 * Browser-preview history only (never inside the app): a fixed, labelled
 * sample so the Analytics layout can be checked without local logs.
 */
export function sampleHistory(): UsageHistory {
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
    for (const [i, [source, model, base, account]] of models.entries()) {
      const wave = (0.5 + 0.5 * Math.sin(t / 50_000 + i)) * quiet;
      buckets.push({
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
      });
    }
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

type SampleModel = [HourBucket["source"], string, number, string?];

/** Each made-up model's source, name and token scale, and its Claude account if not the default. */
function sampleModels(): SampleModel[] {
  // `?mock=accounts`: a second Claude account ("work", key 0a1b2c3d) with tokens of its own.
  const accounts = new URLSearchParams(globalThis.location?.search ?? "").get("mock") === "accounts";
  return [
    ["claude", "claude-opus-5-5", 900_000],
    ["claude", "claude-fable-5-2", 120_000],
    ...(accounts ? [["claude", "claude-opus-5-5", 300_000, "0a1b2c3d"] as SampleModel] : []),
    ["codex", "gpt-6.1-terra", 260_000],
    ["cursor", "default", 80_000],
    ["opencode", "opencode-go/deepseek-v4.1-flash", 110_000],
    ["agy", "gemini-4-neon", 190_000],
  ];
}

/** Made-up agent activity and past leaks for the preview. */
function sampleInsights(now: number): Pick<UsageHistory, "activity" | "leaks" | "leakWeight"> {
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
    leaks: [
      leak("codex", "sync-worker", 2, 9_000_000, [312_000, 1_210, 0, 1_900, 6], ["context", "reads", "loop"]),
      leak("claude", "storefront", 4, 7_500_000, [366_000, 940, 64, 1_280, 40], ["reads", "wakeups"]),
      leak("claude", "world-editor", 1, 4_200_000, [452_000, 120, 0, 610, 12], ["context", "reads"]),
      leak("codex", "data-pipeline", 9, 2_100_000, [180_000, 30, 0, 820, 3], ["loop"]),
    ],
    leakWeight: 150_000_000,
  };
}
