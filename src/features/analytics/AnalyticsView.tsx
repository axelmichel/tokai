import { createMemo, createSignal, For, onCleanup, onMount, Show } from "solid-js";
import AnalyticsTitlebarButtons, { BackToPanel } from "../../components/AnalyticsTitlebarButtons";
import AppName from "../../components/AppName";
import { ChartIcon, RefreshIcon } from "../../components/icons";
import { checkupInUse, checkupPending, getCheckup, lastCheckup } from "../../lib/checkup";
import { byModel, cachedHistory, getUsageHistory, sum, weekGrid } from "../../lib/history";
import { columns } from "../../lib/historyColumns";
import type { RangeKey } from "../../lib/historyRanges";
import { t } from "../../lib/i18n";
import {
  type CardId,
  defaultLayout,
  type Layout,
  pinnedAnalytics,
  RANGE_CARDS,
  readLayout,
  storeLayout,
} from "../../lib/layout";
import "../../styles/attention.css";
import "../../styles/speed.css";
import { chartSeries, seriesShares } from "../../lib/series";
import type { Appearance } from "../../lib/theme";
import type { AnalyticsSection, AnalyticsTab, UsageHistory, UsageSnapshot } from "../../lib/types";
import { dragFromBar } from "../../lib/windowMode";
import CheckupPane from "../checkup/CheckupPane";
import SettingsPane from "../settings/SettingsPane";
import { Board, type CardData, cardFor } from "./AnalyticsCards";
import AnalyticsFooter from "./AnalyticsFooter";
import AnalyticsSidebar from "./AnalyticsSidebar";
import { createSourcePick } from "./accountPick";
import { EditLayoutButton, LayoutBar, RangePicker, SyncStatus } from "./HeaderControls";
import { createRangeData } from "./longRange";
import SourcesPane from "./SourcesPane";
import { createSidebarDrawer, SidebarMenuButton } from "./sidebarDrawer";

type AnalyticsViewProps = {
  snapshot: UsageSnapshot;
  /** The snapshot is a previous launch's, and this launch's first read is still running. */
  snapshotLoading: boolean;
  themeId: string;
  onThemeChange: (themeId: string) => void;
  appearance: Appearance;
  onAppearanceChange: (next: Appearance) => void;
  refreshing: boolean;
  refreshMs: number;
  refreshOptions: readonly { ms: number; label: string }[];
  onRefreshInterval: (ms: number) => void;
  /** Re-read limits now. */
  onRefresh: () => Promise<void>;
  onBackToPanel: () => void;
};

const HISTORY_REFRESH_MS = 5 * 60_000;

export default function AnalyticsView(props: AnalyticsViewProps) {
  const start = pinnedAnalytics();
  // Browser preview only: `?tab=sources` or `?tab=settings` opens that tab.
  const previewTab = new URLSearchParams(window.location.search).get("tab");
  const [tab, setTab] = createSignal<AnalyticsTab>(
    previewTab === "checkup" || previewTab === "sources" || previewTab === "settings" ? previewTab : start.tab,
  );
  const onAnalytics = () => tab() === "analytics";
  const { source, account, pick: pickSource, matches: ofAccount, shows } = createSourcePick();
  // Browser preview only: `?section=models` or `?section=limits` opens that view.
  const previewSection = new URLSearchParams(window.location.search).get("section");
  const [section, setSection] = createSignal<AnalyticsSection>(
    previewSection === "live" || previewSection === "models" || previewSection === "limits"
      ? previewSection
      : start.section,
  );
  // Which view and lane each card sits in. Edit mode drags them around.
  const [layout, setLayout] = createSignal<Layout>(readLayout());
  function changeLayout(next: Layout) {
    setLayout(next);
    storeLayout(next);
  }
  const [editing, setEditing] = createSignal(false);
  const drawer = createSidebarDrawer();
  const dragHost = { layout, preview: setLayout, commit: changeLayout };
  const lanes = () => layout()[section()];
  const viewCards = createMemo(() => Object.values(lanes()).flat());
  /** The view shows token history, so it says when that was read. */
  const usesHistory = () => viewCards().some((card) => card !== "limits" && card !== "reset-log");
  const showsRange = () => viewCards().some((card) => RANGE_CARDS.has(card));
  const [range, setRange] = createSignal<RangeKey>("7d");
  // Open on the last read (this session's or a saved one) while a fresh read runs.
  const [history, setHistory] = createSignal<UsageHistory | null>(cachedHistory());
  const [reading, setReading] = createSignal(false);
  /** A read has ended since Analytics opened; until then `history` is an earlier one's. */
  const [historyTried, setHistoryTried] = createSignal(false);
  const [historyError, setHistoryError] = createSignal<string | null>(null);
  const [now, setNow] = createSignal(Date.now());
  const syncing = () => reading() || props.refreshing;

  /** Re-read limits and token history now. */
  function syncNow() {
    void Promise.all([props.onRefresh(), loadHistory()]);
  }

  async function loadHistory() {
    if (reading()) return;
    setReading(true);
    try {
      setHistory(await getUsageHistory());
      setHistoryError(null);
    } catch (err) {
      setHistoryError(String(err));
    } finally {
      setReading(false);
      setHistoryTried(true);
      setNow(Date.now());
    }
  }

  onMount(() => {
    void loadHistory();
    void getCheckup().catch(() => undefined); // lights the Checkup tab's dot
    const timer = window.setInterval(() => void loadHistory(), HISTORY_REFRESH_MS);
    // Keeps "Updated 3m ago" current.
    const clock = window.setInterval(() => setNow(Date.now()), 30_000);
    // Escape closes the drawer, else leaves layout edit mode (a drag in progress takes its own Escape first).
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && !drawer.escape() && setEditing(false);
    window.addEventListener("keydown", onKey);
    onCleanup(() => {
      window.removeEventListener("keydown", onKey);
      window.clearInterval(timer);
      window.clearInterval(clock);
    });
  });

  const { slice, timed, ...long } = createRangeData(range, source, history, ofAccount);
  const totals = createMemo(() => sum(slice()));
  const cols = createMemo(() => columns(slice(), range()));
  const models = createMemo(() => byModel(slice()));
  const grid = createMemo(() => weekGrid(timed()));
  const providers = createMemo(() => props.snapshot.providers.filter(shows));
  const shownSources = createMemo(() => chartSeries(props.snapshot, slice(), source(), account()));
  const shares = createMemo(() => seriesShares(slice(), shownSources()));
  const checkup = createMemo(() => {
    const read = lastCheckup();
    return read && checkupInUse(read, props.snapshot, history(), props.snapshotLoading || !historyTried());
  });
  const toFix = () => checkupPending(checkup());
  const rangeText = () => t(`range.text.${range()}`);

  const cardData: CardData = {
    range,
    rangeText,
    long,
    slice,
    totals,
    models,
    cols,
    shownSources,
    source,
    account,
    shares,
    grid,
    providers,
    history,
    now,
  };
  const renderCard = (card: CardId) => cardFor(card, cardData);

  return (
    <div class="analytics">
      <header class="analytics__topbar" onMouseDown={dragFromBar}>
        <div class="analytics__brand analytics__lead">
          <BackToPanel onClick={props.onBackToPanel} />
          <span class="analytics__lead-sep" aria-hidden="true" />
          <span class="analytics__brand-mark">
            <ChartIcon />
          </span>
          <AppName />
        </div>

        <nav class="analytics__nav" aria-label={t("nav.label")}>
          <For each={["analytics", "checkup", "sources", "settings"] as AnalyticsTab[]}>
            {(id) => (
              <button
                class={`analytics__nav-btn${tab() === id ? " is-active" : ""}`}
                type="button"
                onClick={() => setTab(id)}
              >
                {t(`nav.${id}`)}
                <Show when={id === "checkup" && toFix() > 0}>
                  <span class="nav-dot" role="img" aria-label={t("nav.toFix", { count: toFix() })} />
                </Show>
              </button>
            )}
          </For>
        </nav>

        <AnalyticsTitlebarButtons />
      </header>

      <div class="analytics__shell">
        <AnalyticsSidebar
          source={source()}
          account={account()}
          section={section()}
          active={onAnalytics()}
          snapshot={props.snapshot}
          buckets={history()?.buckets ?? []}
          open={drawer.open()}
          onSource={pickSource}
          onSection={setSection}
          onTab={setTab}
          onPicked={drawer.close}
        />

        <main class="analytics__main" inert={drawer.open() || undefined}>
          <Show when={tab() === "analytics"}>
            <div class="analytics__header">
              <div class="analytics__heading">
                <SidebarMenuButton drawer={drawer} />
                <h1 class="analytics__title">{t("analytics.title")}</h1>
                <p class="analytics__subtitle">{t("analytics.subtitle")}</p>
              </div>
              <div class="analytics__actions">
                <Show when={usesHistory() && history()}>
                  {(shown) => <SyncStatus history={shown()} reading={reading()} error={historyError()} now={now()} />}
                </Show>
                <EditLayoutButton editing={editing()} onToggle={() => setEditing(!editing())} />
                <button
                  class={`sync-btn${syncing() ? " is-syncing" : ""}`}
                  type="button"
                  disabled={syncing()}
                  onClick={syncNow}
                  title={t("analytics.syncHint")}
                >
                  <RefreshIcon />
                  {t(syncing() ? "analytics.syncing" : "analytics.sync")}
                </button>
                <Show when={showsRange()}>
                  <RangePicker range={range()} onRange={setRange} />
                </Show>
              </div>
            </div>

            <Show when={!history() && usesHistory()}>
              <p class="analytics__status" role="status">
                <Show
                  when={historyError()}
                  fallback={
                    <>
                      <span class="analytics__spinner" aria-hidden="true" />
                      {t("analytics.loadingFirst")}
                    </>
                  }
                >
                  {t("analytics.loadFailed", { error: historyError()! })}
                </Show>
              </p>
            </Show>

            <Show when={editing()}>
              <LayoutBar onReset={() => changeLayout(defaultLayout())} onDone={() => setEditing(false)} />
            </Show>

            <div class={`analytics__content${showsRange() && (reading() || !history()) ? " is-refreshing" : ""}`}>
              <Board view={section()} lanes={lanes()} render={renderCard} edit={editing() ? dragHost : undefined} />
              <Show when={!viewCards().length && !editing()}>
                <p class="analytics__status">{t("analytics.noCards")}</p>
              </Show>
            </div>

            <AnalyticsFooter confidence={props.snapshot.confidence} />
          </Show>

          <Show when={tab() === "checkup"}>
            <CheckupPane checkup={checkup()} history={history()} />
          </Show>

          <Show when={tab() === "sources"}>
            <SourcesPane
              snapshot={props.snapshot}
              history={history()}
              onCheckAgain={() => Promise.all([props.onRefresh(), loadHistory()]).then(() => undefined)}
            />
          </Show>

          <Show when={tab() === "settings"}>
            <SettingsPane
              themeId={props.themeId}
              onThemeChange={props.onThemeChange}
              appearance={props.appearance}
              onAppearanceChange={props.onAppearanceChange}
              refreshMs={props.refreshMs}
              refreshOptions={props.refreshOptions}
              onRefreshInterval={props.onRefreshInterval}
              layout={layout()}
              onLayoutChange={changeLayout}
            />
          </Show>
        </main>
      </div>
    </div>
  );
}
