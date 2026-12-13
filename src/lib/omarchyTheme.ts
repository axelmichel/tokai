/**
 * Following the Omarchy theme, live: asks Rust for the active Omarchy theme at
 * launch and takes each `omarchy-theme` event its folder watch sends on a
 * switch. The last dark palette is kept in localStorage, so every window (the
 * tray card too) opens on it at once, and a light theme leaves it in place.
 */
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createSignal, onCleanup, onMount } from "solid-js";
import tokyoNight from "../themes/tokyo-night.json";
import { OMARCHY_ID, type OmarchyTheme, themeFromOmarchy } from "./omarchyPalette";
import type { ThemeTokens } from "./types";

const PALETTE_KEY = "tokai.omarchy-palette";

/** The active Omarchy theme; null without Omarchy (and in the browser preview). */
const [omarchyTheme, setOmarchyTheme] = createSignal<OmarchyTheme | null>(null);
/** Counts palette changes, so what draws with the Omarchy palette can redraw. */
const [omarchyRevision, setOmarchyRevision] = createSignal(0);

export { omarchyRevision, omarchyTheme };

/** The last dark Omarchy palette Tokai took, or null before the first one. */
export function omarchyPalette(): ThemeTokens | null {
  try {
    const saved = JSON.parse(localStorage.getItem(PALETTE_KEY) ?? "null") as ThemeTokens | null;
    return saved && typeof saved.bg === "string" && typeof saved.fg === "string" ? saved : null;
  } catch {
    return null;
  }
}

function take(theme: OmarchyTheme | null) {
  const palette = theme && themeFromOmarchy(theme, tokyoNight as ThemeTokens);
  if (palette) {
    try {
      localStorage.setItem(PALETTE_KEY, JSON.stringify(palette));
    } catch {
      // ignore
    }
  }
  setOmarchyTheme(theme);
  setOmarchyRevision((n) => n + 1);
}

/**
 * The app's side: on Omarchy, "omarchy" follows its theme. A first launch starts
 * out following it (a theme someone picked is never replaced), each switch
 * repaints, and without Omarchy (any more) `fallback` takes its place.
 */
export function createOmarchyFollow(
  themeId: () => string,
  setTheme: (id: string) => void,
  options: { firstLaunch: boolean; fallback: string },
): void {
  onMount(() => {
    let first = options.firstLaunch;
    const stop = followOmarchyTheme((omarchy) => {
      if (!omarchy) {
        if (themeId() === OMARCHY_ID) setTheme(options.fallback);
      } else if (first || themeId() === OMARCHY_ID) {
        setTheme(OMARCHY_ID);
      }
      first = false;
    });
    onCleanup(stop);
  });
}

/** Reads the theme now and on every switch; `onChange` runs after each. Returns a stop. */
function followOmarchyTheme(onChange: (theme: OmarchyTheme | null) => void): () => void {
  if (!isTauri()) return () => undefined;
  const apply = (theme: OmarchyTheme | null) => {
    take(theme);
    onChange(theme);
  };
  void invoke<OmarchyTheme | null>("get_omarchy_theme")
    .then(apply)
    .catch(() => undefined);
  const stop = listen<OmarchyTheme | null>("omarchy-theme", (event) => apply(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}
