import { accountOf } from "./accounts.ts";
import { spanText, weeklyOf } from "./burn.ts";
import { trayMainLimit } from "./trayStatus.ts";
import type { ProviderUsage, UsageLimit, UsageSnapshot } from "./types.ts";
import { type UsageLevel, usageLevel } from "./usageTone.ts";
import { type Blocked, blockedNow, isMoney } from "./useFirst.ts";

const DAY = 86_400;

export type Tone = UsageLevel;

/** One tool's tray ring: what to draw, its row in the hover card, and its menu lines. */
export type TrayRing = {
  /** The tray icon's id: the tool, plus `@<key>` for a second Claude account. */
  id: string;
  source: ProviderUsage["source"];
  name: string;
  /** Used share of the ring's limit, 0–100, rounded so a refresh that changes nothing redraws nothing. */
  used: number;
  /** Where the white dent sits: the share the limit may reach by the end of today. Null for windows under a day. */
  budget: number | null;
  /**
   * The tool cannot be used now: its main limit or a whole-tool limit is spent (the Use-first
   * rule, `blockedNow`). The red "!" badge. A full side pool (Fable weekly) never raises it.
   */
  alert: boolean;
  /**
   * The ring's color. Its limit's level, as the panel's bar shows it: green under 50%, amber
   * from 50%, red from 80%. Amber too, below 50%, when use is ahead of an even pace. Red when
   * the tool is blocked.
   */
  tone: Tone;
  /** The tool's row in the hover card, after its name: "above pace (Weekly 40%, pace now 36%, today's budget 43%)". */
  summary: string;
  /** Every limit, for the ring's tray menu (Linux). */
  lines: string[];
  /** This tool's hover card. */
  tip: TrayTip;
};

/** A ring's hover card: "Tokai: Codex alert", its burn status, then a colored row per limit. */
export type TrayTip = {
  title: string;
  alert: boolean;
  /** The ring's tone: the color of the mark beside the title. */
  tone: Tone;
  rows: { tone: Tone; text: string }[];
  /** The card as plain text, for Linux trays, which show it on hover (the item's tooltip). */
  text: string;
};

const DOT: Record<Tone, string> = { good: "🟢", warn: "🟡", bad: "🔴" };

/**
 * The share of a limit an even pace may use by the end of the local day:
 * `(end of today - window start) / window`. A weekly limit on its third day
 * allows 3/7 = 43%. Null for windows shorter than a day (no daily budget).
 */
export function dayBudget(limit: UsageLimit, now: number): number | null {
  const midnight = new Date(now * 1000);
  midnight.setHours(24, 0, 0, 0);
  return evenShare(limit, midnight.getTime() / 1000);
}

/** The share an even pace reaches at `at` (capped at the reset); null for windows under a day. */
function evenShare(limit: UsageLimit, at: number): number | null {
  if (!limit.resetsAt || !limit.windowSecs || limit.windowSecs < DAY) return null;
  const start = limit.resetsAt - limit.windowSecs;
  const until = Math.min(at, limit.resetsAt);
  return Math.round(Math.min(Math.max((until - start) / limit.windowSecs, 0), 1) * 100);
}

/** The limit a daily budget applies to: the weekly limit, else the fullest window of a day or more (Cursor's month). */
function budgetLimit(provider: ProviderUsage): UsageLimit | null {
  const weekly = weeklyOf(provider)?.limit;
  if (weekly) return weekly;
  const long = provider.limits.filter((l) => !isMoney(l) && l.resetsAt && (l.windowSecs ?? 0) >= DAY);
  return long.reduce<UsageLimit | null>((top, l) => (!top || l.usedPercent > top.usedPercent ? l : top), null);
}

const pct = (n: number) => `${Math.round(n)}%`;

const known = (l: UsageLimit) => !!l.resetsIn && l.resetsIn !== "unknown" && l.resetsIn !== "n/a";

/**
 * The status after the tool's name: "Weekly limit reached, back in 2h 10m" when blocked,
 * "over today's budget (Weekly 62%, today's budget 43%)" past today's even share,
 * "above pace (Weekly 40%, pace now 36%, today's budget 43%)" past the even pace now,
 * else "on budget (…)".
 */
function summaryOf(
  ring: UsageLimit,
  budget: number | null,
  pace: number | null,
  blocked: Blocked | null,
  now: number,
): string {
  if (blocked) {
    const back = blocked.backAt !== null && blocked.backAt > now ? `, back in ${spanText(blocked.backAt - now)}` : "";
    return `${blocked.label} reached${back}`;
  }
  const share = `${ring.label} ${pct(ring.usedPercent)}`;
  if (budget === null) return share;
  if (ring.usedPercent > budget) return `over today's budget (${share}, today's budget ${budget}%)`;
  if (pace !== null && ring.usedPercent > pace)
    return `above pace (${share}, pace now ${pace}%, today's budget ${budget}%)`;
  return `on budget (${share}, today's budget ${budget}%)`;
}

/** The menu's second line: "Weekly 62% · today's budget 43% · resets in 4d 2h". */
function headOf(ring: UsageLimit, budget: number | null): string {
  const parts = [`${ring.label} ${pct(ring.usedPercent)}`];
  if (budget !== null) parts.push(`today's budget ${budget}%`);
  if (known(ring)) parts.push(`resets in ${ring.resetsIn}`);
  return parts.join(" · ");
}

/** "Weekly 62% · resets in 4d 2h", with the dot the panel's bar has. */
const limitRow = (l: UsageLimit) => ({
  tone: usageLevel(l.usedPercent),
  text: `${l.label} ${pct(l.usedPercent)}${known(l) ? ` · resets in ${l.resetsIn}` : ""}`,
});

/** One tool's card: "Tokai: Codex alert" (or "Tokai: Codex"), its status, then its limits, main one first. */
function tipOf(name: string, alert: boolean, tone: Tone, summary: string, limits: UsageLimit[]): TrayTip {
  const title = alert ? `Tokai: ${name} alert` : `Tokai: ${name}`;
  const rows = [{ tone, text: summary.charAt(0).toUpperCase() + summary.slice(1) }, ...limits.map(limitRow)];
  const text = [`${tone === "good" ? "✅" : "⚠️"} ${title}`, ...rows.map((r) => `${DOT[r.tone]} ${r.text}`)].join("\n");
  return { title, alert, tone, rows, text };
}

/** A connected tool's ring, or null when it has no limit to draw. */
export function trayRing(provider: ProviderUsage, now: number): TrayRing | null {
  if (provider.status && provider.status !== "connected") return null;
  const ring = budgetLimit(provider) ?? trayMainLimit(provider);
  if (!ring) return null;
  const budget = dayBudget(ring, now);
  const pace = evenShare(ring, now);
  const ahead = pace !== null && ring.usedPercent > pace;
  const blocked = blockedNow(provider, now);
  const level = usageLevel(ring.usedPercent);
  const tone: Tone = blocked ? "bad" : level === "good" && ahead ? "warn" : level;
  const summary = summaryOf(ring, budget, pace, blocked, now);
  const rest = provider.limits.filter((l) => l !== ring && !isMoney(l)).sort((a, b) => b.usedPercent - a.usedPercent);
  const others = rest.map((l) => `${l.label} ${pct(l.usedPercent)}`);
  const alert = !!blocked;
  const account = accountOf(provider);
  return {
    id: account ? `${provider.source}@${account}` : provider.source,
    source: provider.source,
    name: provider.name,
    used: Math.round(ring.usedPercent),
    budget,
    alert,
    tone,
    summary,
    lines: [`${DOT[tone]} ${provider.name}: ${summary}`, headOf(ring, budget), ...others],
    tip: tipOf(provider.name, alert, tone, summary, [ring, ...rest]),
  };
}

/** Rings for each connected tool the user keeps in the tray, in snapshot order. */
export function trayRings(snapshot: UsageSnapshot, hidden: readonly string[], now: number): TrayRing[] {
  return snapshot.providers.flatMap((p) => (hidden.includes(p.source) ? [] : (trayRing(p, now) ?? [])));
}
