/**
 * Self-check for the Active agents flags. Run: `node src/lib/sessionFlags.check.ts`
 * (Node 22.18+ strips the types). Prints "session flag checks passed" or throws.
 */
import { flagHint, sessionFlags } from "./sessionFlags.ts";
import type { ActiveSession } from "./types.ts";

function check(ok: boolean, what: string) {
  if (!ok) throw new Error(`session flag check failed: ${what}`);
}

const now = 1_800_000_000;
const session = (over: Partial<ActiveSession>): ActiveSession => ({
  source: "claude",
  id: "s",
  title: "t",
  project: "p",
  model: "m",
  startedAt: now - 3600,
  lastAt: now,
  hourTokens: 1000,
  contextTokens: 100_000,
  reads: 0,
  wakeups: 0,
  turns: 10,
  prompts: 1,
  subagents: [],
  subagentCount: 0,
  ...over,
});
const kinds = (s: ActiveSession) =>
  sessionFlags(s, now)
    .map((f) => f.kind)
    .join(",");

// Context: over each tool's own target, and exactly at the target is fine.
check(kinds(session({})) === "", "a small, young session has no flag");
check(kinds(session({ contextTokens: 400_000 })) === "", "Claude at exactly 400k is within target");
check(kinds(session({ contextTokens: 400_001 })) === "context", "Claude over 400k is flagged");
check(kinds(session({ source: "codex", contextTokens: 300_001 })) === "context", "Codex over 300k is flagged");
check(kinds(session({ source: "codex", contextTokens: 300_000 })) === "", "Codex at 300k is within target");
check(kinds(session({ source: "opencode", contextTokens: 128_001 })) === "context", "OpenCode over 128k is flagged");
check(kinds(session({ source: "agy", contextTokens: 256_001 })) === "context", "Antigravity over 256k is flagged");
check(kinds(session({ source: "agy", contextTokens: 256_000 })) === "", "Antigravity at 256k is within target");
check(kinds(session({ source: "cursor", contextTokens: 9_000_000 })) === "", "a tool with no target is never flagged");

// Age: 12 hours or more.
check(kinds(session({ startedAt: now - 12 * 3600 + 1 })) === "", "just under 12h is fine");
check(kinds(session({ startedAt: now - 12 * 3600 })) === "long-lived", "12h is long-lived");
check(
  kinds(session({ startedAt: now - 16 * 3600, contextTokens: 452_000 })) === "context,long-lived",
  "both flags, context first",
);

// The tooltip names the numbers.
const [ctx, age] = sessionFlags(session({ startedAt: now - 16 * 3600, contextTokens: 452_000 }), now);
check(flagHint(ctx).includes("452k") && flagHint(ctx).includes("400k"), `context hint: ${flagHint(ctx)}`);
check(flagHint(age).includes("16h"), `age hint: ${flagHint(age)}`);
check(
  flagHint(sessionFlags(session({ startedAt: now - 16 * 3600 + 30 }), now)[0]).includes("16h"),
  "age rounds like the Age column",
);

// Leaks: Token Furnace's thresholds, each at its exact edge.
check(kinds(session({ reads: 99 })) === "", "99 caller reads is fine");
check(kinds(session({ reads: 100 })) === "reads", "100 caller reads is flagged");
check(kinds(session({ wakeups: 49 })) === "", "49 wakeups is fine");
check(kinds(session({ wakeups: 50 })) === "wakeups", "50 wakeups is flagged");
check(kinds(session({ turns: 399, prompts: 2 })) === "", "199.5 turns per prompt is fine");
check(kinds(session({ turns: 400, prompts: 2 })) === "loop", "200 turns per prompt is a loop");
check(kinds(session({ turns: 200, prompts: 0 })) === "loop", "no human prompt counts as one");
check(kinds(session({ turns: 0, prompts: 0 })) === "", "a database source with no counts is never flagged");

console.log("session flag checks passed");
