import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { roundAnalyticsCorners } from "./analyticsCorners";
import { createVisitTracker } from "./panelVisit";
import type { TrayTip } from "./trayRings";

async function call(cmd: string, args?: Record<string, unknown>): Promise<void> {
  try {
    await invoke(cmd, args);
  } catch {
    // browser / non-tauri preview
  }
}

/** Compact panel geometry only (caller may already be visible). */
export async function enterPanelMode(): Promise<void> {
  await teardownAnalyticsWindow();
  await call("enter_panel_mode");
  await call("show_panel");
}

/** Analytics window: as it was left (size, place, maximized), the first time 1120×760 and centered. */
export async function enterAnalyticsMode(): Promise<void> {
  await call("enter_analytics_mode");
}

const MAXIMIZED = "tokai-analytics-maximized";

/** Back to panel: leave full screen and maximize, and drop the Analytics zoom. */
async function teardownAnalyticsWindow(): Promise<void> {
  document.documentElement.classList.remove("tokai-analytics-mode", MAXIMIZED);
  document.documentElement.style.zoom = "";
  if (!isTauri()) return;
  await call("leave_analytics"); // keeps its size and state for next time, before they are undone
  try {
    const win = getCurrentWebviewWindow();
    if (await win.isFullscreen()) await win.setFullscreen(false);
    if (await win.isMaximized()) await win.unmaximize();
    await win.setZoom(1);
  } catch {
    // missing permission: Rust's enter_panel_mode still restores the size
  }
}

/** Maximize or restore Analytics; resolves to whether it is maximized now. */
export async function toggleAnalyticsMaximize(): Promise<boolean> {
  if (!isTauri()) return document.documentElement.classList.toggle(MAXIMIZED);
  const win = getCurrentWebviewWindow();
  await win.toggleMaximize();
  const maximized = await win.isMaximized();
  document.documentElement.classList.toggle(MAXIMIZED, maximized);
  return maximized;
}

export async function toggleAnalyticsFullscreen(): Promise<void> {
  if (!isTauri()) return;
  const win = getCurrentWebviewWindow();
  const next = !(await win.isFullscreen());
  await win.setFullscreen(next);
  document.documentElement.classList.toggle(MAXIMIZED, next || (await win.isMaximized()));
}

/** Follows maximize and full screen however they change (buttons, F11, the window manager). */
export function watchAnalyticsWindowState(onChange: (maximized: boolean) => void): () => void {
  document.documentElement.classList.add("tokai-analytics-mode");
  if (!isTauri()) return () => undefined;
  const win = getCurrentWebviewWindow();
  const sync = async () => {
    try {
      const [maximized, fullscreen] = await Promise.all([win.isMaximized(), win.isFullscreen()]);
      document.documentElement.classList.toggle(MAXIMIZED, maximized || fullscreen);
      void roundAnalyticsCorners({ filled: maximized || fullscreen });
      onChange(maximized);
    } catch {
      // ignore
    }
  };
  const stop = win.onResized(() => void sync());
  void sync();
  return () => void stop.then((off) => off());
}

/**
 * Run `action` now if the window shows, else when it first gets focus. A
 * login start waits hidden in the tray, and must not pop a window up.
 */
export function whenShown(action: () => unknown): void {
  const win = getCurrentWindow();
  void win
    .isVisible()
    .catch(() => true)
    .then(async (visible) => {
      if (visible) return void action();
      const stop = await win.onFocusChanged(({ payload: focused }) => {
        if (!focused) return;
        stop();
        action();
      });
    });
}

/** The panel's X: hides to the tray when there is one, otherwise quits. */
export async function closePanel(): Promise<void> {
  await call("close_panel");
}

/** Whether dismissing the panel hides it to a tray icon (false in the browser preview). */
export async function getTrayMode(): Promise<boolean> {
  try {
    return await invoke<boolean>("tray_mode");
  } catch {
    return false;
  }
}

/** The chosen language, for what Rust writes itself: the tray menus and the alerts. */
export async function sendLanguage(language: string): Promise<void> {
  await call("set_language", { language });
}

/** The tray tooltip, the Linux tray menu's status line, and the warning dot. */
export async function setTrayStatus(tooltip: string, menu: string, warn: boolean): Promise<void> {
  await call("set_tray_status", { tooltip, menu, warn });
}

/**
 * One tray icon per tool (menu lines, hover card, and its RGBA pixels, or null for the picture
 * last sent); no rings brings back the Tokai icon. False when Rust has no picture for a ring
 * sent without one: send them all.
 */
export async function setTrayRings(
  rings: { id: string; rgba: number[] | null; size: number; lines: string[]; tip: TrayTip }[],
): Promise<boolean> {
  if (!isTauri()) return true;
  try {
    return await invoke<boolean>("set_tray_rings", { rings });
  } catch (error) {
    console.warn("[tokai] set_tray_rings failed", error);
    return true;
  }
}

/**
 * Grow/shrink the panel window to match content: parked bottom-right, or where the user dragged it.
 * Resolves to the tallest the window may be on its screen (logical px), or null in the browser.
 */
export async function fitPanelHeight(contentHeight: number): Promise<number | null> {
  const height = Math.ceil(contentHeight);
  if (!(height > 0) || !isTauri()) return null;
  try {
    return await invoke<number>("fit_panel_height", { height });
  } catch {
    return null;
  }
}

let lastVisit = 0;
const visit = createVisitTracker();
/**
 * The pointer moved over the panel (`createVisitTracker`: a panel that appears under a pointer
 * standing still is not visited). On Hyprland, Sway and the like the panel folds on focus loss
 * only after this (#95), so crossing other windows on the way to it does not close it; on any
 * desktop the panel shown at launch waits for it too, so a window manager starting after Tokai
 * does not fold it unseen.
 */
export function notePanelVisit(event: PointerEvent): void {
  if (!isTauri() || !visit.move(event.screenX, event.screenY)) return;
  const now = Date.now();
  if (now - lastVisit < 1000) return;
  lastVisit = now;
  void call("panel_visited");
}

/** The pointer left the panel or the window lost focus: the next visit needs a new move. */
export function resetPanelVisit(): void {
  visit.reset();
}

/** Pin keeps the panel always-on-top; unpin auto-hides when focus moves elsewhere. */
export async function setPanelPinned(pinned: boolean): Promise<void> {
  await call("set_panel_pinned", { pinned });
}

/**
 * Linux: cut the window to the panel's rounded rectangle (CSS pixels). False when the window
 * manager ignores the cut (Hyprland, Sway, …): the panel should then draw itself square (#93).
 */
export async function setPanelShape(rect: {
  x: number;
  y: number;
  width: number;
  height: number;
  radius: number;
}): Promise<boolean> {
  try {
    return (await invoke<boolean>("set_panel_shape", rect)) !== false;
  } catch {
    return true; // browser preview
  }
}

/**
 * Mouse-down handler for a bar that moves the window (the panel header, the
 * Analytics top bar). The drag starts only once the pointer moves: a plain
 * click must not start a window-manager move, which can take focus away and
 * fold an unpinned panel. Controls inside the bar keep their clicks.
 */
export function dragFromBar(e: MouseEvent): void {
  const target = e.target as HTMLElement;
  if (target.closest("button, a, input, textarea, select, [data-no-drag]")) return;
  if (e.button !== 0) return;
  const startX = e.screenX;
  const startY = e.screenY;
  const stop = () => {
    window.removeEventListener("mousemove", onMove);
    window.removeEventListener("mouseup", stop);
  };
  const onMove = (move: MouseEvent) => {
    if ((move.buttons & 1) === 0) return stop();
    if (Math.hypot(move.screenX - startX, move.screenY - startY) < 4) return;
    stop();
    void startWindowDrag();
  };
  window.addEventListener("mousemove", onMove);
  window.addEventListener("mouseup", stop);
}

/** Start a native window drag from the panel surface. */
export async function startWindowDrag(): Promise<void> {
  try {
    await call("cancel_panel_snap");
    await getCurrentWindow().startDragging();
  } catch {
    // browser / non-tauri preview
  }
}
