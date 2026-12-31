import { listen } from "@tauri-apps/api/event";
import { createSignal, onCleanup, onMount, Show } from "solid-js";
import HoverTip from "./components/HoverTip";
import QuickPanel from "./components/QuickPanel";
import AnalyticsView from "./features/analytics/AnalyticsView";
import { PanelOrTakeover, TakeoverDialog } from "./features/updates/Takeover";
import { createReadableFloor } from "./lib/backdrop";
import { t } from "./lib/i18n";
import { readStartView, resolveStartView } from "./lib/layout";
import { createOmarchyFollow } from "./lib/omarchyTheme";
import { createLiveSnapshot, createRefreshSchedule } from "./lib/resetTimers";
import { openWhatsNewAtLaunch, startUpdates } from "./lib/takeover";
import {
  type Appearance,
  applyTheme,
  DEFAULT_THEME_ID,
  FIRST_THEME_LAUNCH,
  getStoredAppearance,
  getStoredThemeId,
  getThemeById,
  storeAppearance,
} from "./lib/theme";
import { createTraySync } from "./lib/traySync";
import type { AppView, UsageSnapshot } from "./lib/types";
import {
  checkingSnapshot,
  emptySnapshot,
  getUsageSnapshot,
  isBrowserPreview,
  isPreviewFirstRun,
  onUsagePartial,
  savedSnapshot,
  saveSnapshot,
} from "./lib/usage";
import { expirePending, keepLastFigures } from "./lib/usageRows";
import { closePanel, enterAnalyticsMode, enterPanelMode, getTrayMode, whenShown } from "./lib/windowMode";
import "./styles/tokens.css";
import "./styles/panel.css";
import "./styles/analytics.css";
import "./styles/analytics-sidebar.css";
import "./styles/analytics-window.css";
import "./styles/use-first.css";
import "./styles/accounts.css";

const REFRESH_INTERVAL_KEY = "tokai.refresh.ms";
const REFRESH_OPTIONS = [
  { ms: 60_000, label: "1m" },
  { ms: 120_000, label: "2m" },
  { ms: 300_000, label: "5m" },
  { ms: 600_000, label: "10m" },
  { ms: 1_800_000, label: "30m" },
] as const;
const DEFAULT_REFRESH_MS = 300_000;

function readRefreshInterval(): number {
  try {
    const stored = Number(localStorage.getItem(REFRESH_INTERVAL_KEY));
    if (REFRESH_OPTIONS.some((option) => option.ms === stored)) return stored;
  } catch {
    // ignore quota / private mode
  }
  return DEFAULT_REFRESH_MS;
}

function storeRefreshInterval(ms: number): void {
  try {
    localStorage.setItem(REFRESH_INTERVAL_KEY, String(ms));
  } catch {
    // ignore quota / private mode
  }
}

// A pinned Analytics view opens Analytics at launch, so the panel never
// mounts (its late height fits would shrink the Analytics window).
// Browser preview only: `?view=analytics` opens Analytics directly.
const startsInAnalytics =
  resolveStartView(readStartView()).window === "analytics" ||
  (isBrowserPreview && new URLSearchParams(window.location.search).get("view") === "analytics");

// The first launch after an update opens on What's new (before the panel ever shows).
openWhatsNewAtLaunch(savedSnapshot() !== null);

export default function App() {
  const [themeId, setThemeId] = createSignal(getStoredThemeId());
  const [appearance, setAppearance] = createSignal<Appearance>(getStoredAppearance());
  const [view, setView] = createSignal<AppView>(startsInAnalytics ? "analytics" : "panel");
  // A first launch has no saved snapshot: it shows every tool being checked and
  // fills in each as it answers. Later launches open on the saved figures.
  const saved = isPreviewFirstRun ? null : savedSnapshot();
  const firstRun = !saved;
  const [snapshot, setSnapshot] = createSignal<UsageSnapshot>(saved ? saved.snapshot : checkingSnapshot());
  /** When the shown figures were saved, while they are a previous launch's. */
  const [savedAt, setSavedAt] = createSignal<number | null>(saved?.savedAt ?? null);
  const [refreshFailed, setRefreshFailed] = createSignal(false);
  let haveLiveSnapshot = false;
  const [refreshing, setRefreshing] = createSignal(false);
  const [refreshMs, setRefreshMs] = createSignal(readRefreshInterval());
  let refreshInFlight = false;
  let refreshCancelled = false;
  /** Counts refreshes, so a late reply never overwrites a newer one. */
  let generation = 0;

  function commit(next: UsageSnapshot) {
    // A provider whose read failed keeps its last figures, marked as failed.
    const merged = keepLastFigures(snapshot(), next);
    setSnapshot(merged);
    haveLiveSnapshot = true;
    setSavedAt(null);
    setRefreshFailed(false);
    saveSnapshot(merged);
  }

  async function refreshSnapshot() {
    if (refreshInFlight) return;
    refreshInFlight = true;
    const gen = ++generation;
    setRefreshing(true);
    try {
      const next = await getUsageSnapshot((late) => {
        if (gen === generation && !refreshInFlight && !refreshCancelled) commit(late);
      });
      if (!refreshCancelled) commit(next);
    } catch (err) {
      console.error("[tokai] usage refresh failed", err);
      // Keep the last real snapshot (this launch's or a saved one); only
      // replace the loading state. Tools that already answered stay.
      if (!refreshCancelled && !haveLiveSnapshot) {
        if (savedAt() !== null) setRefreshFailed(true);
        else if (snapshot().providers.length)
          setSnapshot(expirePending(snapshot(), t("panel.noAnswer", { error: String(err) })));
        else setSnapshot(emptySnapshot(t("panel.loadFailed", { error: String(err) })));
      }
    } finally {
      refreshInFlight = false;
      if (!refreshCancelled) setRefreshing(false);
    }
  }

  const floor = createReadableFloor(themeId, appearance); // applies the theme; lowest readable opacity
  onMount(() => {
    // Rust shows the panel at startup, or keeps it in the tray on a login start;
    // QuickPanel's fitPanelHeight parks it bottom-right once it has a size.

    refreshCancelled = false;
    // Tool by tool, only while a first launch is still filling in.
    const stopPartials = onUsagePartial((partial) => {
      // Only while a refresh waits: a partial after the deadline would bring back "Checking…".
      if (firstRun && !haveLiveSnapshot && refreshInFlight && !refreshCancelled) setSnapshot(partial);
    });
    void refreshSnapshot();
    onCleanup(startUpdates());
    // Rust shows the panel's window at launch: give it Analytics' size.
    if (startsInAnalytics && !isBrowserPreview) whenShown(() => view() === "analytics" && enterAnalyticsMode());
    onCleanup(() => {
      refreshCancelled = true;
      stopPartials();
    });
  });

  // Tray mode: the X hides to the tray instead of quitting. Re-checked on focus (a tray
  // extension can come and go) and when Settings turns the icon on or off.
  const [trayMode, setTrayMode] = createSignal(false);
  onMount(() => {
    const check = () => void getTrayMode().then(setTrayMode);
    check();
    window.addEventListener("focus", check);
    onCleanup(() => window.removeEventListener("focus", check));
    if (isBrowserPreview) return;
    const stops = [
      listen("tray-refresh", () => void refreshSnapshot()),
      listen("tray-open-analytics", () => void openAnalytics()),
      listen("tray-mode-changed", check),
    ];
    onCleanup(() => stops.forEach((stop) => void stop.then((unlisten) => unlisten())));
  });

  // The panel and Analytics count down between reads (#79); the tray follows each read, so its menus aren't rebuilt every minute.
  const shown = createLiveSnapshot(snapshot);

  createTraySync(snapshot, themeId);

  createRefreshSchedule(refreshMs, snapshot, () => void refreshSnapshot());

  function handleRefreshInterval(ms: number) {
    setRefreshMs(ms);
    storeRefreshInterval(ms);
  }

  function handleThemeChange(nextId: string) {
    setThemeId(nextId);
    applyTheme(getThemeById(nextId), appearance(), floor());
  }
  createOmarchyFollow(themeId, handleThemeChange, { firstLaunch: FIRST_THEME_LAUNCH, fallback: DEFAULT_THEME_ID });

  function handleAppearanceChange(next: Appearance) {
    setAppearance(next);
    storeAppearance(next);
    applyTheme(getThemeById(themeId()), next, floor());
  }

  async function openAnalytics() {
    setView("analytics");
    await enterAnalyticsMode();
  }

  async function backToPanel() {
    setView("panel");
    await enterPanelMode();
  }

  return (
    <>
      <Show
        when={view() === "analytics"}
        fallback={
          <PanelOrTakeover>
            <QuickPanel
              snapshot={shown()}
              firstRun={firstRun}
              savedAt={savedAt()}
              refreshFailed={refreshFailed()}
              refreshing={refreshing()}
              refreshMs={refreshMs()}
              refreshOptions={REFRESH_OPTIONS}
              onRefreshInterval={handleRefreshInterval}
              onRefresh={() => void refreshSnapshot()}
              onOpenAnalytics={() => void openAnalytics()}
              trayMode={trayMode()}
              onClose={() => void closePanel()}
            />
          </PanelOrTakeover>
        }
      >
        <AnalyticsView
          snapshot={shown()}
          snapshotLoading={savedAt() !== null && !refreshFailed()}
          themeId={themeId()}
          onThemeChange={handleThemeChange}
          appearance={appearance()}
          onAppearanceChange={handleAppearanceChange}
          refreshing={refreshing()}
          refreshMs={refreshMs()}
          refreshOptions={REFRESH_OPTIONS}
          onRefreshInterval={handleRefreshInterval}
          onRefresh={() => refreshSnapshot()}
          onBackToPanel={() => void backToPanel()}
        />
        <TakeoverDialog />
      </Show>
      <HoverTip />
    </>
  );
}
