import { withAccount } from "./accounts.ts";
import { cadenceText, labelText, t } from "./i18n.ts";
import { limitResetTime } from "./resetClock.ts";
import type { ProviderUsage, UsageLimit, UsageSnapshot } from "./types.ts";
import { isMoney, wholeTool } from "./useFirst.ts";

const SHORT_NAMES: Record<string, string> = { claude: "Claude", codex: "Codex", cursor: "Cursor" };

/** A limit at or past this share lights the tray icon's warning dot. */
export const TRAY_WARN_PERCENT = 80;

/**
 * Longest tooltip, in UTF-16 units. Windows keeps 128 including the closing
 * null and cuts the rest mid-word, so every platform gets at most 127.
 */
export const TOOLTIP_MAX = 127;

/**
 * The limit the panel's ring shows for a tool: its `heroLabel` row; without
 * one (Claude), its fullest whole-tool limit (session, 5-hour, weekly), never
 * a per-model pool or a wallet.
 */
export function trayMainLimit(provider: ProviderUsage): UsageLimit | null {
  const hero = provider.limits.find((l) => l.label === provider.heroLabel);
  if (hero) return hero;
  const fullest = (rows: UsageLimit[]) =>
    rows.reduce<UsageLimit | null>((top, l) => (!top || l.usedPercent > top.usedPercent ? l : top), null);
  const plain = provider.limits.filter((l) => !isMoney(l));
  return fullest(plain.filter(wholeTool)) ?? fullest(plain) ?? provider.limits[0] ?? null;
}

const HOUR = 3600;
const DAY = 24 * HOUR;

/**
 * What kind of reset a limit has, from its window length (#74): "5-hour", "daily", "weekly",
 * "monthly". Null when the window is unknown or none of those: the tag is left out, never guessed.
 */
export function cadence(windowSecs: number | null | undefined): string | null {
  if (!windowSecs || windowSecs <= 0) return null;
  if (windowSecs < DAY - HOUR) return `${Math.round(windowSecs / HOUR)}-hour`;
  if (Math.abs(windowSecs - DAY) <= HOUR) return "daily";
  if (Math.abs(windowSecs - 7 * DAY) <= DAY) return "weekly";
  if (windowSecs >= 28 * DAY && windowSecs <= 31 * DAY) return "monthly";
  return null;
}

/** One tool's figures, before they are fitted into a line. */
type ToolLine = {
  name: string;
  pct: number;
  resets: string | null;
  /** The reset on the clock, "Fri 18:25"; null when not known. */
  clock: string | null;
  cadence: string | null;
  hot: UsageLimit[];
};

const pct = (n: number) => `${Math.round(n)}%`;

/** How much of a tool's line is written (`lineText`). */
type Detail = "full" | "no-clock" | "no-cadence" | "no-reset" | "top-side" | "count" | "bare";

/** How much each line says, from most to least: what does not fit is dropped in this order. */
const DETAILS: readonly Detail[] = ["full", "no-clock", "no-cadence", "no-reset", "top-side", "count", "bare"];

function sideText(tool: ToolLine, detail: Detail): string {
  if (!tool.hot.length || detail === "bare") return "";
  if (detail === "count") return ` (+${tool.hot.length} ≥${TRAY_WARN_PERCENT}%)`;
  const shown = detail === "top-side" ? tool.hot.slice(0, 1) : tool.hot;
  const parts = shown.map((l) => `${labelText(l.label)} ${pct(l.usedPercent)}`);
  if (tool.hot.length > shown.length) parts.push(t("tray.more", { count: tool.hot.length - shown.length }));
  return ` (${parts.join(", ")})`;
}

/** "Cursor 4% (Grok Bot weekly 94%) · resets in 2d 4h (weekly) · Fri 18:25", with as much as `detail` allows. */
function lineText(tool: ToolLine, detail: Detail): string {
  const withKind = detail === "full" || detail === "no-clock";
  const withReset = withKind || detail === "no-cadence";
  const kind = withKind && tool.cadence ? ` (${cadenceText(tool.cadence)})` : "";
  const clock = detail === "full" && tool.clock ? ` · ${tool.clock}` : "";
  const reset = withReset && tool.resets ? ` · ${t("detail.resetsIn", { time: tool.resets })}${kind}${clock}` : "";
  return `${tool.name} ${pct(tool.pct)}${sideText(tool, detail)}${reset}`;
}

/** Cuts `text` to `max` UTF-16 units, ending in "…" when it had to cut. */
function clip(text: string, max: number): string {
  return text.length <= max ? text : `${text.slice(0, max - 1).trimEnd()}…`;
}

/** A connected tool's main figure, its reset and any other limit at the warning line. */
function toolLine(provider: ProviderUsage, now: number): ToolLine | null {
  if (provider.status && provider.status !== "connected") return null;
  const main = trayMainLimit(provider);
  if (!main) return null;
  const hot = provider.limits
    .filter((l) => l !== main && l.usedPercent >= TRAY_WARN_PERCENT)
    .sort((a, b) => b.usedPercent - a.usedPercent);
  const known = main.resetsIn && main.resetsIn !== "unknown" && main.resetsIn !== "n/a";
  return {
    name: withAccount(SHORT_NAMES[provider.source] ?? provider.name, provider),
    pct: main.usedPercent,
    resets: known ? main.resetsIn : null,
    clock: limitResetTime(main, now),
    cadence: cadence(main.windowSecs),
    hot,
  };
}

/**
 * The tray's status, and whether to light the warning dot.
 *
 * - `tooltip`: "Tokai" and one line per connected tool,
 *   "Claude 33% · resets in 3d 4h (weekly) · Fri 18:25", fitted into `TOOLTIP_MAX` by
 *   dropping, in order, the clock times, the kinds of reset, the reset times, all but the fullest side limit, the side
 *   limits' names (a count stays), then the counts. Every tool keeps its main figure.
 * - `menu` (Linux, where not every tray host shows the tooltip): the same figures on one
 *   line for the tray menu's first entry, "Claude 33%, Cursor 4% (Grok Bot weekly 94%)".
 *
 * Each tool shows the limit its ring shows in the panel. The dot lights when
 * any limit is at `TRAY_WARN_PERCENT` or more, and every limit that lights it
 * is named: the main one as the tool's figure, any other (a side pool such as
 * Grok Bot weekly, a spend cap) by its own name in parentheses.
 */
export function trayStatus(
  snapshot: UsageSnapshot,
  now = Date.now() / 1000,
): { tooltip: string; menu: string; warn: boolean } {
  const tools = snapshot.providers.flatMap((p) => toolLine(p, now) ?? []);
  const warn = tools.some((tool) => tool.pct >= TRAY_WARN_PERCENT || tool.hot.length > 0);
  if (!tools.length) return { tooltip: "Tokai", menu: t("tray.noLimits"), warn };
  const menu = tools.map((tool) => lineText(tool, "no-reset")).join(", ");
  for (const detail of DETAILS) {
    const tooltip = ["Tokai", ...tools.map((tool) => lineText(tool, detail))].join("\n");
    if (tooltip.length <= TOOLTIP_MAX) return { tooltip, menu, warn };
  }
  const bare = ["Tokai", ...tools.map((tool) => lineText(tool, "bare"))].join("\n");
  return { tooltip: clip(bare, TOOLTIP_MAX), menu, warn };
}
