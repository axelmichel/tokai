import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { mockUsage } from "../mocks/usage";
import { t } from "./i18n";
import type { UsageSnapshot } from "./types";
import { isSnapshot } from "./usageRows";

/**
 * Longest a refresh may take before it is treated as failed. Above the slowest
 * native bound (Antigravity's 45 s run), so a slow tool still answers in time.
 */
const SNAPSHOT_TIMEOUT_MS = 60_000;

/** True when running in a plain browser (vite preview), where mock data is expected. */
export const isBrowserPreview = !isTauri();

/**
 * Live snapshot from Rust providers. Mock data is only for the browser preview:
 * inside the app a failure rejects, so fake numbers never pose as real usage.
 */
export async function getUsageSnapshot(onLate?: (snapshot: UsageSnapshot) => void): Promise<UsageSnapshot> {
  if (isBrowserPreview) {
    const { scenario } = await import("../mocks/scenarios");
    const snapshot = scenario(new URLSearchParams(window.location.search).get("mock")) ?? mockUsage;
    return previewFirstRun ? previewArrivals(snapshot) : snapshot;
  }
  let timer = 0;
  const call = invoke<UsageSnapshot>("get_usage_snapshot");
  const timeout = new Promise<never>((_, reject) => {
    timer = window.setTimeout(() => {
      // The native read keeps going: a reply after the deadline still counts.
      if (onLate) call.then(onLate, () => {});
      reject(new Error("usage refresh timed out"));
    }, SNAPSHOT_TIMEOUT_MS);
  });
  try {
    return await Promise.race([call, timeout]);
  } finally {
    window.clearTimeout(timer);
  }
}

/** A snapshot with no providers, used while loading or after a first-load failure. */
export function emptySnapshot(note: string): UsageSnapshot {
  return {
    updatedAt: "",
    account: {
      mode: "unknown",
      tier: "unknown",
      planLabel: "",
      planMode: "unknown",
      planModeNote: note,
      pockets: [],
    },
    kpis: {
      primaryLabel: "",
      primaryUsedPercent: 0,
      primaryResetsIn: "n/a",
      sessionUsedPercent: null,
      sessionResetsIn: null,
      weeklyUsedPercent: 0,
      weeklyResetsIn: "n/a",
      extraUsedPercent: null,
      extraDetail: null,
      apiUsedPercent: null,
      apiDetail: null,
      resetsIn: "n/a",
      resetDetail: "",
      burnRateLabel: "n/a",
      burnRateDetail: "",
      dailyUsedPercent: 0,
    },
    models: [],
    providers: [],
    sources: [],
    trend: [],
    heatmap: [],
    confidence: "unavailable",
    confidenceNote: note,
    trendDeltaLabel: "n/a",
  };
}

/** Every provider, in panel order: what a first launch shows as "Checking…". */
export const ALL_SOURCES = ["claude", "codex", "cursor", "opencode", "agy"] as const;

/** The first launch's starting state: every provider still being checked. */
export function checkingSnapshot(): UsageSnapshot {
  return { ...emptySnapshot(t("panel.looking")), pending: [...ALL_SOURCES] };
}

type PartialHandler = (snapshot: UsageSnapshot) => void;
const previewHandlers = new Set<PartialHandler>();

/**
 * While a refresh runs, each provider that answers arrives here as a snapshot
 * with the others still `pending`. Returns the unsubscribe.
 */
export function onUsagePartial(handler: PartialHandler): () => void {
  if (isBrowserPreview) {
    previewHandlers.add(handler);
    return () => previewHandlers.delete(handler);
  }
  const stop = listen<UsageSnapshot>("usage-partial", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** Browser preview only: `?firstRun` replays a first launch, tool by tool. */
const previewFirstRun = isBrowserPreview && new URLSearchParams(window.location.search).has("firstRun");
export const isPreviewFirstRun = previewFirstRun;

async function previewArrivals(full: UsageSnapshot): Promise<UsageSnapshot> {
  const wait = (ms: number) => new Promise((resolve) => window.setTimeout(resolve, ms));
  const arrived: string[] = [];
  for (const [source, ms] of [
    ["claude", 1100],
    ["codex", 700],
  ] as const) {
    await wait(ms);
    arrived.push(source);
    const partial: UsageSnapshot = {
      ...full,
      providers: full.providers.filter((p) => arrived.includes(p.source)),
      pending: ALL_SOURCES.filter((s) => !arrived.includes(s)),
    };
    for (const handler of previewHandlers) handler(partial);
  }
  await wait(800);
  return full;
}

const SNAPSHOT_KEY = "tokai.snapshot.v1";

export type SavedSnapshot = { savedAt: number; snapshot: UsageSnapshot };

/**
 * The last complete snapshot, kept so the panel opens on figures instead of a
 * spinner; it is replaced by every successful refresh. None means this is the
 * first launch.
 */
export function savedSnapshot(): SavedSnapshot | null {
  try {
    const saved = JSON.parse(localStorage.getItem(SNAPSHOT_KEY) ?? "null") as SavedSnapshot | null;
    if (saved && typeof saved.savedAt === "number" && isSnapshot(saved.snapshot)) {
      return { savedAt: saved.savedAt, snapshot: { ...saved.snapshot, pending: [] } };
    }
  } catch {
    // A damaged copy means the panel loads as on a first launch.
  }
  return null;
}

export function saveSnapshot(snapshot: UsageSnapshot) {
  try {
    localStorage.setItem(SNAPSHOT_KEY, JSON.stringify({ savedAt: Date.now(), snapshot }));
  } catch {
    // Storage full or blocked: the next launch loads as on a first launch.
  }
}
