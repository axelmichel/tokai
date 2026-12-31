/**
 * Self-check for the Active agents list. Run: `node src/lib/sessions.check.ts`
 * (Node 22.18+ strips the types).
 */
import { burnShares, sessionsFor, shareTitle, TOOL_NAMES } from "./sessions.ts";
import type { ActiveSession } from "./types.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}
const session = (source: ActiveSession["source"], hourTokens: number): ActiveSession => ({
  source,
  id: source,
  title: "",
  project: "",
  model: "",
  startedAt: 0,
  lastAt: 0,
  hourTokens,
  contextTokens: 0,
  reads: 0,
  wakeups: 0,
  turns: 0,
  prompts: 0,
  subagents: [],
  subagentCount: 0,
});

// A11: with Claude Code picked, only its sessions show, and its share is of its own tokens.
const all = [session("claude", 100), session("agy", 300), session("opencode", 100)];
const claude = sessionsFor(all, "claude");
assert(claude.length === 1 && claude[0].source === "claude", `A11: Claude filter shows ${claude.length} sessions`);
assert(burnShares(claude)[0] === 1, "A11: other tools dilute the picked tool's burn share");
assert(sessionsFor(all, "all").length === 3, "A11: All lost sessions");
assert(TOOL_NAMES.agy === "Antigravity" && TOOL_NAMES.opencode === "OpenCode", "A11: tool names");

// Issue 136: Claude's subagents count in their session, Codex's on rows of their own.
const lead = (source: ActiveSession["source"]) => shareTitle({ ...session(source, 1_200), subagentCount: 2 });
assert(lead("claude") === "1,200 tokens in the last hour, its subagents included", `claude: ${lead("claude")}`);
assert(lead("codex").endsWith("Its subagents count on their own rows."), `codex: ${lead("codex")}`);
assert(!shareTitle(session("claude", 5)).includes("subagents"), "a session with no subagents mentions them");

if (failures.length) throw new Error(`sessions checks failed:\n${failures.join("\n")}`);
console.log("sessions checks passed");
