/**
 * Omarchy's theme palette as Tokai theme tokens (Settings → Theme → Omarchy).
 * Pure, so `omarchyPalette.check.ts` runs it in Node; the live wiring is in
 * `omarchyTheme.ts`, the reading and watching in Rust (`omarchy_theme.rs`).
 *
 * - Background, cards, border, text and accent come from Omarchy. Secondary
 *   text is the theme's text a step toward its background: most themes have no
 *   dimmer text color of their own (or one brighter than their text).
 * - Good / warn / bad (green, amber, red) stay Tokai's own: they mean under 50%,
 *   from 50% and from 80% in the meters, and the pace in the tray rings, so a theme's muddy
 *   green or accent-like red never changes what a limit looks like.
 * - Text needs 4.5:1 and secondary text and the accent 3:1 on the background
 *   and on cards; a color that falls short takes Tokai's instead.
 * - Every Tokai theme is dark: a light Omarchy theme (or a light background
 *   labeled dark) gives null, and the panel keeps its last dark look.
 */
import { contrastRatio, relativeLuminance } from "./readability.ts";
import type { ThemeTokens } from "./types.ts";

export const OMARCHY_ID = "omarchy";

/** What Rust's `get_omarchy_theme` returns: only checked `#rrggbb` colors. */
export type OmarchyTheme = { name: string; light: boolean; colors: Record<string, string> };

/** `tokyo-night` → `Tokyo Night`. */
export function omarchyThemeName(name: string): string {
  return name
    .split(/[-_\s]+/)
    .filter(Boolean)
    .map((word) => word[0].toUpperCase() + word.slice(1))
    .join(" ");
}

const HEX = /^#[0-9a-f]{6}$/i;
/** How far secondary text sits from the text toward the background (Tokyo Night lands on Tokai's own muted). */
const MUTED_STEP = 0.22;

export function themeFromOmarchy(theme: OmarchyTheme, base: ThemeTokens): ThemeTokens | null {
  const c = (key: string) => (HEX.test(theme.colors[key] ?? "") ? theme.colors[key] : undefined);
  const bg = c("background");
  if (theme.light || !bg || isLight(bg)) return null;
  const text = c("bright_foreground") ?? c("foreground") ?? c("light_foreground");
  const surface = c("lighter_background") ?? mix(bg, text ?? base.fg, 0.08);
  const readable = (color: string | undefined, target: number) =>
    color && contrastRatio(color, bg) >= target && contrastRatio(color, surface) >= target ? color : undefined;
  const fg = readable(text, 4.5) ?? base.fg;
  return {
    id: OMARCHY_ID,
    name: `Omarchy (${omarchyThemeName(theme.name) || "current theme"})`,
    bg,
    surface,
    border: c("muted") ?? c("selection") ?? mix(bg, text ?? base.fg, 0.2),
    fg,
    // Omarchy's own `muted` is for dividers (the border above); Tokai's is secondary text.
    muted: readable(mix(fg, bg, MUTED_STEP), 3) ?? base.muted,
    accent: readable(c("accent") ?? c("blue"), 3) ?? base.accent,
    good: base.good,
    warn: base.warn,
    bad: base.bad,
  };
}

/** Above this luminance a color contrasts more with black than with white: a light background. */
const LIGHT_LUMINANCE = Math.sqrt(1.05 * 0.05) - 0.05;

function isLight(color: string): boolean {
  return relativeLuminance(color) > LIGHT_LUMINANCE;
}

function mix(a: string, b: string, amount: number): string {
  const ch = (hex: string, i: number) => parseInt(hex.slice(1 + i * 2, 3 + i * 2), 16);
  return `#${[0, 1, 2]
    .map((i) => Math.round(ch(a, i) + (ch(b, i) - ch(a, i)) * amount))
    .map((v) => v.toString(16).padStart(2, "0"))
    .join("")}`;
}
