import { createEffect, createMemo, createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { claudeEntries, claudeIdentity, claudeView } from "../lib/accounts";
import { createPanelFit } from "../lib/panelFit";
import { claudeAccountSignal, panelTabSignal } from "../lib/panelTab";
import type { SourceId, UsageLimit, UsageSnapshot } from "../lib/types";
import { API_SEPARATE, bottomRows, noFiguresNote, resetCaption, staleLabel, unavailableNote } from "../lib/usageRows";
import { usageTone } from "../lib/usageTone";
import { dragFromBar, setPanelPinned } from "../lib/windowMode";
import AppName from "./AppName";
import ClaudeAccountSwitch from "./ClaudeAccountSwitch";
import { ChartIcon, CloseIcon, ExternalIcon, ModelMark, PinIcon, RefreshIcon, ToolIcon } from "./icons";
import { MeterBar } from "./ProgressBar";
import UsageCards from "./UsageCards";

const PIN_STORAGE_KEY = "tokai.panel.pinned";

type RefreshOption = { ms: number; label: string };

type QuickPanelProps = {
  snapshot: UsageSnapshot;
  refreshing?: boolean;
  refreshMs: number;
  refreshOptions: readonly RefreshOption[];
  onRefreshInterval: (ms: number) => void;
  onRefresh: () => void;
  onOpenAnalytics: () => void;
  /** This launch is the first: All also shows the tools that were not found. */
  firstRun: boolean;
  /** Set while the figures shown are a previous launch's: when they were saved. */
  savedAt: number | null;
  /** The refresh after launch failed, so the saved figures stay. */
  refreshFailed: boolean;
  /** With a tray, the X hides Tokai there; without one it quits. */
  trayMode: boolean;
  onClose: () => void;
};

/** Rows that measure the included plan (mirrors `PLAN_LABELS` in cursor/map.rs). */
const CURSOR_PLAN_LABELS = new Set(["Cursor models", "Other models", "Included", "Requests"]);

type ProviderTab = "codex" | "cursor" | "opencode" | "agy";

const PROVIDER_COPY: Record<ProviderTab, { name: string; signIn: string; empty: string; api: string }> = {
  codex: {
    name: "Codex",
    signIn: "Codex usage is not available. Run codex login on this machine.",
    empty: "Codex is signed in, but no rate limits were reported yet.",
    api: API_SEPARATE,
  },
  cursor: {
    name: "Cursor",
    signIn: "Cursor usage is not available. Sign in to Cursor on this machine.",
    empty: "Cursor is signed in, but this billing period has no usage figures yet.",
    api: API_SEPARATE,
  },
  opencode: {
    name: "OpenCode",
    signIn: "OpenCode usage is not available. Run opencode auth login and choose OpenCode Go.",
    empty: "OpenCode Go is signed in, but no usage meters were reported yet.",
    api: API_SEPARATE,
  },
  agy: {
    name: "Antigravity",
    signIn: "Antigravity usage is not available. Run agy and sign in with Google.",
    empty: "Antigravity is signed in, but agy reported no weekly limits yet.",
    api: API_SEPARATE,
  },
};

type ProviderSource = Exclude<SourceId, "all">;

const PROVIDER_NAMES: Record<ProviderSource, string> = {
  claude: "Claude",
  codex: "Codex",
  cursor: "Cursor",
  opencode: "OpenCode",
  agy: "Antigravity",
};

function isProviderTab(id: SourceId): id is ProviderTab {
  return id === "codex" || id === "cursor" || id === "opencode" || id === "agy";
}

/** Fallback for snapshots from before Rust sent `heroLabel`. */
function cursorHeroLabel(limits: { label: string; usedPercent: number }[]): string | null {
  const pools = limits.filter((limit) => CURSOR_PLAN_LABELS.has(limit.label));
  const hero = pools.reduce<(typeof pools)[number] | null>((best, limit) => {
    if (!best || limit.usedPercent > best.usedPercent) return limit;
    return best;
  }, null);
  return hero?.label ?? limits[0]?.label ?? null;
}

/** With this many tool tabs, unselected ones show only their logo so the bar fits. */
const COMPACT_TABS_FROM = 4;

const TABS: { id: SourceId; label: string }[] = [
  { id: "all", label: "All" },
  { id: "claude", label: "Claude" },
  { id: "codex", label: "Codex" },
  { id: "cursor", label: "Cursor" },
  { id: "opencode", label: "OpenCode" },
  { id: "agy", label: "agy" },
];

export default function QuickPanel(props: QuickPanelProps) {
  const [source, setSource] = panelTabSignal();
  const [pinned, setPinned] = createSignal(
    (() => {
      try {
        return localStorage.getItem(PIN_STORAGE_KEY) === "1";
      } catch {
        return false;
      }
    })(),
  );
  let panelEl: HTMLDivElement | undefined;

  // The Claude tab shows one account at a time: its own hero, chips and models.
  const [claudeId, setClaudeId] = claudeAccountSignal();
  const claudeEntry = () => {
    const entries = claudeEntries(props.snapshot);
    return entries.find((p) => p.id === claudeId()) ?? entries[0];
  };
  const claude = createMemo(() => claudeView(props.snapshot, claudeEntry()));
  const models = createMemo(() =>
    source() === "claude" ? claude().models : props.snapshot.models.filter((m) => m.source === source()),
  );

  const limitsMissing = () => {
    const k = claude().kpis;
    return (
      k.sessionUsedPercent == null &&
      k.extraUsedPercent == null &&
      k.weeklyResetsIn === "n/a" &&
      !claude().models.length
    );
  };

  /** Enterprise is billed by what it spends, so its extra usage is the bill. */
  const spendLabel = () => (claude().account.mode === "enterprise" ? "Spend" : "Extra Credits");

  const providerFor = (id: SourceId) =>
    id === "claude" ? claudeEntry() : props.snapshot.providers.find((provider) => provider.source === id);
  const tabProvider = () => providerFor(source());

  /**
   * All, plus a tab for each tool this user has: set up, working or failing.
   * A tool that is not installed gets no tab (first launch and Analytics →
   * Sources show its setup step), so the bar fits what they use.
   */
  const visibleTabs = createMemo(() =>
    TABS.filter(
      (tab) =>
        tab.id === "all" || props.snapshot.providers.some((p) => p.source === tab.id && p.status !== "not_set_up"),
    ),
  );
  const compactTabs = () => visibleTabs().length - 1 >= COMPACT_TABS_FROM;
  /** Open a tool's tab, if it has one; `entry` picks a Claude account. */
  const openTab = (id: SourceId, entry?: string) => {
    if (entry && id === "claude") setClaudeId(entry);
    if (visibleTabs().some((tab) => tab.id === id)) setSource(id);
  };
  // A tool that goes away takes its tab along; a pinned tab waits while tools are checked.
  createEffect(() => {
    if (!props.snapshot.pending?.length && !visibleTabs().some((tab) => tab.id === source())) setSource("all");
  });

  /** Claude Monitor-shaped meter list, in Tokai row layout. */
  const meters = createMemo(() => {
    const k = claude().kpis;
    const selected = source();
    const rows: {
      id: string;
      label: string;
      usedPercent: number | null;
      detail: string | null;
      source: ProviderSource;
      /** A count or balance with no cap: shown as a value, never a bar. */
      info?: boolean;
      /** Clicking the row opens this tab. */
      tab?: SourceId;
      /** First row of the bottom section: drawn with a divider above. */
      separator?: boolean;
      /** The limit behind the row: its bar gets the even-pace mark. */
      limit?: UsageLimit;
    }[] = [];

    /** Value rows go last, below a divider, with limit resets closing the list. */
    const pushBottom = (source: ProviderSource, info: readonly { label: string; detail: string }[]) => {
      bottomRows(info).forEach((row, index) => {
        rows.push({
          id: `${source}-info-${row.label}`,
          label: row.label,
          usedPercent: null,
          detail: row.detail,
          source,
          info: true,
          separator: index === 0 && rows.length > 0,
        });
      });
    };

    if (isProviderTab(selected)) {
      const provider = tabProvider();
      const limits = provider?.limits ?? [];
      const heroLabel = provider?.heroLabel ?? cursorHeroLabel(limits);
      const heroResets = limits.find((limit) => limit.label === heroLabel)?.resetsIn;
      for (const limit of limits) {
        if (limit.label === heroLabel) continue;
        // Rows on the hero's own cycle need no caption; other windows do.
        const reset = limit.resetsIn !== heroResets ? resetCaption(limit.resetsIn) : null;
        rows.push({
          id: `${selected}-${limit.label}`,
          label: limit.label,
          usedPercent: limit.usedPercent,
          detail: limit.detail ?? reset,
          source: selected,
          limit,
        });
      }
      if (provider?.hasApi) {
        rows.push({
          id: `${selected}-api`,
          label: "API",
          usedPercent: null,
          detail: PROVIDER_COPY[selected].api,
          source: selected,
        });
      }
      pushBottom(selected, provider?.info ?? []);
      return rows;
    }

    if (selected === "claude") {
      const hero = k.primaryLabel;
      if (k.extraUsedPercent != null && hero !== "Extra Credits") {
        rows.push({
          id: "extra",
          label: spendLabel(),
          usedPercent: Math.min(100, k.extraUsedPercent),
          detail: k.extraDetail,
          source: "claude",
        });
      }
      if (k.sessionUsedPercent != null && hero !== "Current Session") {
        rows.push({
          id: "session",
          label: "Current Session",
          usedPercent: k.sessionUsedPercent,
          detail: resetCaption(k.sessionResetsIn),
          source: "claude",
        });
      }
      if (k.weeklyResetsIn !== "n/a" && !hero.startsWith("Weekly")) {
        rows.push({
          id: "weekly",
          label: "Weekly · all models",
          usedPercent: k.weeklyUsedPercent,
          detail: resetCaption(k.weeklyResetsIn),
          source: "claude",
        });
      }
    }

    for (const model of models()) {
      const isClaude = model.source === "claude";
      const label = isClaude ? `${model.name} weekly` : model.name;
      // The ring already shows this cap.
      if (label === k.primaryLabel) continue;
      rows.push({
        id: model.id,
        label,
        usedPercent: model.usedPercent,
        detail: null,
        source: model.source,
      });
    }

    if (selected === "claude" && claude().account.pockets.includes("api")) {
      rows.push({
        id: "api",
        label: "API",
        usedPercent: k.apiUsedPercent,
        detail: k.apiDetail,
        source: "claude",
      });
    }

    if (selected === "claude") {
      pushBottom("claude", providerFor("claude")?.info ?? []);
    }

    return rows;
  });

  const shown = createMemo(() => {
    const selected = source();
    if (!isProviderTab(selected)) {
      const k = claude().kpis;
      return {
        label: k.primaryLabel === "Extra Credits" ? spendLabel() : k.primaryLabel,
        used: k.primaryUsedPercent,
        resets: k.primaryResetsIn,
        detail: k.primaryLabel === "Extra Credits" ? k.extraDetail : null,
        missing: limitsMissing(),
        missingNote: (() => {
          const entry = claudeEntry();
          return entry?.status && entry.status !== "connected"
            ? unavailableNote("Claude", entry.status, entry.note)
            : claude().account.planModeNote;
        })(),
      };
    }
    const copy = PROVIDER_COPY[selected];
    const provider = tabProvider();
    const limits = provider?.limits ?? [];
    const heroLabel = provider?.heroLabel ?? cursorHeroLabel(limits);
    const hero = limits.find((limit) => limit.label === heroLabel);
    if (!hero) {
      const reason = provider?.note?.trim();
      return {
        label: copy.name,
        used: 0,
        resets: "n/a",
        detail: null as string | null,
        missing: true,
        missingNote: !provider
          ? noFiguresNote(props.snapshot, selected, copy.name, copy.signIn)
          : provider.status && provider.status !== "connected"
            ? unavailableNote(copy.name, provider.status, reason)
            : reason || copy.empty,
      };
    }
    return {
      label: hero.label,
      used: hero.usedPercent,
      resets: hero.resetsIn,
      detail: hero.detail ?? null,
      missing: false,
      missingNote: "",
    };
  });

  const heroTitle = createMemo(() => {
    const [title, qualifier] = shown().label.split(" · ");
    return { title, qualifier: qualifier ?? null };
  });

  const primary = () => shown().used;
  const primaryLeft = () => Math.max(0, 100 - Math.min(100, primary()));
  const primarySub = () => shown().detail ?? `${primaryLeft()}% remaining`;
  const radius = 29;
  const circumference = 2 * Math.PI * radius;
  const offset = () => circumference * (1 - Math.min(100, primary()) / 100);

  const identity = createMemo(() => {
    if (source() === "all") return { type: null, option: null, hasApi: false };
    if (isProviderTab(source())) {
      const provider = tabProvider();
      // A failed collection has no seat to describe.
      if (!provider?.accountType) return { type: null, option: null, hasApi: false };
      const type = provider.accountType;
      const plan = provider.plan ?? "";
      const option = plan && plan !== type ? plan : null;
      return { type, option, hasApi: Boolean(provider.hasApi) };
    }
    return claudeIdentity(claude().account);
  });

  const syncPanelHeight = createPanelFit(() => panelEl);
  onMount(() => void setPanelPinned(pinned()));

  async function togglePinned() {
    const next = !pinned();
    setPinned(next);
    try {
      localStorage.setItem(PIN_STORAGE_KEY, next ? "1" : "0");
    } catch {
      // ignore quota / private mode
    }
    await setPanelPinned(next);
  }

  createEffect(() => {
    // Re-fit when the visible meter list changes (tabs / new rows).
    const count = meters().length;
    void count;
    let cancelled = false;
    const run = () => {
      if (!cancelled) syncPanelHeight();
    };
    requestAnimationFrame(() => requestAnimationFrame(run));
    const t = window.setTimeout(run, 80);
    onCleanup(() => {
      cancelled = true;
      clearTimeout(t);
    });
  });

  return (
    <div class="panel" ref={panelEl}>
      <header class="panel__header" onMouseDown={dragFromBar}>
        <div class="panel__brand">
          <span class="panel__mark">
            <ChartIcon />
          </span>
          <AppName class="panel__brand-name" />
        </div>
        <div class="panel__actions" data-no-drag>
          <label class="panel__interval" title="How often usage refreshes">
            <span class="sr-only">Refresh every</span>
            <select
              class="panel__interval-select"
              aria-label="Refresh every"
              value={String(props.refreshMs)}
              onChange={(event) => props.onRefreshInterval(Number(event.currentTarget.value))}
            >
              <For each={props.refreshOptions}>{(option) => <option value={option.ms}>{option.label}</option>}</For>
            </select>
          </label>
          <button
            class={`panel__icon-btn panel__icon-btn--solid${props.refreshing ? " is-refreshing" : ""}`}
            type="button"
            aria-label="Refresh usage"
            title="Refresh usage now"
            disabled={props.refreshing}
            onClick={() => props.onRefresh()}
          >
            <RefreshIcon />
          </button>
          <button
            class={`panel__icon-btn panel__icon-btn--solid${pinned() ? " is-active" : ""}`}
            type="button"
            aria-label={pinned() ? "Unpin panel" : "Pin panel"}
            aria-pressed={pinned()}
            title={pinned() ? "Pinned: stays on top" : "Unpinned: hides when you leave"}
            onClick={() => void togglePinned()}
          >
            <PinIcon />
          </button>
          <button
            class="panel__icon-btn panel__icon-btn--solid"
            type="button"
            aria-label={props.trayMode ? "Hide to tray" : "Quit Tokai"}
            title={props.trayMode ? "Hide to tray (quit from the tray menu)" : "Quit Tokai"}
            onClick={props.onClose}
          >
            <CloseIcon />
          </button>
        </div>
      </header>

      <div class={`panel__tabs${compactTabs() ? " is-compact" : ""}`} role="tablist" aria-label="Sources">
        <For each={visibleTabs()}>
          {(tab) => (
            <button
              class={`panel__tab${source() === tab.id ? " is-active" : ""}`}
              title={tab.id === "all" ? undefined : PROVIDER_NAMES[tab.id as ProviderSource]}
              aria-label={tab.id === "all" ? undefined : PROVIDER_NAMES[tab.id as ProviderSource]}
              type="button"
              role="tab"
              aria-selected={source() === tab.id}
              onClick={() => setSource(tab.id)}
            >
              <Show when={tab.id !== "all"}>
                <span class={`panel__tab-icon ${tab.id}`}>
                  <ToolIcon source={tab.id} />
                </span>
              </Show>
              <span class="panel__tab-label">{tab.label}</span>
            </button>
          )}
        </For>
      </div>

      <Show
        when={source() !== "all"}
        fallback={
          <UsageCards
            snapshot={props.snapshot}
            firstRun={props.firstRun}
            savedAt={props.savedAt}
            refreshFailed={props.refreshFailed}
            onOpen={openTab}
            onOpenAnalytics={props.onOpenAnalytics}
          />
        }
      >
        <section class="panel__hero">
          <div class="panel__account">
            <div class="panel__account-row">
              <div class="panel__identity">
                <Show when={identity().type && identity().option}>
                  <span class="panel__identity-type">{identity().type}</span>
                </Show>
                <Show when={identity().option}>
                  <span
                    class={`panel__badge ${isProviderTab(source()) ? `panel__badge--${source()}` : "panel__badge--plan"}`}
                  >
                    {identity().option}
                  </span>
                </Show>
                <Show when={identity().type && !identity().option}>
                  <span
                    class={`panel__badge ${identity().type === "API" ? "panel__badge--api" : "panel__badge--type"}`}
                  >
                    {identity().type}
                  </span>
                </Show>
                <Show when={identity().hasApi}>
                  <span class="panel__badge panel__badge--api">API</span>
                </Show>
              </div>
              <Show when={source() === "claude"}>
                <ClaudeAccountSwitch
                  entries={claudeEntries(props.snapshot)}
                  selected={claudeEntry()?.id}
                  onSelect={setClaudeId}
                />
              </Show>
              <Show when={staleLabel(tabProvider()?.fetchedAt, Date.now(), tabProvider()?.status === "error")}>
                {(label) => (
                  <span class="usage-stale" title="Live data could not be read; these are the last figures">
                    {label()}
                  </span>
                )}
              </Show>
            </div>
          </div>

          <Show when={!shown().missing} fallback={<p class="panel__empty">{shown().missingNote}</p>}>
            <div class="panel__hero-top">
              <div class="ring-mini" aria-hidden="true">
                <svg class="ring-mini__svg" viewBox="0 0 74 74">
                  <circle class="ring-mini__track" cx="37" cy="37" r={radius} />
                  <circle
                    class="ring-mini__value"
                    cx="37"
                    cy="37"
                    r={radius}
                    stroke={usageTone(primary())}
                    stroke-dasharray={`${circumference}`}
                    stroke-dashoffset={`${offset()}`}
                  />
                </svg>
                <div class="ring-mini__center" style={{ color: usageTone(primary()) }}>
                  {primary()}%
                </div>
              </div>
              <div class="panel__hero-copy">
                <div class="panel__hero-title">{heroTitle().title}</div>
                <Show when={heroTitle().qualifier}>
                  <div class="panel__hero-qualifier">{heroTitle().qualifier}</div>
                </Show>
                <div class="panel__hero-sub">{primarySub()}</div>
              </div>
              <Show when={shown().resets !== "n/a" && shown().resets !== "unknown"}>
                <div class="panel__hero-reset">Reset in {shown().resets}</div>
              </Show>
            </div>
          </Show>
        </section>

        <div class="panel__models" data-no-drag>
          <For each={meters()}>
            {(meter) => (
              <Show
                when={!meter.info}
                fallback={
                  <div
                    class={`model-row model-row--meter model-row--info${meter.tab ? " model-row--link" : ""}${meter.separator ? " model-row--separated" : ""}`}
                    role={meter.tab ? "button" : undefined}
                    tabIndex={meter.tab ? 0 : undefined}
                    onClick={() => meter.tab && openTab(meter.tab)}
                    onKeyDown={(e) => meter.tab && (e.key === "Enter" || e.key === " ") && openTab(meter.tab)}
                  >
                    <ModelMark source={meter.source} />
                    <span class="model-row__name">{meter.label}</span>
                    <span class="model-row__value">{meter.detail}</span>
                  </div>
                }
              >
                <div
                  class={`model-row model-row--meter${meter.tab ? " model-row--link" : ""}${meter.separator ? " model-row--separated" : ""}`}
                  role={meter.tab ? "button" : undefined}
                  tabIndex={meter.tab ? 0 : undefined}
                  title={meter.tab ? `Open the ${PROVIDER_NAMES[meter.source]} tab` : undefined}
                  onClick={() => meter.tab && openTab(meter.tab)}
                  onKeyDown={(e) => meter.tab && (e.key === "Enter" || e.key === " ") && openTab(meter.tab)}
                >
                  <ModelMark source={meter.source} />
                  <div class="model-row__copy">
                    <span class="model-row__name">{meter.label}</span>
                    <Show when={meter.detail}>
                      <span class="model-row__detail">{meter.detail}</span>
                    </Show>
                  </div>
                  <MeterBar usedPercent={meter.usedPercent} limit={meter.limit} />
                  <span class="model-row__pct">{meter.usedPercent == null ? "–" : `${meter.usedPercent}%`}</span>
                </div>
              </Show>
            )}
          </For>
        </div>
      </Show>

      <footer class="panel__footer">
        <button class="panel__analytics" type="button" onClick={props.onOpenAnalytics}>
          <span>Open Analytics...</span>
          <ExternalIcon />
        </button>
      </footer>
    </div>
  );
}
