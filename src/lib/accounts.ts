/**
 * Several Claude accounts: each Claude Code config folder is its own provider
 * entry (`claude-code`, `claude-code@<key>`), with its own account, hero and
 * models in `snapshot.claudeAccounts`. Tokens and sessions carry the account's
 * folder key. Other tools have one entry each, keyed by their source.
 */
import type { AccountInfo, ModelUsage, PanelKpis, ProviderUsage, UsageSnapshot } from "./types";

const CLAUDE_PREFIX = "claude-code";

/** Claude Code: the account's folder key; missing for the default account and other tools. */
export type AccountTag = { account?: string };

/** Claude Code with several folders: which one (its label). */
export type AccountLabel = { accountLabel?: string };

/** A Checkup row of one Claude Code folder. */
export type CheckAccount = AccountTag & AccountLabel;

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

/** The Claude account an entry shows: its folder key, "" for the default and other tools. */
export function accountOf(provider: Pick<ProviderUsage, "id">): string {
  return provider.id.startsWith(`${CLAUDE_PREFIX}@`) ? provider.id.slice(CLAUDE_PREFIX.length + 1) : "";
}

/** Whether tokens or a session (`source`, `account`) count for this entry. */
export function owns(provider: Pick<ProviderUsage, "id" | "source">, row: { source: string; account?: string }) {
  return row.source === provider.source && (row.account ?? "") === accountOf(provider);
}

/** The tool a pending provider id belongs to. */
export function sourceOfId(id: string): string {
  return id === CLAUDE_PREFIX || id.startsWith(`${CLAUDE_PREFIX}@`) ? "claude" : id;
}

/** Whether a tool still has an entry being read. */
export function pendingFor(snapshot: Pick<UsageSnapshot, "pending">, source: string): boolean {
  return (snapshot.pending ?? []).some((id) => sourceOfId(id) === source);
}

/** The account's name when a machine has several Claude accounts ("work"), else "". */
export function accountLabel(provider: Pick<ProviderUsage, "name">): string {
  const at = provider.name.indexOf(" · ");
  return at < 0 ? "" : provider.name.slice(at + 3);
}

/** "Claude", or "Claude · work" when there are several accounts. */
export function withAccount(name: string, provider: Pick<ProviderUsage, "name"> | undefined): string {
  const label = provider ? accountLabel(provider) : "";
  return label ? `${name} · ${label}` : name;
}

/** The Claude entries, in panel order. */
export function claudeEntries(snapshot: Pick<UsageSnapshot, "providers">): ProviderUsage[] {
  return snapshot.providers.filter((p) => p.source === "claude");
}

/**
 * One Claude entry's own account, hero and models; the first account's for
 * `undefined`. A snapshot an older Tokai saved has only the top-level ones.
 */
export function claudeView(snapshot: UsageSnapshot, provider?: Pick<ProviderUsage, "id">): ClaudeAccountView {
  const views = snapshot.claudeAccounts ?? [];
  const view = (provider && views.find((v) => v.provider === provider.id)) ?? views[0];
  if (view) return view;
  return {
    provider: provider?.id ?? CLAUDE_PREFIX,
    key: "",
    label: "default",
    folder: "",
    account: snapshot.account,
    kpis: snapshot.kpis,
    models: snapshot.models.filter((m) => m.source === "claude"),
  };
}

/** A Claude account's header: account type first, then the plan option, plus API. */
export function claudeIdentity(account: AccountInfo): { type: string | null; option: string | null; hasApi: boolean } {
  const label = account.planLabel;
  const kinds = account.pockets.length ? account.pockets : account.mode === "unknown" ? [] : [account.mode];
  const hasApi = kinds.includes("api");
  const primary = kinds.find((pocket) => pocket !== "api");
  const individualOptions = new Set(["Free", "Pro", "Max", "Ultra"]);
  const type =
    primary === "team"
      ? "Team"
      : primary === "enterprise"
        ? "Enterprise"
        : primary === "individual"
          ? "Individual"
          : null;
  const option =
    primary === "individual" && individualOptions.has(label)
      ? label
      : primary &&
          primary !== "individual" &&
          label &&
          label !== type &&
          label !== "API" &&
          !individualOptions.has(label)
        ? label
        : null;
  return { type, option, hasApi };
}
