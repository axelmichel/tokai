/**
 * Readable translucency. A translucent Tokai blends its colors with whatever is
 * behind the window. This finds the lowest opacity at which the theme's text and
 * indicator colors still contrast enough with their background layers, for a
 * measured range of backdrop brightness, or for the worst case (black to white)
 * when the backdrop cannot be read.
 *
 * Two blends, matching the two platform paths in theme.ts:
 * - whole window (Linux): the window manager fades text and background alike.
 * - see-through backgrounds (macOS, Windows): only backgrounds fade; text stays solid.
 */

/** Brightness of the desktop near the panel, as sRGB gray levels from 0 (black) to 1 (white). */
export type Backdrop = { lo: number; hi: number };

/** No reading of the desktop: assume anything from black to white. */
export const ANY_BACKDROP: Backdrop = { lo: 0, hi: 1 };

/** A foreground color and the contrast it needs (WCAG: 4.5 for body text, 3 for UI parts). */
export type Ink = { color: string; target: number };

type RGB = [number, number, number];

export function rgb(hex: string): RGB {
  const h = hex.replace("#", "");
  const full =
    h.length === 3
      ? h
          .split("")
          .map((c) => c + c)
          .join("")
      : h;
  const n = parseInt(full.slice(0, 6), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function luminance([r, g, b]: RGB): number {
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

function contrast(a: RGB, b: RGB): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** WCAG relative luminance of a `#rrggbb` color (0 black to 1 white). */
export function relativeLuminance(hex: string): number {
  return luminance(rgb(hex));
}

/** WCAG contrast ratio of two `#rrggbb` colors (1 to 21). */
export function contrastRatio(a: string, b: string): number {
  return contrast(rgb(a), rgb(b));
}

/** Compositors blend in sRGB: alpha of the color over a gray backdrop. */
function over(color: RGB, gray: number, alpha: number): RGB {
  const d = gray * 255;
  return color.map((c) => c * alpha + d * (1 - alpha)) as RGB;
}

const STEP = 0.01;
/**
 * A pair the opaque theme barely passes (or misses) cannot keep its target at
 * any translucency; it keeps this share of its opaque contrast instead, so one
 * borderline color does not pin every theme at 100%.
 */
const KEEP = 0.85;

/**
 * The lowest opacity, from `min` up to 1, at which every ink keeps its target
 * contrast on every background layer over both ends of the backdrop range.
 * A pair near its target when opaque needs KEEP of its opaque contrast.
 * Scans down from opaque, so the answer is safe for every opacity above it.
 */
export function readableFloor(
  inks: Ink[],
  backgrounds: string[],
  backdrop: Backdrop,
  wholeWindow: boolean,
  min: number,
): number {
  const pairs = inks.flatMap((ink) =>
    backgrounds.map((bg) => {
      const [fg, back] = [rgb(ink.color), rgb(bg)];
      return { fg, back, need: Math.min(ink.target, KEEP * contrast(fg, back)) - 1e-9 };
    }),
  );
  const grays = [backdrop.lo, backdrop.hi].map((g) => Math.min(1, Math.max(0, g)));
  const passes = (alpha: number) =>
    pairs.every(({ fg, back, need }) =>
      grays.every((g) => contrast(wholeWindow ? over(fg, g, alpha) : fg, over(back, g, alpha)) >= need),
    );
  let floor = 1;
  for (let alpha = 1 - STEP; alpha >= min - 1e-9; alpha -= STEP) {
    if (!passes(alpha)) break;
    floor = alpha;
  }
  return Math.round(floor * 100) / 100;
}

/** How far a floor must fall before it is lowered, so a flickering backdrop does not make the panel pulse. */
export const HYSTERESIS = 0.05;

/** A higher floor applies at once (readability first); a lower one only past the hysteresis band. */
export function settleFloor(previous: number | null, next: number): number {
  if (previous === null || next >= previous || previous - next >= HYSTERESIS - 1e-9) return next;
  return previous;
}

/** The opacity actually used: the user's, raised to the readable floor when that is on. */
export function effectiveOpacity(
  appearance: { translucent: boolean; opacity: number; readable: boolean },
  floor: number | null,
): number {
  if (!appearance.translucent) return 1;
  return appearance.readable && floor !== null ? Math.max(appearance.opacity, floor) : appearance.opacity;
}
