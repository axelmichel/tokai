import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { roundAnalyticsCorners } from "./analyticsCorners";
import { toggleAnalyticsFullscreen } from "./windowMode";

/** Analytics page zoom (Ctrl/Cmd +, -, 0), saved on this computer. */
const STORAGE_KEY = "tokai.analytics.zoom";
const MIN_ZOOM = 0.75;
const MAX_ZOOM = 2;
const STEP = 0.1;

export function clampZoom(value: number): number {
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(value * 100) / 100));
}

export function storedZoom(): number {
  try {
    const raw = Number(localStorage.getItem(STORAGE_KEY));
    return Number.isFinite(raw) && raw > 0 ? clampZoom(raw) : 1;
  } catch {
    return 1;
  }
}

/** Webview zoom in the app; CSS zoom in the browser preview. */
export async function applyZoom(zoom: number): Promise<void> {
  const root = document.documentElement;
  if (!isTauri()) {
    root.style.zoom = zoom === 1 ? "" : String(zoom);
    return;
  }
  try {
    await getCurrentWebviewWindow().setZoom(zoom);
    await roundAnalyticsCorners({ zoom });
  } catch {
    // permission or preview shell
  }
}

async function setZoom(zoom: number): Promise<void> {
  try {
    localStorage.setItem(STORAGE_KEY, String(zoom));
  } catch {
    // ignore quota / private mode
  }
  await applyZoom(zoom);
}

/** Zoom keys: the change each makes, or `null` to reset. */
const ZOOM_KEYS: Record<string, number | null> = { "=": STEP, "+": STEP, "-": -STEP, _: -STEP, "0": null };

/** While Analytics shows: Ctrl/Cmd + and - zoom, Ctrl/Cmd 0 resets, F11 toggles full screen. */
export function bindAnalyticsKeys(): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "F11") {
      e.preventDefault();
      void toggleAnalyticsFullscreen();
      return;
    }
    if (!(e.ctrlKey || e.metaKey) || !(e.key in ZOOM_KEYS)) return;
    e.preventDefault();
    const step = ZOOM_KEYS[e.key];
    void setZoom(step === null ? 1 : clampZoom(storedZoom() + step));
  };
  window.addEventListener("keydown", onKey);
  return () => window.removeEventListener("keydown", onKey);
}
