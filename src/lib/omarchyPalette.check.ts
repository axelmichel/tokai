/**
 * Self-check for following the Omarchy theme. Run:
 * `node src/lib/omarchyPalette.check.ts` (Node 22.18+ strips the types).
 */

import { OMARCHY_ID, type OmarchyTheme, omarchyThemeName, themeFromOmarchy } from "./omarchyPalette.ts";
import { contrastRatio } from "./readability.ts";
import type { ThemeTokens } from "./types.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}

// Tokai's Tokyo Night, the fallback.
const base: ThemeTokens = {
  id: "tokyo-night",
  name: "Tokyo Night",
  bg: "#1A1B26",
  surface: "#24283B",
  border: "#3B4261",
  fg: "#C0CAF5",
  muted: "#9AA5CE",
  accent: "#7AA2F7",
  good: "#9ECE6A",
  warn: "#E0AF68",
  bad: "#F7768E",
};

// Omarchy's own Tokyo Night colors.toml.
const tokyo: OmarchyTheme = {
  name: "tokyo-night",
  light: false,
  colors: {
    accent: "#7aa2f7",
    selection: "#292e42",
    muted: "#414868",
    background: "#1a1b26",
    lighter_background: "#24283b",
    foreground: "#a9b1d6",
    light_foreground: "#b4bee6",
    bright_foreground: "#c0caf5",
  },
};

{
  const t = themeFromOmarchy(tokyo, base);
  assert(t?.id === OMARCHY_ID && t.name === "Omarchy (Tokyo Night)", "id and name");
  assert(t?.bg === "#1a1b26" && t.surface === "#24283b" && t.border === "#414868", "layers from Omarchy");
  assert(t?.fg === "#c0caf5" && t.accent === "#7aa2f7", "text and accent from Omarchy");
  assert(t?.muted === "#9ba4c7", `secondary text a step dimmer than text: ${t?.muted}`);
  assert(t?.good === base.good && t.warn === base.warn && t.bad === base.bad, "signal colors stay Tokai's");
}

{
  // Light themes keep the last dark look: no tokens.
  assert(themeFromOmarchy({ ...tokyo, light: true }, base) === null, "light flag");
  const mislabeled = { ...tokyo, colors: { ...tokyo.colors, background: "#f2f0e5" } };
  assert(themeFromOmarchy(mislabeled, base) === null, "light background labeled dark");
  assert(themeFromOmarchy({ ...tokyo, colors: { accent: "#7aa2f7" } }, base) === null, "no background");
}

{
  // Colors that fall short of their contrast take Tokai's.
  const dim = { ...tokyo, colors: { ...tokyo.colors, bright_foreground: "#3a3b46", accent: "#202130" } };
  const t = themeFromOmarchy(dim, base);
  assert(t?.fg === base.fg, "unreadable text falls back");
  assert(t?.accent === base.accent, "unreadable accent falls back");
  for (const [name, color] of Object.entries({ fg: t?.fg, accent: t?.accent })) {
    assert(color && contrastRatio(color, t?.bg ?? "") >= 3, `${name} readable after fallback`);
  }
}

{
  // Missing keys are filled sensibly; a value that is not #rrggbb is ignored.
  const sparse: OmarchyTheme = {
    name: "",
    light: false,
    colors: { background: "#101010", foreground: "#d0d0d0", blue: "#5f87d7", accent: "url(x)" },
  };
  const t = themeFromOmarchy(sparse, base);
  assert(t?.name === "Omarchy (current theme)", "unnamed theme");
  assert(t?.fg === "#d0d0d0", "foreground as text when there is no bright one");
  assert(t?.accent === "#5f87d7", "blue when the accent is not a color");
  assert(/^#[0-9a-f]{6}$/.test(t?.surface ?? "") && t?.surface !== "#101010", "surface mixed from the background");
  assert(t?.muted !== t?.fg && contrastRatio(t?.muted ?? "", "#101010") >= 3, "secondary text dimmer but readable");
}

assert(omarchyThemeName("tokyo-night") === "Tokyo Night", "name from slug");
assert(omarchyThemeName("matte-black") === "Matte Black", "two words");
assert(omarchyThemeName("") === "", "empty name");

if (failures.length) throw new Error(`omarchyPalette checks failed:\n${failures.join("\n")}`);
console.log("omarchyPalette checks passed");
