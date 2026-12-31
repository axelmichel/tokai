import { createMemo, createSignal, For, onCleanup, Show } from "solid-js";
import { claudeIdentity, claudeView, pendingFor, withAccount } from "../lib/accounts";
import { detailText, labelText, t, whyText } from "../lib/i18n";
import { resetTitle } from "../lib/resetClock";
import type { ProviderUsage, SourceId, UsageLimit, UsageSnapshot } from "../lib/types";
import { ageText, apiSeparate, staleLabel, unavailableNote, valueRows } from "../lib/usageRows";
import { usageTone } from "../lib/usageTone";
import CardHead from "./CardHead";
import { ModelMark } from "./icons";
import ProgressBar, { LimitBar } from "./ProgressBar";
import ReportLink from "./ReportLink";
import UseFirstHint, { createUseFirst } from "./UseFirstHint";

type ProviderSource = Exclude<SourceId, "all">;

export type CardIdentity = { type: string | null; option: string | null };

type Card = {
  /** The provider id (one card per Claude account), or the source for a tool not collected. */
  key: string;
  source: ProviderSource;
  provider: ProviderUsage | undefined;
  name: string;
  identity: CardIdentity;
  limits: UsageLimit[];
  /** API spend sits beside the plan: a bar that fills once spend can be read. */
  api: { used: number | null; detail: string } | null;
  info: { label: string; detail: string; title?: string }[];
  /** Why the card has no rows. */
  note: string | null;
  /** "as of 12h ago" when the figures are old. */
  stale: string | null;
  status: "connected" | "not_set_up" | "error";
  /** The failed read found no connection: no problem to report (issue 145). */
  offline: boolean;
  /** Setup step or failure reason straight from the provider. */
  reason: string;
  /** Still being collected: the card shows "Checking…". */
  checking: boolean;
};

const ORDER: { source: ProviderSource; name: string }[] = [
  { source: "claude", name: "Claude" },
  { source: "codex", name: "Codex" },
  { source: "cursor", name: "Cursor" },
  { source: "opencode", name: "OpenCode" },
  { source: "agy", name: "Antigravity" },
];

/** "$312.06 / $400.00" -> "$312 / $400": the trailing column is narrow. */
function compactDetail(detail: string): string {
  return detail.replace(/(\$\d[\d,]*)\.\d{2}/g, "$1");
}

/** Reset time, or the row's own caption when it has one (money, counts). */
function trailing(limit: UsageLimit): string {
  if (limit.detail) return compactDetail(detailText(limit.detail));
  if (!limit.resetsIn || limit.resetsIn === "n/a" || limit.resetsIn === "unknown") return "";
  return limit.resetsIn;
}

/** On hover: the row's own caption in full, then when the limit resets. */
function rowTitle(limit: UsageLimit): string | undefined {
  return [limit.detail && detailText(limit.detail), resetTitle(limit)].filter(Boolean).join("\n") || undefined;
}

/** "$200 included this month" -> "$200 incl.": the trailing column is narrow. */
function shortApiDetail(detail: string): string {
  if (detail === apiSeparate()) return t("api.separateShort");
  const amount = /^(.+) included this month$/.exec(detail)?.[1];
  return amount ? t("api.includedShort", { amount }) : detailText(detail);
}

/** Percent text stays quiet until a limit is half used. */
function percentColor(used: number): string | undefined {
  return used >= 50 ? usageTone(used) : undefined;
}

function providerIdentity(provider: ProviderUsage | undefined): CardIdentity {
  if (!provider?.accountType) return { type: null, option: null };
  const plan = provider.plan ?? "";
  return {
    type: provider.accountType,
    option: plan && plan !== provider.accountType ? plan : null,
  };
}

/** One entry's card: a tool, or one Claude account. */
function cardOf(snapshot: UsageSnapshot, source: ProviderSource, tool: string, provider?: ProviderUsage): Card {
  const name = withAccount(tool, provider);
  const view = source === "claude" ? claudeView(snapshot, provider) : null;
  const limits = provider?.limits ?? [];
  const info = valueRows(provider);
  const claudeApi = view?.account.pockets.includes("api")
    ? { used: view.kpis.apiUsedPercent, detail: view.kpis.apiDetail ?? apiSeparate() }
    : null;
  const api = view ? claudeApi : provider?.hasApi ? { used: null, detail: apiSeparate() } : null;
  // A provider missing from a loaded snapshot was never collected: treat it as not set up.
  const status = provider?.status ?? (provider ? "connected" : "not_set_up");
  const reason = provider?.note?.trim() || (view?.account.planModeNote ?? "");
  // A failed read that kept the last figures still says why it failed.
  const offline = provider?.offline === true;
  const note =
    (limits.length || info.length) && status !== "error" ? null : unavailableNote(name, status, reason, offline);
  return {
    key: provider?.id ?? source,
    source,
    provider,
    name,
    identity: view ? claudeIdentity(view.account) : providerIdentity(provider),
    limits,
    api,
    info,
    note,
    stale: staleLabel(provider?.fetchedAt, Date.now(), status === "error"),
    status,
    offline,
    reason,
    checking: provider ? (snapshot.pending ?? []).includes(provider.id) : pendingFor(snapshot, source),
  };
}

/**
 * The All tab: one card per provider, every limit on one line (label, bar,
 * percent, reset). Counts and balances with no cap show as values.
 */
export default function UsageCards(props: {
  snapshot: UsageSnapshot;
  /** First launch: a welcome line while every tool is checked, then which tools were found. */
  firstRun: boolean;
  /** Set while the figures are a previous launch's: when they were saved. */
  savedAt: number | null;
  refreshFailed: boolean;
  /** `entry` is the provider id, so a Claude account's card opens that account. */
  onOpen: (source: ProviderSource, entry?: string) => void;
  onOpenAnalytics: () => void;
}) {
  const pending = () => props.snapshot.pending ?? [];
  const useFirst = createUseFirst(props);
  const loading = () => props.snapshot.providers.length === 0 && pending().length === 0;

  // One card per entry: each Claude account (config folder) has its own.
  const cards = createMemo((): Card[] =>
    ORDER.flatMap(({ source, name }) => {
      const entries = props.snapshot.providers.filter((p) => p.source === source);
      return (entries.length ? entries : [undefined]).map((provider) => cardOf(props.snapshot, source, name, provider));
    }),
  );
  const cardFor = (key: string) => cards().find((card) => card.key === key)!;

  /** Tools that are set up, working or failing. */
  const found = () => cards().filter((card) => !card.checking && card.status !== "not_set_up");
  // Only the tools the user has: connected or failing. While a first launch
  // checks, every tool shows "Checking…"; one that turns out not to be set up
  // drops out (Analytics → Sources keeps its setup step). Sources (not card
  // objects) key the list, so a card's element survives refreshes and
  // reveals itself once.
  const visible = createMemo((): string[] => {
    if (!pending().length && !found().length) return [];
    return cards()
      .filter((card) => card.checking || card.status !== "not_set_up")
      .map((card) => card.key);
  });

  // The list scrolls without a scrollbar; a fade at the bottom says there is more.
  const [moreBelow, setMoreBelow] = createSignal(false);
  const watchScroll = (el: HTMLDivElement) => {
    const update = () => setMoreBelow(el.scrollTop + el.clientHeight < el.scrollHeight - 2);
    // Re-check when the box resizes, its cards change, a reveal animation ends
    // (it overflows by a few pixels while running) or the user scrolls.
    const resized = new ResizeObserver(update);
    resized.observe(el);
    const changed = new MutationObserver(() => requestAnimationFrame(update));
    changed.observe(el, { childList: true, subtree: true });
    el.addEventListener("scroll", update, { passive: true });
    el.addEventListener("animationend", update);
    queueMicrotask(update);
    onCleanup(() => {
      resized.disconnect();
      changed.disconnect();
      el.removeEventListener("scroll", update);
      el.removeEventListener("animationend", update);
    });
  };

  const statusLine = (): string | null => {
    if (props.savedAt !== null) {
      const age = figuresAge(props.savedAt);
      return t(props.refreshFailed ? "panel.figuresFromFailed" : "panel.figuresFrom", { age });
    }
    if (!props.firstRun) return null;
    if (pending().length) return t("panel.welcome");
    const names = found().map((card) => withAccount(TOOL_NAMES[card.source], card.provider));
    const last = names[names.length - 1] ?? "";
    const tools = names.length > 1 ? t("list.and", { list: names.slice(0, -1).join(", "), last }) : last;
    return t("panel.found", { tools });
  };

  return (
    <Show when={!loading()} fallback={<p class="panel__empty">{whyText(props.snapshot.account.planModeNote)}</p>}>
      <Show when={visible().length} fallback={<Welcome cards={cards()} onOpen={props.onOpen} />}>
        <Show when={statusLine()}>
          <p class="usage-cards__status" role="status">
            {statusLine()}
          </p>
        </Show>
        <UseFirstHint hint={useFirst()} onOpenAnalytics={props.onOpenAnalytics} />
        <div class={`usage-cards${moreBelow() ? " has-more" : ""}`} data-no-drag ref={watchScroll}>
          <For each={useFirst().arrange(visible())}>
            {(key) => {
              const card = () => cardFor(key);
              return (
                <section class={`usage-card${props.savedAt !== null ? " is-saved" : ""}`}>
                  <CardHead
                    card={card()}
                    provider={card().provider}
                    first={useFirst().first?.id === key}
                    onOpen={props.onOpen}
                  />
                  <Show
                    when={!card().checking}
                    fallback={<CheckingBody name={withAccount(TOOL_NAMES[card().source], card().provider)} />}
                  >
                    <div class={`usage-card__body${props.firstRun ? " usage-card__body--reveal" : ""}`}>
                      <Show when={card().identity.type || card().identity.option || card().stale}>
                        <div class="usage-card__account">
                          <span class="usage-card__type">{labelText(card().identity.type ?? "")}</span>
                          <span class="usage-card__account-end">
                            <Show when={card().stale}>
                              <span class="usage-stale" title={t("panel.lastFigures")}>
                                {card().stale}
                              </span>
                            </Show>
                            <Show when={card().identity.option}>
                              <span class="usage-card__plan">{card().identity.option}</span>
                            </Show>
                          </span>
                        </div>
                      </Show>
                      <Show when={card().note}>
                        <p class={`usage-card__note${card().status === "error" ? " usage-card__note--error" : ""}`}>
                          {card().note}
                          <Show when={card().status === "error" && !card().offline}>
                            {" "}
                            <ReportLink snapshot={props.snapshot} tool={card()} status="Needs attention" />
                          </Show>
                        </p>
                      </Show>
                      <For each={card().limits}>
                        {(limit) => (
                          <div class="usage-line" data-tip={rowTitle(limit)}>
                            <span class="usage-line__label">{labelText(limit.label)}</span>
                            <LimitBar limit={limit} />
                            <span class="usage-line__pct" style={{ color: percentColor(limit.usedPercent) }}>
                              {limit.usedPercent}%
                            </span>
                            <span class="usage-line__trail">{trailing(limit)}</span>
                          </div>
                        )}
                      </For>
                      <Show when={card().api}>{(api) => <ApiLine api={api()} />}</Show>
                      <Show when={card().info.length && (card().limits.length || card().api)}>
                        <div class="usage-card__divider" role="separator" />
                      </Show>
                      <For each={card().info}>
                        {(row) => (
                          <div class="usage-line usage-line--value" data-tip={row.title}>
                            <span class="usage-line__label">{labelText(row.label)}</span>
                            <span class="usage-line__value">{row.detail}</span>
                          </div>
                        )}
                      </For>
                    </div>
                  </Show>
                </section>
              );
            }}
          </For>
        </div>
      </Show>
    </Show>
  );
}

const TOOL_NAMES: Record<ProviderSource, string> = {
  claude: "Claude Code",
  codex: "Codex",
  cursor: "Cursor",
  opencode: "OpenCode",
  agy: "Antigravity",
};

/** "a moment ago", "12m ago", "3h ago", "2d ago". */
function figuresAge(savedAt: number, nowMs = Date.now()): string {
  const secs = Math.max(0, Math.floor((nowMs - savedAt) / 1000));
  return secs < 60 ? t("ago.moment") : t("ago.time", { time: ageText(secs) });
}

/** A card whose tool has not answered yet. */
function CheckingBody(props: { name: string }) {
  return (
    <div class="usage-card__body usage-card__checking" aria-busy="true">
      <span class="usage-card__checking-label">{t("note.checking", { tool: props.name })}</span>
      <span class="usage-skel" aria-hidden="true">
        <i style={{ width: "70%" }} />
        <i />
        <i />
      </span>
      <span class="usage-skel" aria-hidden="true">
        <i style={{ width: "52%" }} />
        <i />
        <i />
      </span>
    </div>
  );
}

/** The API row: a bar that fills once spend can be read. */
function ApiLine(props: { api: NonNullable<Card["api"]> }) {
  return (
    <div class="usage-line" title={detailText(props.api.detail)}>
      <span class="usage-line__label">API</span>
      <ProgressBar usedPercent={props.api.used ?? 0} tone={props.api.used == null ? "muted" : "semantic"} />
      <span class="usage-line__pct">{props.api.used == null ? "–" : `${props.api.used}%`}</span>
      <span class="usage-line__trail">{shortApiDetail(props.api.detail)}</span>
    </div>
  );
}

/** First run, or nothing signed in: what Tokai reads and how to connect each. */
function Welcome(props: { cards: Card[]; onOpen: (source: ProviderSource) => void }) {
  return (
    <div class="usage-welcome" data-no-drag>
      <p class="usage-welcome__title">{t("welcome.title")}</p>
      <p class="usage-welcome__lead">{t("welcome.lead")}</p>
      <For each={props.cards}>
        {(card) => (
          <button type="button" class="usage-welcome__row" onClick={() => props.onOpen(card.source)}>
            <ModelMark source={card.source} />
            <span class="usage-welcome__copy">
              <span class="usage-welcome__name">{card.name}</span>
              <span class="usage-welcome__step">{whyText(card.reason)}</span>
            </span>
          </button>
        )}
      </For>
    </div>
  );
}
