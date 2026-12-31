import { invoke, isTauri } from "@tauri-apps/api/core";
import { createSignal } from "solid-js";
import { presentSources } from "./presentSources";
import type { Checkup, RepairResult, UsageHistory, UsageSnapshot } from "./types";

const [lastCheckup, setLastCheckup] = createSignal<Checkup | null>(null);

/** The last read, with every tool that has a folder; `checkupInUse` leaves out the ones not in use. */
export { lastCheckup };

/** The tools Checkup judges, in the order it shows them. */
export const CHECKUP_TOOLS = ["claude", "codex"] as const;
type CheckupTool = (typeof CHECKUP_TOOLS)[number];

/** A checkup of the tools in use, and the tools it leaves out. */
export type CheckupInUse = Checkup & {
  /** Has a folder, but is not set up and left no recent tokens. */
  hidden: CheckupTool[];
  /** Looks that way so far, while the snapshot or the history is still loading. */
  waiting: CheckupTool[];
};

/**
 * Leaves out a tool that is not in use (issue 185), by the sidebar's rule
 * (`presentSources`): not set up and no measured tokens. Someone with only an
 * API key is not set up either, but their tokens keep them. A tool whose
 * history could not be read stays: nothing says it has no tokens.
 */
export function checkupInUse(
  read: Checkup,
  snapshot: Pick<UsageSnapshot, "providers" | "pending">,
  history: Pick<UsageHistory, "buckets" | "sources"> | null,
  loading: boolean,
): CheckupInUse {
  const present = presentSources(snapshot, history?.buckets ?? []);
  const unread = (tool: CheckupTool) =>
    !history || history.sources.some((s) => s.source === tool && s.status === "error");
  const out = CHECKUP_TOOLS.filter((tool) => !present.includes(tool) && (loading || !unread(tool)));
  const kept = <T extends { tool: CheckupTool }>(rows: T[]) => rows.filter((row) => !out.includes(row.tool));
  const found = out.filter((tool) => [...read.checks, ...read.errors].some((row) => row.tool === tool));
  return {
    checks: kept(read.checks),
    repairs: kept(read.repairs),
    errors: kept(read.errors),
    hidden: loading ? [] : found,
    waiting: loading ? found : [],
  };
}

/** Settings still missing their target: the summary's count and the dot on the Checkup tab. */
export const checkupPending = (checkup: Checkup | null): number => checkup?.checks.filter((c) => !c.ok).length ?? 0;

/** Claude Code and Codex settings judged against their targets. Reads only. */
export async function getCheckup(): Promise<void> {
  const checkup = isTauri() ? await invoke<Checkup>("get_checkup") : (await import("../mocks/checkup")).sampleCheckup();
  setLastCheckup(checkup);
}

/** Auto Fix: backs up each changed file, then writes the ticked repairs. */
export async function applyRepairs(ids: string[]): Promise<RepairResult> {
  if (!isTauri()) {
    return { backups: ["~/.claude/settings.json.tokai-backup"], updated: ["~/.claude/settings.json"] };
  }
  return invoke<RepairResult>("apply_repairs", { ids });
}
