import { t } from "./i18n.ts";
import type { SourceId } from "./types";

export type ProviderSource = Exclude<SourceId, "all">;

/**
 * The terminal command that signs a tool in, shown with a Copy button in Analytics → Sources
 * (issue 170). Checked against each tool's own `--help` (2026-12-21): `claude auth login`,
 * `codex login`, `agent login` (Cursor CLI), `opencode auth login`. agy has no login subcommand;
 * it asks on start. Tokai only shows these; it never runs them.
 */
export const SIGN_IN_COMMANDS: Record<ProviderSource, string> = {
  claude: "claude auth login",
  codex: "codex login",
  cursor: "agent login",
  opencode: "opencode auth login",
  agy: "agy",
};

/** What to do once the command runs, or the other way to sign in. */
export const afterSignIn = (source: ProviderSource): string => t(`connect.${source}.after`);

/** Numbered steps on a tool that is not connected; step 2 points at the command under them. */
export const connectSteps = (source: ProviderSource): string[] => [
  t(`connect.${source}.install`),
  t(`connect.${source}.signIn`),
  t("connect.picksUp"),
];
