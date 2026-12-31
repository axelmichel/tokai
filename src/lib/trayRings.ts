import { accountOf } from "./accounts.ts";
import { spanText, weeklyOf } from "./burn.ts";
import { labelText, t } from "./i18n.ts";
import { limitPace } from "./limitPace.ts";
import { limitResetTime } from "./resetClock.ts";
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
   * The ring's color: how fast the limit burns (`paceTone`). Green on an even pace, amber more
   * than 10 points ahead of it (the panel bar's pace rule, `limitPace`), red at twice the even
   * pace or more with at least half used. Red when the tool is blocked or the ring's limit is
   * spent. On purpose not the bar's color (how full it is): late in a window a ring on pace stays
   * green above a red bar, and its card row says "on pace".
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

/** "Weekly limit 62%", the limit's name in the chosen language. */
const shareOf = (l: UsageLimit) => `${labelText(l.label)} ${pct(l.usedPercent)}`;

const known = (l: UsageLimit) => !!l.resetsIn && l.resetsIn !== "unknown" && l.resetsIn !== "n/a";

/**
 * The status after the tool's name: "Weekly limit reached, back in 2h 10m" when blocked,
 * "over today's budget (Weekly 62%, today's budget 43%)" past today's even share,
 * "above pace (Weekly 40%, pace now 36%, today's budget 43%)" past the even pace now,
 * else "on budget (…)". The words follow the ring's color: a green ring (within 10 points of an
 * even pace) past today's budget says "on pace (Weekly 48%, pace now 41%, today's budget 43%)",
 * never "over today's budget".
 */
function summaryOf(
  ring: UsageLimit,
  budget: number | null,
  pace: number | null,
  tone: Tone,
  blocked: Blocked | null,
  now: number,
): string {
  if (blocked) {
    const limit = labelText(blocked.label);
    return blocked.backAt !== null && blocked.backAt > now
      ? t("tray.reachedBack", { limit, time: spanText(blocked.backAt - now) })
      : t("limit.reachedOf", { limit });
  }
  const share = shareOf(ring);
  if (budget === null) return share;
  if (tone === "good") {
    if (pace !== null && ring.usedPercent > budget) return t("tray.onPaceOf", { share, pace, budget });
    return t("tray.onBudget", { share, budget });
  }
  if (ring.usedPercent > budget) return t("tray.overBudget", { share, budget });
  if (pace !== null && ring.usedPercent > pace) return t("tray.abovePace", { share, pace, budget });
  return t("tray.onBudget", { share, budget });
}

/** "resets in 4d 2h · Fri 18:25": the countdown, then the clock when the time is known (issue 155). */
function resetText(l: UsageLimit, now: number): string {
  const time = limitResetTime(l, now);
  return `${t("detail.resetsIn", { time: l.resetsIn })}${time ? ` · ${time}` : ""}`;
}

/** The menu's second line: "Weekly 62% · today's budget 43% · resets in 4d 2h · Fri 18:25". */
function headOf(ring: UsageLimit, budget: number | null, now: number): string {
  const parts = [shareOf(ring)];
  if (budget !== null) parts.push(t("tray.budget", { budget }));
  if (known(ring)) parts.push(resetText(ring, now));
  return parts.join(" · ");
}

/**
 * "Weekly 62% · resets in 4d 2h · Fri 18:25", with the dot the panel's bar has (how full it is). `onPace`
 * says why a green ring sits above a fuller bar: "Weekly 85% · on pace · resets in 2h · 18:25".
 */
const limitRow = (l: UsageLimit, now: number, onPace = false) => ({
  tone: usageLevel(l.usedPercent),
  text: [shareOf(l), ...(onPace ? [t("tray.onPace")] : []), ...(known(l) ? [resetText(l, now)] : [])].join(" · "),
});

/** One tool's card: "Tokai: Codex alert" (or "Tokai: Codex"), its status, then its limits, main one first. */
function tipOf(name: string, alert: boolean, tone: Tone, summary: string, limits: UsageLimit[], now: number): TrayTip {
  const title = alert ? t("tray.alert", { tool: name }) : `Tokai: ${name}`;
  // The ring's limit comes first; its dot is the bar's color, which can be amber or red under a green ring.
  const onPace = (l: UsageLimit, i: number) => i === 0 && tone === "good" && usageLevel(l.usedPercent) !== "good";
  const rows = [
    { tone, text: summary.charAt(0).toUpperCase() + summary.slice(1) },
    ...limits.map((l, i) => limitRow(l, now, onPace(l, i))),
  ];
  const text = [`${tone === "good" ? "✅" : "⚠️"} ${title}`, ...rows.map((r) => `${DOT[r.tone]} ${r.text}`)].join("\n");
  return { title, alert, tone, rows, text };
}

/**
 * How fast a limit burns. Green within 10 points of an even pace (`limitPace`, the mark on the
 * panel's bars), amber further ahead, red at twice the even share or more once the limit is at
 * least half used (its bar amber or red). Without that floor, early in a window a little use is
 * already twice the tiny even share: 15% six hours into a week would be red. A limit with no
 * known window has no pace: its fill level decides, as on the panel's bar.
 */
export function paceTone(limit: UsageLimit, now: number): Tone {
  if (limit.usedPercent >= 100) return "bad";
  const pace = limitPace(limit, now);
  if (!pace) return usageLevel(limit.usedPercent);
  if (!pace.ahead) return "good";
  const halfUsed = usageLevel(limit.usedPercent) !== "good";
  return halfUsed && limit.usedPercent >= 200 * pace.elapsed ? "bad" : "warn";
}

/** A connected tool's ring, or null when it has no limit to draw. */
export function trayRing(provider: ProviderUsage, now: number): TrayRing | null {
  if (provider.status && provider.status !== "connected") return null;
  const ring = budgetLimit(provider) ?? trayMainLimit(provider);
  if (!ring) return null;
  const budget = dayBudget(ring, now);
  const pace = evenShare(ring, now);
  const blocked = blockedNow(provider, now);
  const tone: Tone = blocked ? "bad" : paceTone(ring, now);
  const summary = summaryOf(ring, budget, pace, tone, blocked, now);
  const rest = provider.limits.filter((l) => l !== ring && !isMoney(l)).sort((a, b) => b.usedPercent - a.usedPercent);
  const others = rest.map(shareOf);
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
    lines: [`${DOT[tone]} ${provider.name}: ${summary}`, headOf(ring, budget, now), ...others],
    tip: tipOf(provider.name, alert, tone, summary, [ring, ...rest], now),
  };
}

/** Rings for each connected tool the user keeps in the tray, in snapshot order. */
export function trayRings(snapshot: UsageSnapshot, hidden: readonly string[], now: number): TrayRing[] {
  return snapshot.providers.flatMap((p) => (hidden.includes(p.source) ? [] : (trayRing(p, now) ?? [])));
}
