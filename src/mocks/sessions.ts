import type { ActiveSession } from "../lib/types";

/** Speed of each preview session's newest turn: tok/s, its output tokens, the recent average. Antigravity times no turn. */
const SPEEDS: Record<string, [number, number, number]> = {
  "Migrate the buy menu to the base UI": [48.3, 1_420, 61.5],
  "Strata terrain editor follow-up": [24.1, 2_960, 33.8],
  "Add the retry queue to the sync worker": [37.4, 812, 39],
  "Card consistency and benchmark dots": [71.6, 640, 68.2],
  "Fix the flaky date parser test": [112.5, 930, 104],
  "Untitled session": [41.2, 388, 40.1],
};

function withSpeed(s: ActiveSession, now: number): ActiveSession {
  const speed = SPEEDS[s.title];
  if (!speed) return s;
  const [tokS, output, recent] = speed;
  return {
    ...s,
    lastTurnTokS: tokS,
    lastTurnOutput: output,
    lastTurnMs: Math.round((output / tokS) * 1000),
    lastTurnAt: s.lastAt,
    recentTokS: recent,
    burnPerMin: s.lastAt > now - 300 ? Math.round(s.hourTokens / 60) : 0,
  };
}

/** Browser-preview sessions only (never inside the app): made-up titles and projects. */
export function sampleSessions(): ActiveSession[] {
  const sessions = baseSessions();
  // `?mock=accounts`: the second session runs on the second Claude account ("work").
  if (new URLSearchParams(globalThis.location?.search ?? "").get("mock") === "accounts")
    sessions[1].account = "0a1b2c3d";
  return sessions;
}

function baseSessions(): ActiveSession[] {
  const now = Math.floor(Date.now() / 1000);
  const session = (
    source: ActiveSession["source"],
    title: string,
    project: string,
    model: string,
    ageMin: number,
    idleMin: number,
    hourTokens: number,
    contextTokens: number,
  ): ActiveSession => ({
    source,
    id: `${source}-${title.length}-${project}`,
    title,
    project,
    model,
    startedAt: now - ageMin * 60,
    lastAt: now - idleMin * 60,
    hourTokens,
    contextTokens,
    // The busiest preview session reads files itself, so the Caller reads flag shows.
    reads: hourTokens > 500_000 ? 138 : Math.round(hourTokens / 20_000),
    wakeups: 0,
    turns: Math.round(ageMin * 1.5),
    prompts: Math.max(1, Math.round(ageMin / 60)),
    subagents: [],
    subagentCount: 0,
  });
  const lead = session(
    "claude",
    "Migrate the buy menu to the base UI",
    "storefront",
    "claude-opus-5-5",
    42,
    0.3,
    612_000,
    206_000,
  );
  // The lead session runs two workers, so the agents chip shows.
  lead.subagents = [
    { id: "a1", name: "Port the price table", model: "claude-sonnet-5-5", lastAt: now - 40 },
    { id: "a2", name: "Scan the menu tests", model: "claude-haiku-5-5", lastAt: now - 1500 },
  ];
  lead.subagentCount = 2;
  const parent = session(
    "codex",
    "Add the retry queue to the sync worker",
    "sync-worker",
    "gpt-6.1-terra",
    18,
    1,
    214_000,
    93_000,
  );
  const child = session("codex", "Untitled session", "storefront", "gpt-6.1-terra", 7, 22, 24_000, 41_000);
  child.parentId = parent.id;
  parent.subagents = [{ id: child.id, name: child.title, model: child.model, lastAt: child.lastAt }];
  parent.subagentCount = 1;
  return [
    lead,
    session("claude", "Strata terrain editor follow-up", "world-editor", "claude-opus-5-5", 25, 4, 388_000, 452_000),
    parent,
    session("claude", "Card consistency and benchmark dots", "dashboard", "claude-fable-5-2", 960, 12, 71_000, 95_000),
    session("agy", "Review the export schema", "data-pipeline", "gemini-4-neon", 33, 2, 158_000, 88_000),
    session(
      "opencode",
      "Fix the flaky date parser test",
      "sync-worker",
      "opencode-go/deepseek-v4.1-flash",
      11,
      6,
      46_000,
      52_000,
    ),
    child,
  ].map((s) => withSpeed(s, now));
}
