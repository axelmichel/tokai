/**
 * Where Tokai opens, and where each Analytics card sits. Both are saved on
 * this computer (localStorage) and read again at every launch.
 */
import { createSignal } from "solid-js";
import { t } from "./i18n.ts";
import type { AnalyticsSection, AnalyticsTab, SourceId } from "./types.ts";

// ---- Start view -----------------------------------------------------------

/** A view Tokai can open on: a panel tab, an Analytics view or another Analytics tab. */
export type StartView = `panel:${SourceId}` | `analytics:${AnalyticsSection}` | Exclude<AnalyticsTab, "analytics">;

export const START_VIEWS: { id: StartView; group: "panel" | "analytics" }[] = [
  { id: "panel:all", group: "panel" },
  { id: "panel:claude", group: "panel" },
  { id: "panel:codex", group: "panel" },
  { id: "panel:cursor", group: "panel" },
  { id: "panel:opencode", group: "panel" },
  { id: "panel:agy", group: "panel" },
  { id: "analytics:usage", group: "analytics" },
  { id: "analytics:live", group: "analytics" },
  { id: "analytics:models", group: "analytics" },
  { id: "analytics:limits", group: "analytics" },
  { id: "checkup", group: "analytics" },
  { id: "sources", group: "analytics" },
  { id: "settings", group: "analytics" },
];

/** The tools by the short name their panel tab has. */
export const PANEL_TOOLS: Record<Exclude<SourceId, "all">, string> = {
  claude: "Claude",
  codex: "Codex",
  cursor: "Cursor",
  opencode: "OpenCode",
  agy: "Antigravity",
};

/** A start view's name: the tool, or the view as the panel and Analytics call it. */
export function startViewName(view: StartView): string {
  const [kind, part] = view.split(":");
  if (kind === "analytics") return viewName(part as AnalyticsSection);
  if (kind !== "panel") return t(`nav.${kind as "checkup" | "sources" | "settings"}`);
  return part === "all" ? t("panel.all") : PANEL_TOOLS[part as keyof typeof PANEL_TOOLS];
}

export const DEFAULT_START_VIEW: StartView = "panel:all";
const START_VIEW_KEY = "tokai.startView";

export function isStartView(value: unknown): value is StartView {
  return START_VIEWS.some((view) => view.id === value);
}

/** What a start view opens: a panel tab, or an Analytics tab and view. */
export function resolveStartView(
  view: StartView,
): { window: "panel"; tab: SourceId } | { window: "analytics"; tab: AnalyticsTab; section: AnalyticsSection } {
  const [kind, part] = view.split(":");
  if (kind === "panel") return { window: "panel", tab: part as SourceId };
  if (kind === "analytics") return { window: "analytics", tab: "analytics", section: part as AnalyticsSection };
  return { window: "analytics", tab: kind as AnalyticsTab, section: "usage" };
}

/** The panel tab to open on: the pinned one, or All when an Analytics view is pinned. */
export function pinnedPanelTab(): SourceId {
  const pinned = resolveStartView(readStartView());
  return pinned.window === "panel" ? pinned.tab : "all";
}

let openOnce: AnalyticsSection | null = null;

/** The next time Analytics opens, show this view once (the panel's "Use … now" line opens Limits). */
export function openAnalyticsOn(section: AnalyticsSection): void {
  openOnce = section;
}

/** The Analytics tab and view to open on: the pinned ones, or Usage when a panel tab is pinned. */
export function pinnedAnalytics(): { tab: AnalyticsTab; section: AnalyticsSection } {
  if (openOnce) {
    const section = openOnce;
    openOnce = null;
    return { tab: "analytics", section };
  }
  const pinned = resolveStartView(readStartView());
  return pinned.window === "analytics" ? pinned : { tab: "analytics", section: "usage" };
}

/** A saved start view, or null when there is none or it is not one. */
function readView(key: string): StartView | null {
  try {
    const stored = localStorage.getItem(key);
    if (isStartView(stored)) return stored;
  } catch {
    // ignore quota / private mode
  }
  return null;
}

export function readStartView(): StartView {
  return readView(START_VIEW_KEY) ?? DEFAULT_START_VIEW;
}

const [storedView, setStoredView] = createSignal<StartView | null>(null);

/** The start view, reactive: the sidebar pin and Settings → Essentials (Open on) show the same one. */
export function startView(): StartView {
  return storedView() ?? readStartView();
}

/** Where Tokai opened before a sidebar pin, so unpinning goes back there. */
const BEFORE_PIN_KEY = "tokai.startView.beforePin";

function save(key: string, value: string | null): void {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // ignore quota / private mode
  }
}

function writeStartView(view: StartView, beforePin: StartView | null): void {
  setStoredView(view);
  save(START_VIEW_KEY, view);
  save(BEFORE_PIN_KEY, beforePin);
}

/** Settings → Essentials → Open on: a choice of its own, so no pin is waiting to be undone. */
export function storeStartView(view: StartView): void {
  writeStartView(view, null);
}

/**
 * What a click on a view's pin saves. Pinning remembers where Tokai opened
 * before (a second pin keeps that first place); unpinning goes back to it,
 * or to the default when nothing was remembered.
 */
export function togglePin(
  current: StartView,
  view: StartView,
  beforePin: StartView | null,
): { view: StartView; beforePin: StartView | null } {
  if (current === view) return { view: beforePin ?? DEFAULT_START_VIEW, beforePin: null };
  return { view, beforePin: beforePin ?? current };
}

/** A click on a view's pin in the Analytics sidebar. */
export function clickPin(view: StartView): void {
  const next = togglePin(readStartView(), view, readView(BEFORE_PIN_KEY));
  writeStartView(next.view, next.beforePin);
}

/** Views in sidebar order, with the pinned one first. A start view pins at most one. */
export function pinnedFirst<T extends { id: AnalyticsSection }>(views: readonly T[], pinned: StartView): T[] {
  const first = views.filter((view) => pinned === `analytics:${view.id}`);
  return [...first, ...views.filter((view) => !first.includes(view))];
}

// ---- Card layout ----------------------------------------------------------

export type CardId =
  | "stats"
  | "tokens"
  | "share"
  | "top-models"
  | "heatmap"
  | "limits-now"
  | "burn"
  | "weekly-quota"
  | "active-agents"
  | "agent-hours"
  | "agent-peaks"
  | "models"
  | "limits"
  | "reset-log";

/** Full width above the columns, the left and right columns, full width below. */
export type Lane = "top" | "left" | "right" | "bottom";

/** Each Analytics view, lane by lane, in the order its cards show. */
export type Layout = Record<AnalyticsSection, Record<Lane, CardId[]>>;

export const CARD_VIEWS: { id: AnalyticsSection }[] = [
  { id: "usage" },
  { id: "live" },
  { id: "models" },
  { id: "limits" },
];
export const viewName = (view: AnalyticsSection): string => t(`view.${view}`);

export const LANES: { id: Lane }[] = [{ id: "top" }, { id: "left" }, { id: "right" }, { id: "bottom" }];

export const laneName = (lane: Lane): string => t(`layout.lane.${lane}`);

export const cardTitle = (card: CardId): string => t(`card.${card}`);

/** Cards that follow the range picker (Today, 7D, 30D). */
export const RANGE_CARDS: ReadonlySet<CardId> = new Set([
  "stats",
  "tokens",
  "share",
  "top-models",
  "heatmap",
  "models",
]);

const empty = (): Record<Lane, CardId[]> => ({ top: [], left: [], right: [], bottom: [] });

/** The layout Tokai shipped with before cards could move. */
export function defaultLayout(): Layout {
  return {
    usage: { top: ["stats"], left: ["tokens", "share", "top-models", "heatmap"], right: ["limits-now"], bottom: [] },
    live: { top: [], left: ["weekly-quota"], right: ["burn"], bottom: ["active-agents", "agent-hours", "agent-peaks"] },
    models: { ...empty(), top: ["models"] },
    limits: { ...empty(), top: ["limits", "reset-log"] },
  };
}

const CARD_IDS = Object.values(defaultLayout()).flatMap((lanes) => Object.values(lanes).flat());
const isCardId = (value: unknown): value is CardId => CARD_IDS.includes(value as CardId);

export type Placement = { view: AnalyticsSection; lane: Lane; index: number };

export function placementOf(layout: Layout, card: CardId): Placement | null {
  for (const { id: view } of CARD_VIEWS) {
    for (const { id: lane } of LANES) {
      const index = layout[view][lane].indexOf(card);
      if (index >= 0) return { view, lane, index };
    }
  }
  return null;
}

/** The saved cards of one lane, or none when the saved shape is wrong there. */
function savedLane(raw: unknown, view: AnalyticsSection, lane: Lane): unknown[] {
  const lanes = (raw as Record<string, unknown> | null)?.[view] as Record<string, unknown> | undefined;
  const cards = typeof lanes === "object" ? lanes?.[lane] : undefined;
  return Array.isArray(cards) ? cards : [];
}

/**
 * A saved layout made safe to render: unknown views, lanes and cards go,
 * each card shows once, and a card the saved layout lacks (one a later
 * release added) goes back to its default place.
 */
export function sanitizeLayout(raw: unknown): Layout {
  const layout: Layout = { usage: empty(), live: empty(), models: empty(), limits: empty() };
  const seen = new Set<CardId>();
  for (const { id: view } of CARD_VIEWS) {
    for (const { id: lane } of LANES) {
      for (const card of savedLane(raw, view, lane)) {
        if (!isCardId(card) || seen.has(card)) continue;
        seen.add(card);
        layout[view][lane].push(card);
      }
    }
  }
  restoreMissing(layout, seen);
  return layout;
}

/** Put each card the layout lacks back in its default place. */
function restoreMissing(layout: Layout, present: Set<CardId>): void {
  const fallback = defaultLayout();
  for (const card of CARD_IDS) {
    const home = placementOf(fallback, card);
    if (home && !present.has(card)) layout[home.view][home.lane].push(card);
  }
}

/** Move a card to a view and lane, at `index` there (end of the lane when left out). */
export function moveCard(
  layout: Layout,
  card: CardId,
  to: { view: AnalyticsSection; lane: Lane; index?: number },
): Layout {
  const next = sanitizeLayout(layout);
  const from = placementOf(next, card);
  if (from) next[from.view][from.lane].splice(from.index, 1);
  const target = next[to.view][to.lane];
  const index = Math.max(0, Math.min(to.index ?? target.length, target.length));
  target.splice(index, 0, card);
  return next;
}

/** Move a card one place up (-1) or down (+1) in its lane: Settings → Layout, for the keyboard. */
export function nudgeCard(layout: Layout, card: CardId, step: -1 | 1): Layout {
  const at = placementOf(layout, card);
  if (!at) return layout;
  return moveCard(layout, card, { view: at.view, lane: at.lane, index: at.index + step });
}

/**
 * Drop a card on another card: just before it, or just after it with `after`.
 * The card leaves its old place first, so a drop inside one lane lands where it shows.
 */
export function dropCard(layout: Layout, card: CardId, over: CardId, after: boolean): Layout {
  if (card === over) return layout;
  const next = sanitizeLayout(layout);
  const from = placementOf(next, card);
  if (from) next[from.view][from.lane].splice(from.index, 1);
  const at = placementOf(next, over);
  if (!at) return layout;
  next[at.view][at.lane].splice(at.index + (after ? 1 : 0), 0, card);
  return next;
}

const LAYOUT_KEY = "tokai.layout.v1";

export function readLayout(): Layout {
  try {
    return sanitizeLayout(JSON.parse(localStorage.getItem(LAYOUT_KEY) ?? "null"));
  } catch {
    return defaultLayout();
  }
}

export function storeLayout(layout: Layout): void {
  try {
    localStorage.setItem(LAYOUT_KEY, JSON.stringify(layout));
  } catch {
    // ignore quota / private mode
  }
}
