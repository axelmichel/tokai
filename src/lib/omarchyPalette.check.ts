/**
 * Self-check for following the Omarchy theme. Run:
 * `node src/lib/omarchyPalette.check.ts` (Node 22.18+ strips the types).
 * Fixture colors come from Tokai's own theme files, so none are written here.
 */

import dracula from "../themes/dracula.json";
import tokyoNight from "../themes/tokyo-night.json";
import { OMARCHY_ID, type OmarchyTheme, omarchyThemeName, themeFromOmarchy } from "./omarchyPalette.ts";
import { contrastRatio } from "./readability.ts";
import type { ThemeTokens } from "./types.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}

/** Tokai's Tokyo Night, the fallback. */
const base = tokyoNight as ThemeTokens;
const other = dracula as ThemeTokens;

/** An Omarchy palette shaped like Omarchy's own colors.toml, filled from Dracula. */
const omarchy: OmarchyTheme = {
  name: "dracula",
  light: false,
  colors: {
    background: other.bg,
    lighter_background: other.surface,
    muted: other.border,
    foreground: other.muted,
    bright_foreground: other.fg,
    accent: other.accent,
  },
};

{
  const t = themeFromOmarchy(omarchy, base);
  assert(t?.id === OMARCHY_ID && t.name === "Omarchy (Dracula)", "id and name");
  assert(t?.bg === other.bg && t.surface === other.surface && t.border === other.border, "layers from Omarchy");
  assert(t?.fg === other.fg && t.accent === other.accent, "text and accent from Omarchy");
  assert(t?.good === base.good && t.warn === base.warn && t.bad === base.bad, "signal colors stay Tokai's");
  const muted = t?.muted ?? "";
  assert(muted !== t?.fg, "secondary text differs from text");
  assert(contrastRatio(muted, other.bg) < contrastRatio(other.fg, other.bg), "secondary text is dimmer than text");
  assert(contrastRatio(muted, other.bg) >= 3 && contrastRatio(muted, other.surface) >= 3, "and still readable");
}

{
  // Mapped from Omarchy's Tokyo Night, secondary text lands near Tokai's own.
  const tokyo: OmarchyTheme = {
    name: "tokyo-night",
    light: false,
    colors: { background: base.bg, lighter_background: base.surface, bright_foreground: base.fg, accent: base.accent },
  };
  const muted = themeFromOmarchy(tokyo, base)?.muted ?? "";
  const gap = Math.abs(contrastRatio(muted, base.bg) - contrastRatio(base.muted, base.bg));
  assert(gap < 0.5, `secondary text near Tokai's muted (contrast gap ${gap.toFixed(2)})`);
}

{
  // Light themes keep the last dark look: no tokens.
  assert(themeFromOmarchy({ ...omarchy, light: true }, base) === null, "light flag");
  const mislabeled = { ...omarchy, colors: { ...omarchy.colors, background: other.fg } };
  assert(themeFromOmarchy(mislabeled, base) === null, "light background labeled dark");
  assert(themeFromOmarchy({ ...omarchy, colors: { accent: other.accent } }, base) === null, "no background");
}

{
  // Colors that fall short of their contrast take Tokai's.
  const dim = { ...omarchy, colors: { ...omarchy.colors, bright_foreground: other.border, accent: other.surface } };
  const t = themeFromOmarchy(dim, base);
  assert(t?.fg === base.fg, "unreadable text falls back");
  assert(t?.accent === base.accent, "unreadable accent falls back");
  for (const [name, color] of Object.entries({ fg: t?.fg, accent: t?.accent })) {
    assert(color && contrastRatio(color, other.bg) >= 3, `${name} readable after fallback`);
  }
}

{
  // Missing keys are filled sensibly; a value that is not #rrggbb is ignored.
  const sparse: OmarchyTheme = {
    name: "",
    light: false,
    colors: { background: other.bg, foreground: other.fg, blue: other.accent, accent: "url(x)" },
  };
  const t = themeFromOmarchy(sparse, base);
  assert(t?.name === "Omarchy (current theme)", "unnamed theme");
  assert(t?.fg === other.fg, "foreground as text when there is no bright one");
  assert(t?.accent === other.accent, "blue when the accent is not a color");
  assert(/^#[0-9a-f]{6}$/i.test(t?.surface ?? "") && t?.surface !== other.bg, "surface mixed from the background");
  assert(t?.muted !== t?.fg && contrastRatio(t?.muted ?? "", other.bg) >= 3, "secondary text dimmer but readable");
}

assert(omarchyThemeName("tokyo-night") === "Tokyo Night", "name from slug");
assert(omarchyThemeName("matte-black") === "Matte Black", "two words");
assert(omarchyThemeName("") === "", "empty name");

if (failures.length) throw new Error(`omarchyPalette checks failed:\n${failures.join("\n")}`);
console.log("omarchyPalette checks passed");
