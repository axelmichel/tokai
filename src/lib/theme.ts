import { invoke, isTauri } from "@tauri-apps/api/core";
import catppuccinMocha from "../themes/catppuccin-mocha.json";
import dracula from "../themes/dracula.json";
import editorial from "../themes/editorial.json";
import githubDark from "../themes/github-dark.json";
import gruvboxDark from "../themes/gruvbox-dark.json";
import nord from "../themes/nord.json";
import oneDark from "../themes/one-dark.json";
import rosePine from "../themes/rose-pine.json";
import solarizedDark from "../themes/solarized-dark.json";
import tokyoNight from "../themes/tokyo-night.json";
import { OMARCHY_ID } from "./omarchyPalette";
import { omarchyPalette } from "./omarchyTheme";
import { ANY_BACKDROP, type Backdrop, effectiveOpacity, type Ink, readableFloor, rgb } from "./readability";
import type { ThemeTokens } from "./types";

const STORAGE_KEY = "tokai-theme";
const STORAGE_VERSION_KEY = "tokai-theme-version";
// Bumped when the default theme changes, so the new default applies once.
const STORAGE_VERSION = "5";
export const DEFAULT_THEME_ID = "tokyo-night";
const APPEARANCE_KEY = "tokai.appearance";

export const themes: ThemeTokens[] = [
  tokyoNight,
  dracula,
  catppuccinMocha,
  nord,
  oneDark,
  gruvboxDark,
  rosePine,
  solarizedDark,
  githubDark,
  editorial,
] as ThemeTokens[];

/**
 * A first launch: no theme was ever stored. Read before anything stores one, so
 * an Omarchy first launch can start out following the Omarchy theme while a
 * theme someone already picked is never replaced.
 */
export const FIRST_THEME_LAUNCH = (() => {
  try {
    return localStorage.getItem(STORAGE_KEY) === null;
  } catch {
    return false;
  }
})();

/**
 * Every theme is dark; chart colors are validated against each surface. "omarchy"
 * is the last dark palette taken from the Omarchy theme (Tokyo Night before one).
 */
export function getThemeById(id: string): ThemeTokens {
  if (id === OMARCHY_ID) return omarchyPalette() ?? (tokyoNight as ThemeTokens);
  return themes.find((t) => t.id === id) ?? (tokyoNight as ThemeTokens);
}

export function getStoredThemeId(): string {
  try {
    if (localStorage.getItem(STORAGE_VERSION_KEY) !== STORAGE_VERSION) {
      localStorage.setItem(STORAGE_KEY, DEFAULT_THEME_ID);
      localStorage.setItem(STORAGE_VERSION_KEY, STORAGE_VERSION);
      return DEFAULT_THEME_ID;
    }
    return localStorage.getItem(STORAGE_KEY) ?? DEFAULT_THEME_ID;
  } catch {
    return DEFAULT_THEME_ID;
  }
}

/** Window translucency. Opacity applies to every background layer; text stays solid. */
export type Appearance = {
  translucent: boolean;
  /** 0.4 (most see-through) to 1 (solid). */
  opacity: number;
  /** Keep text readable: raise opacity when the desktop behind would wash text out. */
  readable: boolean;
};

export const DEFAULT_APPEARANCE: Appearance = { translucent: false, opacity: 0.85, readable: true };

/**
 * Linux keeps an opaque window (transparent WebKitGTK windows do not repaint
 * reliably) and fades the whole window through the window manager, text
 * included. macOS and Windows draw see-through backgrounds instead.
 */
export const WHOLE_WINDOW_OPACITY = /Linux/i.test(navigator.userAgent) && !/Android/i.test(navigator.userAgent);
export const MIN_OPACITY = 0.4;

export function getStoredAppearance(): Appearance {
  try {
    const raw = JSON.parse(localStorage.getItem(APPEARANCE_KEY) ?? "null");
    if (raw && typeof raw.translucent === "boolean" && typeof raw.opacity === "number") {
      return {
        translucent: raw.translucent,
        opacity: Math.min(1, Math.max(MIN_OPACITY, raw.opacity)),
        // Saved before the setting existed: on.
        readable: raw.readable !== false,
      };
    }
  } catch {
    // ignore malformed or unavailable storage
  }
  return DEFAULT_APPEARANCE;
}

export function storeAppearance(appearance: Appearance): void {
  try {
    localStorage.setItem(APPEARANCE_KEY, JSON.stringify(appearance));
  } catch {
    // ignore quota / private mode
  }
}

/** The solid colors each background layer uses before translucency. */
type Layers = {
  bg: string;
  panel: string;
  sidebar: string;
  canvas: string;
  card: string;
  surface: string;
};

function layersFor(theme: ThemeTokens): Layers {
  if (theme.id === "dracula") {
    return {
      bg: "#1e1f29",
      panel: "#282a36",
      sidebar: "#191a21",
      canvas: "#23242f",
      card: "#2b2d3a",
      surface: "#313341",
    };
  }
  return {
    bg: theme.bg,
    panel: theme.bg,
    sidebar: mix(theme.bg, "#000000", 0.25),
    canvas: theme.bg,
    card: theme.surface,
    surface: theme.surface,
  };
}

function mix(a: string, b: string, amount: number): string {
  const [ar, ag, ab] = rgb(a);
  const [br, bg, bb] = rgb(b);
  const c = (x: number, y: number) => Math.round(x + (y - x) * amount);
  return `#${[c(ar, br), c(ag, bg), c(ab, bb)].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}

function rgba(hex: string, alpha: number): string {
  const [r, g, b] = rgb(hex);
  return `rgba(${r}, ${g}, ${b}, ${Number(alpha.toFixed(3))})`;
}

/**
 * The lowest readable opacity for this theme over a backdrop (any backdrop when
 * none was read): body text needs 4.5:1, secondary text, accents, focus rings
 * and meter colors 3:1, on every layer text sits on.
 */
export function readabilityFloor(theme: ThemeTokens, backdrop: Backdrop = ANY_BACKDROP): number {
  const layers = layersFor(theme);
  const inks: Ink[] = [
    { color: theme.fg, target: 4.5 },
    ...[theme.muted, theme.accent, theme.good, theme.warn, theme.bad].map((color) => ({ color, target: 3 })),
  ];
  const backgrounds = [...new Set([layers.panel, layers.card, layers.surface, layers.canvas])];
  return readableFloor(inks, backgrounds, backdrop, WHOLE_WINDOW_OPACITY, MIN_OPACITY);
}

export function applyTheme(
  theme: ThemeTokens,
  appearance: Appearance = getStoredAppearance(),
  floor: number | null = null,
): void {
  const root = document.documentElement;
  root.style.setProperty("--tokai-fg", theme.fg);
  root.style.setProperty("--tokai-muted", theme.muted);
  root.style.setProperty("--tokai-accent", theme.accent);
  root.style.setProperty("--tokai-good", theme.good);
  root.style.setProperty("--tokai-warn", theme.warn);
  root.style.setProperty("--tokai-bad", theme.bad);
  root.style.setProperty("--tokai-fill", theme.accent);
  root.style.setProperty("--tokai-cyan", theme.id === "dracula" ? "#8BE9FD" : theme.accent);
  root.style.setProperty("--tokai-pink", theme.id === "dracula" ? "#FF79C6" : theme.warn);
  root.style.setProperty("--tokai-border", theme.id === "dracula" ? "rgba(68, 71, 90, 0.9)" : theme.border);
  root.style.setProperty(
    "--tokai-border-soft",
    theme.id === "dracula" ? "rgba(68, 71, 90, 0.55)" : rgba(theme.border, 0.75),
  );

  // Translucency: every background layer takes the same opacity. Solid by default.
  const seeThrough = appearance.translucent && !WHOLE_WINDOW_OPACITY;
  const opacity = effectiveOpacity(appearance, floor);
  const alpha = seeThrough ? opacity : 1;
  const layers = layersFor(theme);
  root.style.setProperty("--tokai-bg", rgba(layers.bg, alpha));
  root.style.setProperty("--tokai-bg-elevated", rgba(layers.panel, alpha));
  root.style.setProperty("--tokai-panel-bg", rgba(layers.panel, alpha));
  root.style.setProperty("--tokai-sidebar", rgba(layers.sidebar, alpha));
  root.style.setProperty("--tokai-canvas", rgba(layers.canvas, alpha));
  root.style.setProperty("--tokai-card", rgba(layers.card, alpha));
  root.style.setProperty("--tokai-surface", rgba(layers.surface, alpha));
  // Native popups (a select's open list) cannot be see-through: always the solid panel color.
  root.style.setProperty("--tokai-menu-bg", layers.panel);
  // Outside the rounded panel and Analytics card. macOS and Windows windows are transparent, so
  // it stays see-through there and their corners stay round (a browser preview keeps the color).
  // Linux shapes an opaque window instead, or draws the panel square where it cannot, so there it
  // is the theme's color unless translucent.
  root.style.setProperty(
    "--tokai-window-bg",
    seeThrough || (!WHOLE_WINDOW_OPACITY && isTauri()) ? "transparent" : layers.panel,
  );
  root.classList.toggle("tokai-translucent", appearance.translucent);
  if (WHOLE_WINDOW_OPACITY && isTauri()) {
    void invoke("set_window_opacity", {
      opacity,
    }).catch(() => undefined);
  }

  try {
    localStorage.setItem(STORAGE_KEY, theme.id);
  } catch {
    // ignore
  }
}
