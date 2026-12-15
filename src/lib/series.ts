/**
 * What a token chart splits by: one series per tool, and one per Claude
 * account when there are several (`claude`, `claude@<key>`). A second account
 * keeps Claude's color in another shade (`alt`).
 */
import { freshTokens, SOURCE_ORDER, seriesKey } from "./history";
import { presentSources } from "./presentSources";
import { TOOL_NAMES } from "./sessions";
import type { HourBucket, SourceId, UsageSnapshot } from "./types";

type ProviderSource = Exclude<SourceId, "all">;

export type Series = {
  /** `codex`, `claude`, `claude@<key>`: the key of `Column.bySource`. */
  key: string;
  source: ProviderSource;
  /** Claude account's folder key, "" for the default and other tools. */
  account: string;
  /** "Codex", "Claude Code", or "Claude Code · work" with several accounts. */
  name: string;
  /** 0 for a tool's own color; 1, 2… for a further Claude account's shade. */
  alt: number;
};

/** The Claude accounts' series, in panel order, plus any account that left tokens without an entry. */
function claudeSeries(snapshot: UsageSnapshot, buckets: HourBucket[]): Series[] {
  const views = snapshot.claudeAccounts ?? [];
  const keys = views.map((v) => v.key);
  for (const b of buckets) {
    const key = b.account ?? "";
    if (b.source === "claude" && !keys.includes(key) && freshTokens(b) > 0) keys.push(key);
  }
  if (!keys.length) keys.push("");
  const many = keys.length > 1;
  return keys.map((account, alt) => {
    const label = views.find((v) => v.key === account)?.label ?? (account || "default");
    const name = many ? `${TOOL_NAMES.claude} · ${label}` : TOOL_NAMES.claude;
    return { key: seriesKey({ source: "claude", account }), source: "claude", account, name, alt };
  });
}

/**
 * The series a chart draws and its legend names: every tool the user has, a
 * picked tool, or one picked Claude account.
 */
export function chartSeries(
  snapshot: UsageSnapshot,
  buckets: HourBucket[],
  source: SourceId,
  account: string | null,
): Series[] {
  const tools = source === "all" ? presentSources(snapshot, buckets) : [source];
  return tools.flatMap((tool): Series[] => {
    if (tool !== "claude") return [{ key: tool, source: tool, account: "", name: TOOL_NAMES[tool], alt: 0 }];
    const all = claudeSeries(snapshot, buckets);
    return account === null ? all : all.filter((s) => s.account === account);
  });
}

/** Tokens per series, in chart order, leaving out series with none. */
export function seriesShares(buckets: HourBucket[], series: Series[]): { series: Series; tokens: number }[] {
  const tokens = new Map<string, number>();
  for (const b of buckets) tokens.set(seriesKey(b), (tokens.get(seriesKey(b)) ?? 0) + freshTokens(b));
  const order = (s: Series) => SOURCE_ORDER.indexOf(s.source);
  return [...series]
    .sort((a, b) => order(a) - order(b))
    .map((s) => ({ series: s, tokens: tokens.get(s.key) ?? 0 }))
    .filter((part) => part.tokens > 0);
}

/** A series' classes: its tool's color, in a shade for a further Claude account. */
export function seriesClass(s: Pick<Series, "source" | "alt">): string {
  return s.alt ? `series-${s.source} series-alt-${Math.min(s.alt, 3)}` : `series-${s.source}`;
}
