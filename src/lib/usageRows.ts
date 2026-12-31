import { pendingFor, sourceOfId } from "./accounts";
import { detailText, t, whyText } from "./i18n.ts";
import { expiryTitle } from "./resetClock.ts";
import type { ProviderUsage, UsageSnapshot } from "./types";

/** Value rows (no cap, no bar) sit in a bottom section; limit resets close it. */
export const RESETS_LABEL = "Limit resets";

export function bottomRows<T extends { label: string }>(rows: readonly T[]): T[] {
  return [...rows.filter((row) => row.label !== RESETS_LABEL), ...rows.filter((row) => row.label === RESETS_LABEL)];
}

/** What a value row says. The Team row's value is the team's own name. */
export const rowDetail = (row: { label: string; detail: string }): string =>
  row.label === "Team" ? row.detail : detailText(row.detail);

/** A tool's value rows in that order; hovering its limit resets says when the soonest expires (issue 155). */
export function valueRows(
  provider: ProviderUsage | undefined,
  nowSecs = Date.now() / 1000,
): { label: string; detail: string; title?: string }[] {
  return bottomRows(provider?.info ?? []).map((row) => {
    const shown = { ...row, detail: rowDetail(row) };
    return row.label === RESETS_LABEL ? { ...shown, title: expiryTitle(provider?.resets, nowSecs) } : shown;
  });
}

/** What the API row says for providers whose API spend Tokai cannot read yet. */
export const apiSeparate = () => t("api.separate");

/** Figures older than this get an age label so stale data never passes as live. */
const STALE_AFTER_SECS = 10 * 60;

/** "12m", "3h", "2d": an age in its largest whole unit. */
export function ageText(secs: number): string {
  if (secs < 3600) return `${Math.floor(secs / 60)}m`;
  if (secs < 86_400) return `${Math.floor(secs / 3600)}h`;
  return `${Math.floor(secs / 86_400)}d`;
}

/**
 * "as of 12h ago" for old figures; null while they are fresh or undated. Figures
 * kept from before a failed read (`failed`) always say so.
 */
export function staleLabel(fetchedAt: number | null | undefined, nowMs = Date.now(), failed = false): string | null {
  if (!fetchedAt) return null;
  const age = Math.floor(nowMs / 1000) - fetchedAt;
  if (age < STALE_AFTER_SECS) return failed ? t("stale.notRefreshed") : null;
  return t("stale.asOf", { time: ageText(age) });
}

/** The sentence a tab or card shows when a provider has no figures, or why its last read failed. */
export function unavailableNote(
  name: string,
  status: "connected" | "not_set_up" | "error" | undefined,
  reason: string | undefined,
  offline = false,
): string {
  const why = whyText(reason?.trim() ?? "");
  if (status === "not_set_up") return t("note.notConnected", { tool: name, reason: why }).trim();
  if (status === "error" && offline) return t("note.readsAgain", { reason: why || t("note.offline", { tool: name }) });
  if (status === "error") return t("note.error", { tool: name, reason: why }).trim();
  return why || t("note.noFigures", { tool: name });
}

/** Sources' status for one tool. A tool the refresh is still checking says so. */
export function sourceStatus(
  snapshot: Pick<UsageSnapshot, "providers" | "pending">,
  source: string,
): "connected" | "not_set_up" | "error" | "checking" {
  if (pendingFor(snapshot, source)) return "checking";
  const p = snapshot.providers.find((x) => x.source === source);
  if (p) return p.status ?? "connected";
  // One missing from a loaded snapshot was never set up.
  return snapshot.providers.length ? "not_set_up" : "connected";
}

const hasFigures = (p: ProviderUsage) => p.limits.length > 0 || (p.info?.length ?? 0) > 0;

/**
 * A provider whose read failed (an expired sign-in, a network error) keeps its
 * last figures and their read time, marked as an error, so the user sees them
 * with their age instead of losing them. Not set up is not a failure.
 */
export function keepLastFigures(prev: UsageSnapshot, next: UsageSnapshot): UsageSnapshot {
  const providers = next.providers.map((p) => {
    if (p.status !== "error" || hasFigures(p)) return p;
    // Claude accounts by id; other tools have one entry, whose id may differ between a read and an error row.
    const same = (o: ProviderUsage) => o.id === p.id || (p.source !== "claude" && o.source === p.source);
    const old = prev.providers.find((o) => same(o) && o.status !== "not_set_up" && hasFigures(o));
    return old ? { ...old, status: "error" as const, note: p.note, offline: p.offline } : p;
  });
  const kept = new Set(providers.filter((p, i) => p !== next.providers[i]).map((p) => p.id));
  // A Claude account's figures also fill its hero ring, account chips and model rows.
  const claudeAccounts = next.claudeAccounts?.map((view) => {
    const old = kept.has(view.provider) && prev.claudeAccounts?.find((v) => v.provider === view.provider);
    return old ? { ...old, account: { ...old.account, planModeNote: view.account.planModeNote } } : view;
  });
  const first = next.providers.find((p) => p.source === "claude");
  if (!first || !kept.has(first.id)) return { ...next, providers, claudeAccounts };
  // The first account also fills the top-level hero (the All tab, older readers).
  return {
    ...next,
    providers,
    claudeAccounts,
    kpis: prev.kpis,
    account: { ...prev.account, planModeNote: next.account.planModeNote },
    models: [...prev.models.filter((m) => m.source === "claude"), ...next.models.filter((m) => m.source !== "claude")],
  };
}

/** A refresh that ran out of time: rows already shown stay, tools still checking are marked failed. */
export function expirePending(snapshot: UsageSnapshot, note: string): UsageSnapshot {
  const late = (snapshot.pending ?? [])
    .filter((id) => !snapshot.providers.some((p) => p.id === id))
    .map(
      (id): ProviderUsage => ({
        id,
        name: sourceOfId(id),
        symbol: "",
        plan: "",
        source: sourceOfId(id) as ProviderUsage["source"],
        limits: [],
        confidence: "unavailable",
        status: "error",
        note,
      }),
    );
  return { ...snapshot, providers: [...snapshot.providers, ...late], pending: [] };
}

/** Whether a stored value has the shape the panel reads, so a damaged copy is dropped instead of crashing the first render. */
export function isSnapshot(value: unknown): value is UsageSnapshot {
  const v = value as UsageSnapshot | null;
  const isObject = (x: unknown): x is object => typeof x === "object" && x !== null;
  // ponytail: checks what the first render reads, not every field; a newer schema bumps the storage key.
  return (
    isObject(v) &&
    isObject(v.account) &&
    Array.isArray(v.account.pockets) &&
    isObject(v.kpis) &&
    Array.isArray(v.models) &&
    Array.isArray(v.providers) &&
    v.providers.every(
      (p) =>
        isObject(p) &&
        typeof p.source === "string" &&
        Array.isArray(p.limits) &&
        (p.info == null || Array.isArray(p.info)),
    )
  );
}

/** A reset caption, or null when the provider gave no usable time. */
export function resetCaption(resetsIn: string | null | undefined): string | null {
  if (!resetsIn || resetsIn === "n/a" || resetsIn === "unknown") return null;
  if (resetsIn === "weekly") return t("reset.weekly");
  if (resetsIn === "monthly") return t("reset.monthly");
  return t("reset.in", { time: resetsIn });
}

/** Why a tool's tab has no figures yet: still checked (a pinned tab opens early), still loading, or not signed in. */
export function noFiguresNote(snapshot: UsageSnapshot, source: string, name: string, signIn: string): string {
  if (pendingFor(snapshot, source)) return t("note.checking", { tool: name });
  // Nothing collected: still loading, or the whole refresh failed.
  return snapshot.providers.length === 0 ? whyText(snapshot.account.planModeNote) : signIn;
}
