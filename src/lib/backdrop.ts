import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { createEffect, createMemo, createSignal, onCleanup, onMount, untrack } from "solid-js";
import { MOVED_MS, type Readability, type Sample, startReader } from "./backdropReader";
import { OMARCHY_ID } from "./omarchyPalette";
import { omarchyRevision } from "./omarchyTheme";
import { type Appearance, applyTheme, getThemeById, readabilityFloor } from "./theme";
import type { ThemeTokens } from "./types";

/** The last floor and where it came from. Kept after a stop, so a restart (theme change) starts from it. */
const [readability, setReadability] = createSignal<Readability | null>(null);

export { readability };

function watchReadability(theme: ThemeTokens, start: number | null, onFloor: (floor: number) => void) {
  return startReader(start, onFloor, {
    supported: isTauri(),
    sample: () => invoke<Sample>("sample_backdrop"),
    floorFor: (backdrop) => readabilityFloor(theme, backdrop),
    subscribe: (wake) => {
      const win = getCurrentWindow();
      const stops = [win.onMoved(() => wake(MOVED_MS)), win.onFocusChanged(() => wake(0))];
      const onVisible = () => document.visibilityState === "visible" && wake(0);
      document.addEventListener("visibilitychange", onVisible);
      return () => {
        document.removeEventListener("visibilitychange", onVisible);
        for (const stop of stops) void stop.then((off) => off());
      };
    },
    setTimer: (run, ms) => setTimeout(run, ms),
    clearTimer: (timer) => clearTimeout(timer as ReturnType<typeof setTimeout>),
    report: setReadability,
  });
}

/**
 * Runs the watcher while translucency and "Keep text readable" are both on, and
 * restarts it on a theme change. Applies the theme on mount and on each new floor;
 * returns the floor in force (null when off).
 */
export function createReadableFloor(themeId: () => string, appearance: () => Appearance): () => number | null {
  const watched = createMemo(() => (appearance().translucent && appearance().readable ? themeId() : null));
  const floor = () => (watched() === null ? null : (readability()?.floor ?? null));
  const apply = (next: number) => applyTheme(getThemeById(untrack(themeId)), untrack(appearance), next);
  onMount(() => applyTheme(getThemeById(themeId()), appearance(), floor()));
  createEffect(() => {
    const id = watched();
    // A new Omarchy palette is a theme change too: restart on it.
    if (id === OMARCHY_ID) omarchyRevision();
    if (id !== null) onCleanup(watchReadability(getThemeById(id), untrack(floor), apply));
  });
  return floor;
}
