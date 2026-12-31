import { projectAverage, spanText, weeklyOf } from "./burn.ts";
import { labelText, t } from "./i18n.ts";
import type { ProviderUsage, SourceId, UsageLimit } from "./types.ts";

/**
 * "Use … now · Next: …" on the All tab (issues #21, #32, #34). Built only from
 * the limits already in the snapshot:
 *
 * - **Now:** a tool with room on its main limit, soonest reset first among
 *   limits resetting within `HORIZON` (so room that is about to reset gets
 *   spent), then the rest by room left. The room and reset are the limit's
 *   own figures; only the tooltip's pace projection is an estimate.
 * - **Next:** the next tool in that order, or else the first tool to come
 *   back from a spent limit.
 *
 * A tool is blocked when its main limit is spent or a whole-tool limit (a
 * session or 5-hour window, a "Weekly"/"Monthly" overall cap) is at 100%. A
 * spent side pool (Grok Bot weekly, Fable weekly) never blocks the tool: it
 * is named as a caveat instead.
 *
 * Pure, so `node src/lib/useFirst.check.ts` can check it.
 */

type Source = Exclude<SourceId, "all">;

/** Room below this share of the limit counts as spent. */
const MIN_ROOM = 5;
/** A side or whole-tool limit at or past this share is named beside the suggestion. */
const CAVEAT_PERCENT = 80;
const HOUR = 3600;
const DAY = 24 * HOUR;
/** Resets further away than this (a monthly cycle) do not make a tool urgent. */
const HORIZON = 8 * DAY;
const WEEK_MIN = 6 * DAY;
const WEEK_MAX = 8 * DAY;
/** Limits that cap the whole tool rather than one model group. */
const OVERALL = /^(weekly|monthly|daily|5-hour|current session|session)\b/i;

/** A limit worth naming beside the suggestion: full, or nearly. */
export type Caveat = { label: string; usedPercent: number; resetsAt: number | null };

export type UseFirst = {
  /** The provider id: each Claude account is ranked on its own. */
  id: string;
  source: Source;
  name: string;
  /** The limit the suggestion is about ("Weekly limit", "Cursor models"). */
  label: string;
  /** When that limit resets; for a pool not started yet, a full window from now. */
  resetsAt: number;
  usedPercent: number;
  /** % of the limit left right now (reported, not estimated). */
  leftNow: number;
  /** Estimated % still unused at reset at the pace so far; 0 when on pace to run out. */
  leftAtReset: number;
  /** The fullest other limit at or past `CAVEAT_PERCENT`, if any. */
  caveat: Caveat | null;
};

/** A tool that cannot be used now, and when it comes back. */
export type Blocked = { id: string; source: Source; name: string; label: string; backAt: number | null };

export type UseFirstPlan = {
  /** Usable tools, in the order to use them; `[0]` is "now". */
  order: UseFirst[];
  /** What comes after "now": the next tool, or the first to come back. */
  next: { kind: "tool"; item: UseFirst } | { kind: "back"; item: Blocked } | null;
};

/** Money rows (on-demand spend, extra credits) are wallets, not limits that expire. */
export function isMoney(limit: UsageLimit): boolean {
  return /\$/.test(limit.detail ?? "");
}

/** Reset time, or a full window from now for a pool that has not started. */
function resetOf(limit: UsageLimit, now: number): number | null {
  if (limit.resetsAt && limit.resetsAt > now) return limit.resetsAt;
  if (!limit.resetsAt && limit.usedPercent <= 0 && limit.windowSecs) return now + limit.windowSecs;
  return null;
}

/**
 * The limits that make up a tool's main allowance: its overall weekly limit;
 * else, on a monthly plan (Cursor), the plan's monthly pools; else its weekly
 * model groups (Antigravity). Each runs a day or longer.
 */
function pools(provider: ProviderUsage, now: number): UsageLimit[] {
  const usable = (l: UsageLimit) => !isMoney(l) && (l.windowSecs ?? 0) >= DAY && resetOf(l, now) !== null;
  const weekly = weeklyOf(provider)?.limit;
  if (weekly && OVERALL.test(weekly.label)) return usable(weekly) ? [weekly] : [];
  const monthlyPlan = provider.limits.some((l) => (l.windowSecs ?? 0) > WEEK_MAX);
  const inPool = monthlyPlan
    ? (l: UsageLimit) => (l.windowSecs ?? 0) > WEEK_MAX && !OVERALL.test(l.label)
    : (l: UsageLimit) => (l.windowSecs ?? 0) >= WEEK_MIN && (l.windowSecs ?? 0) <= WEEK_MAX;
  const rows = provider.limits.filter((l) => inPool(l) && usable(l));
  // A monthly plan whose pools are all money or uncapped falls back to the ring's limit.
  if (!rows.length && monthlyPlan) {
    const hero = provider.limits.find((l) => l.label === provider.heroLabel);
    return hero && usable(hero) ? [hero] : [];
  }
  return rows;
}

/** The pool with the most room (the soonest reset on a tie): what the suggestion is about. */
export function mainLimit(provider: ProviderUsage, now: number): UsageLimit | null {
  return (
    pools(provider, now).reduce<UsageLimit | null>((best, l) => {
      if (!best) return l;
      if (l.usedPercent !== best.usedPercent) return l.usedPercent < best.usedPercent ? l : best;
      return (resetOf(l, now) ?? 0) < (resetOf(best, now) ?? 0) ? l : best;
    }, null) ?? null
  );
}

/** A limit that stops the whole tool when spent: a short window or an overall cap. */
export function wholeTool(limit: UsageLimit): boolean {
  return (
    (limit.windowSecs !== undefined && limit.windowSecs !== null && limit.windowSecs < DAY) || OVERALL.test(limit.label)
  );
}

function spent(limit: UsageLimit, now: number): boolean {
  return limit.usedPercent >= 100 - MIN_ROOM && (!limit.resetsAt || limit.resetsAt > now);
}

type Read = { usable: true; item: UseFirst } | { usable: false; blocked: Blocked } | null;

/** When a blocked tool comes back: every whole-tool stop reset, or else its soonest pool. */
function blockedBy(provider: ProviderUsage, stops: UsageLimit[], mine: UsageLimit[]): Blocked {
  const why = stops.length ? stops : mine;
  const resets = why.map((l) => l.resetsAt ?? null);
  const known = resets.every((r): r is number => r !== null);
  let backAt: number | null = null;
  if (known) backAt = stops.length ? Math.max(...resets) : Math.min(...resets);
  const label = (stops[0] ?? why.find((l) => l.resetsAt === backAt) ?? why[0]).label;
  return { id: provider.id, source: provider.source, name: provider.name, label, backAt };
}

/** Why a connected tool cannot be used now and when it comes back, or null while it can. */
export function blockedNow(provider: ProviderUsage, now: number): Blocked | null {
  if (provider.status && provider.status !== "connected") return null;
  const state = read(provider, now);
  if (state) return state.usable ? null : state.blocked;
  // No main limit to compare on (a tool with only a session window): a spent whole-tool limit still stops it.
  const stops = provider.limits.filter(
    (l) => !isMoney(l) && wholeTool(l) && l.usedPercent >= 100 && (!l.resetsAt || l.resetsAt > now),
  );
  return stops.length ? blockedBy(provider, stops, []) : null;
}

/** Estimated % unused at reset at the pace so far; 0 when on pace to run out. */
function unusedAtReset(main: UsageLimit, now: number): number {
  const projection = projectAverage(main, now);
  if (!projection) return 100 - main.usedPercent;
  return projection.runsOutAt === null ? 100 - projection.endPct : 0;
}

function suggestion(provider: ProviderUsage, main: UsageLimit, now: number): UseFirst {
  const hot = provider.limits
    .filter((l) => l !== main && !isMoney(l) && l.usedPercent >= CAVEAT_PERCENT && (!l.resetsAt || l.resetsAt > now))
    .sort((a, b) => b.usedPercent - a.usedPercent)[0];
  return {
    id: provider.id,
    source: provider.source,
    name: provider.name,
    label: main.label,
    resetsAt: resetOf(main, now) as number,
    usedPercent: main.usedPercent,
    leftNow: Math.max(0, Math.round(100 - main.usedPercent)),
    leftAtReset: Math.max(0, Math.round(unusedAtReset(main, now))),
    caveat: hot ? { label: hot.label, usedPercent: hot.usedPercent, resetsAt: hot.resetsAt ?? null } : null,
  };
}

function read(provider: ProviderUsage, now: number): Read {
  if (provider.status && provider.status !== "connected") return null;
  const main = mainLimit(provider, now);
  // No main limit with a known reset: nothing to compare this tool on.
  if (!main) return null;
  const mine = pools(provider, now);
  const stops = provider.limits.filter(
    (l) =>
      !isMoney(l) && !mine.includes(l) && wholeTool(l) && l.usedPercent >= 100 && (!l.resetsAt || l.resetsAt > now),
  );
  if (spent(main, now) || stops.length) return { usable: false, blocked: blockedBy(provider, stops, mine) };
  return { usable: true, item: suggestion(provider, main, now) };
}

/**
 * Usable tools in the order to use them, plus what comes next. Empty when
 * fewer than two tools have limits to compare (with one, there is no choice)
 * or when none is usable now.
 */
export function useFirstPlan(providers: ProviderUsage[], now: number): UseFirstPlan {
  const reads = providers.map((p) => read(p, now)).filter((r): r is NonNullable<Read> => r !== null);
  const none: UseFirstPlan = { order: [], next: null };
  if (reads.length < 2) return none;
  const soon = (item: UseFirst) => item.resetsAt - now <= HORIZON;
  const order = reads
    .flatMap((r) => (r.usable ? [r.item] : []))
    .sort((a, b) => {
      if (soon(a) !== soon(b)) return soon(a) ? -1 : 1;
      if (soon(a)) return a.resetsAt - b.resetsAt || b.leftNow - a.leftNow;
      return b.leftNow - a.leftNow || a.resetsAt - b.resetsAt;
    });
  if (!order.length) return none;
  if (order[1]) return { order, next: { kind: "tool", item: order[1] } };
  const back = reads
    .flatMap((r) => (r.usable ? [] : [r.blocked]))
    .sort((a, b) => (a.backAt ?? Infinity) - (b.backAt ?? Infinity))[0];
  return { order, next: back ? { kind: "back", item: back } : null };
}

/**
 * The hint's second line, what comes next and nothing else (issue 166): "Next: Codex",
 * or, with no other tool usable now, when a spent one comes back: "Next: Codex, back in 2h".
 * The limit's figures stay on the cards; its label and any side-pool caveat are in the tooltip.
 */
export function useFirstNext(plan: UseFirstPlan, now: number): string | null {
  const next = plan.next;
  if (next?.kind === "tool") return t("useFirst.next", { tool: next.item.name });
  if (next?.kind === "back") {
    const { name: tool, backAt } = next.item;
    if (!backAt) return t("useFirst.nextBackAfter", { tool });
    return t("useFirst.nextBackIn", { tool, time: spanText(backAt - now) });
  }
  return null;
}

/** "Grok Bot weekly is full, resets in 3h 0m." or "Gemini weekly is at 92%." */
function caveatText(c: Caveat, now: number): string {
  const limit = labelText(c.label);
  if (c.usedPercent < 100) return t("useFirst.caveatAt", { limit, percent: Math.round(c.usedPercent) });
  if (!c.resetsAt) return t("useFirst.caveatFull", { limit });
  return t("useFirst.caveatFullResets", { limit, time: spanText(c.resetsAt - now) });
}

/** The hint's tooltip: the limit's own figures, a nearly full side pool, then the estimate, labeled as one. */
export function useFirstTitle(item: UseFirst, now: number): string {
  const pace =
    item.leftAtReset > 0 ? t("useFirst.paceUnused", { percent: item.leftAtReset }) : t("useFirst.paceRunsOut");
  const used = t("useFirst.used", {
    tool: item.name,
    limit: labelText(item.label),
    percent: item.usedPercent,
    time: spanText(item.resetsAt - now),
  });
  const caveat = item.caveat ? [caveatText(item.caveat, now)] : [];
  return [used, ...caveat, pace, t("useFirst.openLimits")].join(" ");
}

/** Card keys (provider ids) with the suggested entries first, in suggestion order; the rest keep theirs. */
export function orderByUseFirst(keys: string[], order: UseFirst[]): string[] {
  const rank = (key: string) => {
    const at = order.findIndex((item) => item.id === key);
    return at < 0 ? order.length : at;
  };
  return [...keys].sort((a, b) => rank(a) - rank(b));
}
