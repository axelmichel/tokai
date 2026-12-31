import { invoke, isTauri } from "@tauri-apps/api/core";
import { type RangeKey, rangeStart } from "./historyRanges.ts";
import { readText, t } from "./i18n.ts";
import { dateLocale, decimal } from "./language.ts";
import type { DayTotals, HistorySource, HourBucket, ResetWindow, SourceId, UsageHistory } from "./types";
import { ageText as wholeUnit } from "./usageRows.ts";

type ProviderSource = Exclude<SourceId, "all">;

/** The widest range read in 15-minute slots; longer ones use daily totals (`dailyTotals.ts`). */
export const HISTORY_DAYS = 30;

/**
 * Measured token history from the tools' own records. The first read scans
 * the local logs once (it can take a while); later reads only add new lines.
 * Each result is kept (see `cachedHistory`) so Analytics opens on it.
 */
export async function getUsageHistory(days = HISTORY_DAYS): Promise<UsageHistory> {
  if (!isTauri()) {
    const { sampleHistory } = await import("../mocks/history");
    return sampleHistory();
  }
  // One native read at a time, shared by every caller (Analytics reopened,
  // Sync, the 5-minute timer). A read that outlasts the timeout keeps
  // running and is joined, never started again beside it.
  reading ??= invoke<UsageHistory>("get_usage_history", { days })
    .then((read) => {
      const history = mergeHistory(cachedHistory(), read);
      rememberHistory(history);
      return history;
    })
    .finally(() => {
      reading = null;
    });
  let timer = 0;
  const timeout = new Promise<never>((_, reject) => {
    timer = window.setTimeout(() => reject(new Error(t("analytics.readSlow"))), TIMEOUT_MS);
  });
  try {
    return await Promise.race([reading, timeout]);
  } finally {
    window.clearTimeout(timer);
  }
}

/** Tokai's daily totals as kept now: finished days only, up to 24 months (issue 154). */
export async function readDailyTotals(): Promise<DayTotals[]> {
  if (isTauri()) return invoke<DayTotals[]>("get_daily_totals");
  return (await import("../mocks/history")).sampleDays();
}

/** What each limit had left at its past resets, oldest first (issue 168). */
export async function readResetLog(): Promise<ResetWindow[]> {
  if (isTauri()) return invoke<ResetWindow[]>("get_reset_log");
  return (await import("../mocks/resetLog")).sampleResetLog();
}

/** Reads each tool's older records into the daily totals, once; returns the tools that failed. */
export async function fillDailyTotals(): Promise<HistorySource[]> {
  return isTauri() ? invoke<HistorySource[]>("fill_daily_totals") : [];
}

/** The native read in progress, if any. */
let reading: Promise<UsageHistory> | null = null;
/** Longest Analytics waits before showing an error; the read itself goes on. */
const TIMEOUT_MS = 120_000;

const CACHE_KEY = "tokai.history.v1";
let lastHistory: UsageHistory | null = null;

/**
 * The last history read, from this session or a previous one: Analytics shows
 * it while a fresh read runs. It is Tokai's copy of the last answer, not a
 * record of its own; the tools' logs stay the source.
 */
export function cachedHistory(): UsageHistory | null {
  if (lastHistory) return lastHistory;
  try {
    const parsed = JSON.parse(localStorage.getItem(CACHE_KEY) ?? "null") as UsageHistory | null;
    if (parsed && Array.isArray(parsed.buckets) && typeof parsed.readAt === "number") {
      lastHistory = { ...parsed, sources: Array.isArray(parsed.sources) ? parsed.sources : [] };
    }
  } catch {
    // A damaged or missing copy only means Analytics waits for the read.
  }
  return lastHistory;
}

/**
 * A source that failed this read keeps its last good buckets, marked with the
 * time they were read, so a partial failure never passes as a fresh total.
 */
export function mergeHistory(prev: UsageHistory | null, next: UsageHistory): UsageHistory {
  if (!prev) return next;
  const sources = next.sources.map((s) => {
    if (s.status !== "error") return s;
    const old = prev.sources.find((o) => o.source === s.source);
    const kept = prev.buckets.some((b) => b.source === s.source);
    return old && old.status !== "not_set_up" && kept ? { ...s, readAt: old.readAt ?? prev.readAt } : s;
  });
  const carried = new Set(sources.filter((s) => s.readAt).map((s) => s.source));
  return {
    ...next,
    sources,
    buckets: [
      ...next.buckets.filter((b) => !carried.has(b.source)),
      ...prev.buckets.filter((b) => carried.has(b.source)),
    ],
    work: [
      ...(next.work ?? []).filter((w) => !carried.has(w.source)),
      ...(prev.work ?? []).filter((w) => carried.has(w.source)),
    ],
  };
}

function rememberHistory(history: UsageHistory) {
  lastHistory = history;
  try {
    localStorage.setItem(CACHE_KEY, JSON.stringify(history));
  } catch {
    // Storage full or blocked: the in-memory copy still covers this session.
  }
}

/** What the Analytics status line adds per source: failed reads and cut-short ones. */
export function sourceNotes(
  sources: UsageHistory["sources"],
  names: Record<string, string>,
  nowMs = Date.now(),
): string {
  return sources
    .map((s) => {
      const tool = names[s.source];
      if (s.readAt) return t("analytics.sourceOld", { tool, age: ageText(s.readAt, nowMs) });
      if (s.status === "partial") return t("analytics.sourceShort", { tool, note: readText(s.note) });
      if (s.status === "error") return t("analytics.sourceFailed", { tool, note: readText(s.note) });
      return "";
    })
    .filter(Boolean)
    .map((note) => `. ${note}`)
    .join("");
}

/** How old a read is: "just now", "12m ago", "3h ago", "2d ago". */
export function ageText(readAt: number, nowMs = Date.now()): string {
  const age = Math.max(0, Math.floor(nowMs / 1000) - readAt);
  return age < 60 ? t("ago.justNow") : t("ago.time", { time: wholeUnit(age) });
}

/** Tokens the model actually processed fresh: input, output and cache writes. Cache reads are separate. */
export function freshTokens(b: Pick<HourBucket, "input" | "output" | "cacheWrite">): number {
  return b.input + b.output + b.cacheWrite;
}

/**
 * Buckets are 15-minute slots, so every local midnight and hour (Kolkata +5:30,
 * Kathmandu +5:45) is a slot edge; a slot's middle decides its day and hour.
 */
export const SLOT = 900;
export const middle = (b: HourBucket) => b.hour + SLOT / 2;

export function inRange(buckets: HourBucket[], range: RangeKey, source: SourceId, now = new Date()): HourBucket[] {
  const since = rangeStart(range, now);
  return buckets.filter((b) => middle(b) >= since && (source === "all" || b.source === source));
}

export type Totals = {
  tokens: number;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  requests: number;
  cents: number;
};

export function sum(buckets: HourBucket[]): Totals {
  const t: Totals = { tokens: 0, input: 0, output: 0, cacheRead: 0, cacheWrite: 0, requests: 0, cents: 0 };
  for (const b of buckets) {
    t.tokens += freshTokens(b);
    t.input += b.input;
    t.output += b.output;
    t.cacheRead += b.cacheRead;
    t.cacheWrite += b.cacheWrite;
    t.requests += b.requests;
    t.cents += b.cents;
  }
  return t;
}

export const SOURCE_ORDER: ProviderSource[] = ["claude", "codex", "cursor", "opencode", "agy"];

/** `codex`, `claude`, or `claude@<key>` for a Claude account other than the default. */
export function seriesKey(row: { source: string; account?: string }): string {
  return row.account ? `${row.source}@${row.account}` : row.source;
}

/** A model's totals, plus its timed output and time (`tokenSpeed.ts`); with several Claude accounts, one row per account (`account`). */
export type ModelRow = Totals & {
  source: ProviderSource;
  account?: string;
  model: string;
  timedOutput: number;
  timedMs: number;
};

export function byModel(buckets: HourBucket[]): ModelRow[] {
  const rows = new Map<string, ModelRow>();
  for (const b of buckets) {
    const key = `${seriesKey(b)}\u0000${b.model}`;
    let row = rows.get(key);
    if (!row) {
      row = { source: b.source, account: b.account, model: b.model, ...sum([]), timedOutput: 0, timedMs: 0 };
      rows.set(key, row);
    }
    const t = sum([b]);
    row.tokens += t.tokens;
    row.input += t.input;
    row.output += t.output;
    row.cacheRead += t.cacheRead;
    row.cacheWrite += t.cacheWrite;
    row.requests += t.requests;
    row.cents += t.cents;
    row.timedOutput += b.timedOutput ?? 0;
    row.timedMs += b.timedMs ?? 0;
  }
  return [...rows.values()].sort((a, b) => b.tokens - a.tokens || b.requests - a.requests);
}

/** Fresh tokens by local weekday (0 = Monday) and hour. */
export function weekGrid(buckets: HourBucket[]): number[][] {
  const grid = Array.from({ length: 7 }, () => Array<number>(24).fill(0));
  for (const b of buckets) {
    const d = new Date(middle(b) * 1000);
    const weekday = (d.getDay() + 6) % 7;
    grid[weekday][d.getHours()] += freshTokens(b);
  }
  return grid;
}

/** "claude-opus-5-5" -> "Opus 5.5", "gpt-6.1-terra" -> "GPT-6.1 Terra", Cursor "default" -> "Auto", "opencode-go/deepseek-v4.1-flash" -> "Deepseek V4.1 Flash (opencode-go)". */
export function modelName(raw: string): string {
  if (raw === "default") return "Auto";
  if (raw === "unknown") return t("models.unknown");
  // OpenCode ids are "provider/model": name the model, keep the provider beside it.
  const slash = raw.indexOf("/");
  if (slash > 0) return `${modelName(raw.slice(slash + 1))} (${raw.slice(0, slash)})`;
  const name = raw.replace(/^claude-/, "");
  // Claude ids: family-major-minor[-variant]
  const claude = /^(opus|sonnet|haiku|fable)-(\d+)-(\d+)(?:-(.+))?$/.exec(name);
  if (claude) {
    const [, family, major, minor, rest] = claude;
    const base = `${family[0].toUpperCase()}${family.slice(1)} ${major}.${minor}`;
    return rest ? `${base} ${rest.replace(/-/g, " ")}` : base;
  }
  const cap = (word: string) => (word ? word[0].toUpperCase() + word.slice(1) : word);
  if (/^gpt-/i.test(name)) {
    const [, version, ...rest] = name.split("-");
    return [`GPT-${version}`, ...rest.map(cap)].join(" ");
  }
  return name.split("-").map(cap).join(" ");
}

/** 1284 -> "1,284", 12_900 -> "12.9K", 4_200_000 -> "4.2M", 1.2e9 -> "1.2B". */
export function compact(n: number): string {
  if (n < 10_000) return Math.round(n).toLocaleString(dateLocale());
  const units = [
    [1e9, "number.billion"],
    [1e6, "number.million"],
    [1e3, "number.thousand"],
  ] as const;
  const [size, unit] = units.find(([from]) => n >= from) ?? units[2];
  const v = n / size;
  return t(unit, { n: decimal(v, v >= 100 || v.toFixed(1).endsWith(".0") ? 0 : 1) });
}
