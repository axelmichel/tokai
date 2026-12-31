import type { AccountLabel, AccountTag, CheckAccount, ClaudeAccountView } from "./accounts";

export type Confidence = "high" | "medium" | "low" | "unavailable";

export type SourceId = "all" | "claude" | "codex" | "cursor" | "opencode" | "agy";

/** Primary Claude shape. A machine can also list several pockets. */
export type AccountMode = "individual" | "team" | "enterprise" | "api" | "unknown";

export type AccountPocket = "individual" | "team" | "enterprise" | "api";

export type IndividualTier = "free" | "pro" | "max" | "ultra" | "unknown";

/** How the user is consuming right now. */
export type PlanMode = "on_plan" | "limit_hit" | "on_credits" | "unknown";

export type UsageLimit = {
  label: string;
  usedPercent: number;
  resetsIn: string;
  detail?: string | null;
  /** When the window resets, unix seconds. */
  resetsAt?: number | null;
  /** Window length in seconds. With resetsAt it gives the pace. */
  windowSecs?: number | null;
};

/** A one-off full limit reset the user can spend, with its expiry. */
export type ResetGrant = {
  title: string;
  grantedAt?: number | null;
  expiresAt: number;
  count: number;
};

/** Tokens one model used in one 15-minute slot (`SLOT` in history.ts), measured from the tool's own records. */
export type HourBucket = AccountTag & {
  source: Exclude<SourceId, "all">;
  model: string;
  /** Start of the 15-minute slot, unix seconds (the name predates slots). */
  hour: number;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  requests: number;
  cents: number;
  /** Output tokens of timed turns and their time in ms (Claude Code, Codex, OpenCode): their ratio is tokens per second. */
  timedOutput?: number;
  timedMs?: number;
};

/** A session with activity in the last half hour, read from the tail of its transcript. */
export type ActiveSession = AccountTag & {
  source: Exclude<SourceId, "all">;
  id: string;
  /** The session's own name or the start of its first prompt (80 characters at most). */
  title: string;
  /** Last folder of the working directory. */
  project: string;
  model: string;
  /** First and last event, unix seconds. */
  startedAt: number;
  lastAt: number;
  /** Fresh tokens (input, output, cache writes) of the last hour, a Claude session's subagents included. */
  hourTokens: number;
  /** Input and cache tokens of the last turn: how full the context is. */
  contextTokens: number;
  /** Speed of the newest timed turn (`speed.rs`): output tokens per second, end to end. Absent where no turn is timed. */
  lastTurnTokS?: number;
  lastTurnOutput?: number;
  lastTurnMs?: number;
  /** When that turn ended, unix seconds. */
  lastTurnAt?: number;
  /** All timed output over all timed time, in the part of the log read. */
  recentTokS?: number;
  /** Fresh tokens per minute over the last 5 minutes, counted as `hourTokens` is. */
  burnPerMin?: number;
  /** Leak counts over the recent part of the transcript (OpenCode and Antigravity report 0). */
  reads: number;
  wakeups: number;
  turns: number;
  prompts: number;
  /** Codex: the thread that spawned this session. */
  parentId?: string;
  /** Workers this session started, newest first (Claude: at most 12 probed). */
  subagents: Subagent[];
  /** Every worker found, including the ones not listed. */
  subagentCount: number;
};

export type Subagent = {
  id: string;
  name: string;
  /** Empty when the worker has not answered yet. */
  model: string;
  /** Last event, unix seconds. */
  lastAt: number;
};

/** Claude Code and Codex sessions active in one slot (30 minutes after each turn). */
export type ActivitySlot = { slot: number; sessions: number };

/** Start and end, unix seconds. */
export type Span = [number, number];

/** When one tool's agents were working (`work.rs`, issue 167): ascending, never overlapping. */
export type ToolWork = { source: Exclude<SourceId, "all">; spans: Span[] };

/** A past session over at least one leak threshold. */
export type LeakSession = {
  source: "claude" | "codex";
  /** The transcript file. */
  path: string;
  project: string;
  firstAt: number;
  lastAt: number;
  /** Tokens weighted by list price; its share is weight / UsageHistory.leakWeight. */
  weight: number;
  peakContext: number;
  reads: number;
  wakeups: number;
  turns: number;
  prompts: number;
  kinds: ("context" | "reads" | "wakeups" | "loop")[];
};

export type HistorySource = {
  source: Exclude<SourceId, "all">;
  /** "partial": read, but cut short (Cursor page limit); the note gives the counts. */
  status: "ok" | "partial" | "not_set_up" | "error";
  note: string;
  /** Set when this read failed and the source shows the buckets of an earlier read, from this time. */
  readAt?: number;
};

/** One finished local day of one tool and model, from Tokai's daily totals. */
export type DayTotals = Pick<
  HourBucket,
  "source" | "model" | "input" | "output" | "cacheRead" | "cacheWrite" | "requests" | "timedOutput" | "timedMs"
> & {
  /** "2026-12-19" */
  day: string;
  cents?: number;
};

/** One finished window of one limit, as last read before its reset (`reset_log.rs`, issue 168). */
export type ResetWindow = {
  source: Exclude<SourceId, "all">;
  label: string;
  resetsAt: number;
  windowSecs: number;
  usedPercent: number;
  /** When that percentage was read. */
  seenAt: number;
};

export type UsageHistory = {
  buckets: HourBucket[];
  sources: HistorySource[];
  readAt: number;
  /** The next four are missing from a history an older Tokai saved. */
  activity?: ActivitySlot[];
  work?: ToolWork[];
  /** Sessions over a leak threshold, largest weight first. */
  leaks?: LeakSession[];
  /** Weighted tokens of every session in range. */
  leakWeight?: number;
};

export type ProviderUsage = {
  id: string;
  name: string;
  symbol: string;
  plan: string;
  /** Personal, Team, Enterprise, or API. Claude leaves this empty and uses `account`. */
  accountType?: string;
  /** An API pocket beside a plan (Codex, Cursor). The percent stays off the plan ring. */
  hasApi?: boolean;
  source: Exclude<SourceId, "all">;
  limits: UsageLimit[];
  confidence: Confidence;
  /** What was collected, or why nothing was. Shown when there are no limits. */
  note?: string;
  /** Which limit the ring shows: the one closest to blocking the user. */
  heroLabel?: string | null;
  /** Counts and balances with no cap (credits, limit resets). Drawn without a bar. */
  info?: { label: string; detail: string }[];
  /** When these figures were read, unix seconds. */
  fetchedAt?: number | null;
  /** not_set_up: not installed or not signed in. error: set up, but this read failed. */
  status?: ProviderStatus;
  /** The tool's service was not reached or did not answer in time (no network yet): not a problem to report (issues 145, 156). */
  offline?: boolean;
  /** Limit resets that can be spent, each with its expiry. */
  resets?: ResetGrant[];
};

export type ProviderStatus = "connected" | "not_set_up" | "error";

export type ModelUsage = {
  id: string;
  name: string;
  source: Exclude<SourceId, "all">;
  usedPercent: number;
  tokensLabel: string;
  remainingPercent: number;
};

export type AccountInfo = {
  mode: AccountMode;
  tier: IndividualTier;
  planLabel: string;
  planMode: PlanMode;
  planModeNote: string;
  /** Individual, Team, Enterprise, and API can appear together. */
  pockets: AccountPocket[];
};

export type PanelKpis = {
  /** Hero ring: 5-hour when present, otherwise weekly. */
  primaryLabel: string;
  primaryUsedPercent: number;
  primaryResetsIn: string;
  /** null when the tier has no session window (common on Ultra). */
  sessionUsedPercent: number | null;
  sessionResetsIn: string | null;
  weeklyUsedPercent: number;
  weeklyResetsIn: string;
  extraUsedPercent: number | null;
  extraDetail: string | null;
  /** Console API spend vs the included monthly credit. Null until that spend can be read. */
  apiUsedPercent: number | null;
  apiDetail: string | null;
  resetsIn: string;
  resetDetail: string;
  burnRateLabel: string;
  burnRateDetail: string;
  /** @deprecated use primaryUsedPercent; kept for older UI paths */
  dailyUsedPercent: number;
};

export type SourceSlice = {
  id: string;
  name: string;
  percent: number;
  colorVar: string;
};

export type TrendDay = {
  label: string;
  value: number;
};

export type HeatDay = {
  label: string;
  intensity: number;
};

/** What one place a tool keeps its sign-in held at the last read. */
export type CheckState =
  | "used"
  | "ready"
  | "expired"
  | "signed_out"
  | "unreadable"
  | "skipped"
  | "present"
  | "not_found";

/** One place Tokai looked for a tool's sign-in (Analytics → Sources, problem reports). */
export type SignInCheck = { place: string; state: CheckState };

export type UsageSnapshot = {
  /** Ids of the providers still being collected (a partial snapshot during a refresh). */
  pending?: string[];
  /** Per tool, the places its sign-in was looked for at the last read. */
  checks?: Partial<Record<Exclude<SourceId, "all">, SignInCheck[]>>;
  updatedAt: string;
  /** The first Claude account's; each account's own is in `claudeAccounts`. */
  account: AccountInfo;
  kpis: PanelKpis;
  /** Every Claude account, in panel order. Missing from a snapshot an older Tokai saved. */
  claudeAccounts?: ClaudeAccountView[];
  models: ModelUsage[];
  providers: ProviderUsage[];
  sources: SourceSlice[];
  trend: TrendDay[];
  heatmap: HeatDay[];
  confidence: Confidence;
  confidenceNote: string;
  trendDeltaLabel: string;
};

export type ThemeTokens = {
  id: string;
  name: string;
  bg: string;
  surface: string;
  border: string;
  fg: string;
  muted: string;
  accent: string;
  good: string;
  warn: string;
  bad: string;
};

export type AppView = "panel" | "analytics";
export type AnalyticsTab = "analytics" | "checkup" | "sources" | "settings";
export type AnalyticsSection = "usage" | "live" | "models" | "limits";

/** One setting judged against its target (Rust `checkup::Check`). */
export type ConfigCheck = CheckAccount & {
  id: string;
  tool: "claude" | "codex";
  name: string;
  value: string;
  target: string;
  ok: boolean;
  /** What was found and where, and what to set. */
  detail: string;
  /** The Auto Fix repair that sets it, if any. */
  repair: string | null;
  /** The file it read, home shown as `~` (empty for the memory summary row). */
  file: string;
};

/** A repair Auto Fix can apply now. */
export type ConfigRepair = AccountLabel & { id: string; tool: "claude" | "codex"; label: string; detail: string };

/** A settings file that could not be read, and whose it is. */
export type CheckupError = { tool: "claude" | "codex"; text: string };

export type Checkup = {
  checks: ConfigCheck[];
  /** Repairs that would change a file now. */
  repairs: ConfigRepair[];
  errors: CheckupError[];
};

/** What Auto Fix wrote. */
export type RepairResult = { backups: string[]; updated: string[] };
