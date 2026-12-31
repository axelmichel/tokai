import { invoke } from "@tauri-apps/api/core";
import type { SourceId } from "./types";
import { isBrowserPreview } from "./usage";

type Tool = Exclude<SourceId, "all">;

/**
 * Each tool's own page for what Tokai only shows: limits, credits and resets (issue 153). One page
 * covers them all, so a tool has one link. The app sends Rust the tool's name and Rust opens the
 * address from its own list (`dashboards.rs`, whose test keeps the two alike); `url` here is for
 * the browser preview.
 */
export const DASHBOARDS: Record<Tool, { url: string }> = {
  claude: { url: "https://claude.ai/settings/usage" },
  codex: { url: "https://chatgpt.com/settings/usage?tab=overview" },
  cursor: { url: "https://cursor.com/dashboard/billing" },
  opencode: { url: "https://opencode.ai/console/go" },
  // Google shows Antigravity's weekly limits only in its apps; the web has the AI credits.
  agy: { url: "https://one.google.com/ai/activity" },
};

export function openDashboard(source: Tool): void {
  if (isBrowserPreview) window.open(DASHBOARDS[source].url, "_blank", "noopener");
  else void invoke("open_dashboard", { source }).catch(() => undefined);
}
