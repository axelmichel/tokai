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
export type HourBucket = {
  source: Exclude<SourceId, "all">;
  /** Claude Code: the account's folder key; missing for the default account and other tools. */
  account?: string;
  model: string;
  /** Start of the 15-minute slot, unix seconds (the name predates slots). */
  hour: number;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  requests: number;
  cents: number;
};

/** A session with activity in the last half hour, read from the tail of its transcript. */
export type ActiveSession = {
  source: Exclude<SourceId, "all">;
  /** Claude Code: the account's folder key; missing for the default account and other tools. */
  account?: string;
  id: string;
  /** The session's own name or the start of its first prompt (80 characters at most). */
  title: string;
  /** Last folder of the working directory. */
  project: string;
  model: string;
  /** First and last event, unix seconds. */
  startedAt: number;
  lastAt: number;
  /** Fresh tokens (input, output, cache writes) of the last hour. */
  hourTokens: number;
  /** Input and cache tokens of the last turn: how full the context is. */
  contextTokens: number;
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

export type UsageHistory = {
  buckets: HourBucket[];
  sources: HistorySource[];
  readAt: number;
  /** The next three are missing from a history an older Tokai saved. */
  activity?: ActivitySlot[];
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

/** One Claude account (one Claude Code config folder): what its tab shows. */
export type ClaudeAccountView = {
  /** The `ProviderUsage.id` of its entry. */
  provider: string;
  /** "" for the default folder, else its key (as on history buckets and sessions). */
  key: string;
  /** The folder's name, or the user's name for it. */
  label: string;
  /** The config folder, home shown as `~`. */
  folder: string;
  account: AccountInfo;
  kpis: PanelKpis;
  models: ModelUsage[];
};

export type UsageSnapshot = {
  /** Ids of the providers still being collected (a partial snapshot during a refresh). */
  pending?: string[];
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
export type ConfigCheck = {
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
  /** Claude Code: the folder's key; missing for the default folder. */
  account?: string;
  /** Claude Code with several folders: which one. */
  accountLabel?: string;
};

/** A repair Auto Fix can apply now. */
export type ConfigRepair = {
  id: string;
  tool: "claude" | "codex";
  label: string;
  detail: string;
  /** Claude Code with several folders: which one it writes. */
  accountLabel?: string;
};

/** A Claude Code folder as Settings lists it (Rust `claude::folders::FolderRow`). */
export type ClaudeFolderRow = {
  /** Home shown as `~`: the key in the saved settings. */
  path: string;
  label: string;
  /** The user's own name for it, or "". */
  name: string;
  hidden: boolean;
  /** Added in Settings rather than found. */
  added: boolean;
  isDefault: boolean;
  /** Signed in to the same account as this folder (its label): its tokens count there. */
  sameAs: string | null;
};

/** What Settings saves for Claude Code folders (Rust `claude::folders::ClaudeFolders`). */
export type ClaudeFolderPrefs = { extra: string[]; hidden: string[]; names: Record<string, string> };

export type Checkup = {
  checks: ConfigCheck[];
  /** Repairs that would change a file now. */
  repairs: ConfigRepair[];
  /** A settings file that could not be read. */
  errors: string[];
};

/** What Auto Fix wrote. */
export type RepairResult = { backups: string[]; updated: string[] };
