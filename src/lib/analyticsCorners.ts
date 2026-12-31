import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** The corner radius of `.analytics` (analytics.css), in CSS pixels. */
export const RADIUS = 18;
const ROUNDED = "tokai-analytics-rounded";
const SQUARE = "tokai-analytics-square";

let filled = false;
let zoom = 1;

/**
 * Linux: the window itself is cut to Analytics' round corners, so the desktop shows past them
 * instead of a square edge. Call on a change of zoom, or when the window starts or stops filling
 * the screen (then it is square). Where the window manager ignores the cut (Hyprland, Sway, …)
 * Analytics fills the window square, like the panel (#93). macOS and Windows round it with CSS.
 */
export async function roundAnalyticsCorners(change: { filled?: boolean; zoom?: number }): Promise<void> {
  filled = change.filled ?? filled;
  zoom = change.zoom ?? zoom;
  if (!isTauri()) return;
  try {
    const cut = await invoke<boolean | null>("set_analytics_corners", { radius: filled ? 0 : RADIUS * zoom });
    document.documentElement.classList.toggle(ROUNDED, cut === true);
    document.documentElement.classList.toggle(SQUARE, cut === false);
  } catch {
    // an older shell: Analytics keeps its CSS corners
  }
}

type Corner = "NorthWest" | "NorthEast" | "SouthWest" | "SouthEast";

/** Resize from a corner: the window's own grab area there is cut away with the corner. */
export function resizeFromCorner(event: MouseEvent, corner: Corner): void {
  if (event.button !== 0 || !isTauri()) return;
  event.preventDefault();
  void getCurrentWindow()
    .startResizeDragging(corner)
    .catch(() => undefined);
}
