import { createSignal } from "solid-js";
import { english } from "./i18n";
import { type LeakIssue, leakMeasure, leakTitle } from "./insights";
import { flagHint, flagLabel, type SessionFlag } from "./sessionFlags";
import { TOOL_NAMES } from "./sessions";
import type { ActiveSession, ConfigCheck } from "./types";

/**
 * Copy-to-agent prompts for the Checkup tab and the Active agents flags,
 * after Token Furnace's `issuePrompt` / `sessionFixPrompt`. Each one carries
 * what another agent needs to find the problem, why it costs tokens and
 * what to change. They stay in English in every language: an agent reads
 * them, and writes its rules beside the ones already there.
 */

/** Where each tool keeps the rules its agent follows. */
const RULES: Record<ActiveSession["source"], string> = {
  claude: "CLAUDE.md",
  codex: "AGENTS.md",
  cursor: ".cursor/rules",
  opencode: "AGENTS.md",
  agy: "AGENTS.md",
};

const WHY: Record<SessionFlag["kind"], string> = {
  context:
    "Every tool call re-reads the whole context. A turn at 500k costs about five times a turn at 100k, and auto-compact on a 1M model waits until about 1M.",
  "long-lived":
    "A session open for many hours carries summaries of many unrelated tasks, so every turn pays for old work.",
  reads:
    "Each read in the main session is paid at its full context size. A cheap read-only subagent pays it at a small context and returns a short answer.",
  wakeups:
    "Each teammate message, task notification or cross-session message starts a turn that re-reads the full context.",
  loop: "Hundreds of turns per human prompt means a /goal or autonomous loop kept going with no stop condition.",
};

const FIX: Record<SessionFlag["kind"], string> = {
  context: "Compact (/compact) or hand off to a fresh session between meaningful phases.",
  "long-lived": "Commit, end the session, and start one fresh session per task with a short handoff.",
  reads: "Send multi-range reads, greps and log parsing to a cheap read-only subagent.",
  wakeups: "Ask subagents and teammates for one report at the end; wait with one blocking command.",
  loop: "Give each /goal or autonomous loop a stop condition and a turn or time budget.",
};

export function sessionFixPrompt(s: ActiveSession, flag: SessionFlag, title: string): string {
  const tool = TOOL_NAMES[s.source] ?? s.source;
  const rules = RULES[s.source] ?? "AGENTS.md";
  return [
    `Token leak to fix in one ${tool} session: ${flagLabel(flag, english)}.`,
    "",
    "Find the session:",
    `- Agent: ${tool}`,
    `- Session ID: ${s.id}`,
    `- Project: ${s.project || "unknown"}`,
    `- Title: ${title || "(untitled)"}`,
    `- State: ${s.model || "unknown model"}, ${s.turns} recent turns, context ${Math.round(s.contextTokens / 1000)}k`,
    "",
    `Measured: ${flagHint(flag, english)}`,
    `Why it costs tokens: ${WHY[flag.kind]}`,
    "",
    "What to do:",
    "1. Read the transcript and find the turns behind the measurement above, such as the most repeated tool calls or the point where the context grew past the target.",
    `2. If the cause is specific to this task, fix it in this session: ${FIX[flag.kind]}`,
    `3. If the same mistake would repeat in other sessions, add a short rule to ${rules} instead (the project's, or the global one). Write it as an instruction to the agent.`,
    "",
    "Report what you changed, where, and how to check that it worked.",
  ].join("\n");
}

/** Sessions listed in a history leak prompt; the rest are counted. */
const LISTED = 10;

export function leakFixPrompt(issue: LeakIssue): string {
  const tool = TOOL_NAMES[issue.source];
  const day = (t: number) => new Date(t * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short" });
  const listed = issue.sessions.slice(0, LISTED);
  const more = issue.sessions.length - listed.length;
  return [
    `Token leak to fix across ${issue.sessions.length} past ${tool} sessions: ${leakTitle(issue.kind, english)}.`,
    `They used ${Math.round(issue.share * 100)}% of the weighted tokens of the last 30 days.`,
    "",
    `Why it costs tokens: ${WHY[issue.kind]}`,
    "",
    "Sessions, largest first:",
    ...listed.map(
      (s) =>
        `- ${s.path} (${s.project || "unknown project"}, ${day(s.lastAt)}: ${leakMeasure(s, issue.kind, english)})`,
    ),
    ...(more > 0 ? [`- and ${more} more`] : []),
    "",
    "What to do:",
    "1. Read the listed transcripts and find what they have in common, such as the most repeated tool calls or the point where the context grew past the target.",
    `2. The usual fix: ${FIX[issue.kind]}`,
    `3. Add a short rule to ${RULES[issue.source]} (the global one when the cause repeats across projects) so new sessions avoid it. Write it as an instruction to the agent.`,
    "",
    "Report what you changed, where, and how to check that it worked.",
  ].join("\n");
}

export function checkFixPrompt(c: ConfigCheck): string {
  const tool = TOOL_NAMES[c.tool];
  const file = c.file || (c.tool === "claude" ? "~/.claude/settings.json" : "~/.codex/config.toml");
  const lines = [
    `${tool} setting to fix: ${c.name}.`,
    "",
    `Found: ${c.detail}`,
    `Target: ${c.target}.`,
    "",
    "What to do:",
  ];
  if (c.id.startsWith("claude-memory")) {
    lines.push(
      "1. Open the MEMORY.md named above. Claude Code loads only its first 200 lines.",
      "2. Keep one short line per memory in the index and move detail into the topic files it links to.",
      "3. Delete entries that are wrong or no longer used.",
    );
  } else {
    lines.push(
      `1. Back up ${file}, then set ${c.name.toLowerCase()} to ${c.target}. Keep every other setting, and keep a value that is already lower.`,
      c.tool === "claude"
        ? "2. If the same CLAUDE_CODE_* variable is also exported in a shell profile, make it match or remove it, so the two do not disagree."
        : `2. Check that no [profiles.*] table in ${file} sets it to something else.`,
      `3. Restart ${tool} sessions so they load the change.`,
    );
  }
  lines.push("", "Report what you changed and how to check that it worked.");
  return lines.join("\n");
}

/**
 * Copy buttons that say "Copied" for a moment: `copied(key)` is true for the
 * button that copied last. A refused clipboard leaves the label as it was.
 */
export function createCopy() {
  const [last, setLast] = createSignal<string | null>(null);
  async function copy(key: string, text: string) {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      return;
    }
    setLast(key);
    window.setTimeout(() => setLast((k) => (k === key ? null : k)), 1500);
  }
  return { copied: (key: string) => last() === key, copy };
}
