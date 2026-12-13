import { createMemo, For, Show } from "solid-js";
import { OMARCHY_ID, omarchyThemeName } from "../../lib/omarchyPalette";
import { omarchyRevision, omarchyTheme } from "../../lib/omarchyTheme";
import { getThemeById, themes } from "../../lib/theme";
import type { ThemeTokens } from "../../lib/types";
import "../../styles/theme-picker.css";

type ThemePickerProps = {
  value: string;
  onChange: (themeId: string) => void;
};

/**
 * Every theme as a small preview: background, a card, the accent, and the status colors.
 * On Omarchy, an "Omarchy" tile comes first: it follows the system theme.
 */
export default function ThemePicker(props: ThemePickerProps) {
  const tiles = createMemo<ThemeTokens[]>(() => {
    omarchyRevision();
    return omarchyTheme() ? [{ ...getThemeById(OMARCHY_ID), name: "Omarchy" }, ...themes] : themes;
  });
  const lightNote = () => props.value === OMARCHY_ID && omarchyTheme()?.light;
  const followed = () => omarchyThemeName(omarchyTheme()?.name ?? "") || "your theme";

  return (
    <>
      <div class="theme-gallery" role="radiogroup" aria-label="Theme">
        <For each={tiles()}>
          {(theme) => (
            // biome-ignore lint/a11y/useSemanticElements: a button with role="radio" keeps the tile preview markup; aria-checked carries the state
            <button
              type="button"
              role="radio"
              aria-checked={props.value === theme.id}
              class={`theme-tile${props.value === theme.id ? " is-selected" : ""}`}
              title={theme.id === OMARCHY_ID ? `Follows your Omarchy theme: ${followed()}` : undefined}
              onClick={() => props.onChange(theme.id)}
            >
              <span class="theme-tile__preview" style={{ background: theme.bg }} aria-hidden="true">
                <span class="theme-tile__card" style={{ background: theme.surface, "border-color": theme.border }}>
                  <span class="theme-tile__line" style={{ background: theme.fg }} />
                  <span class="theme-tile__line theme-tile__line--short" style={{ background: theme.muted }} />
                  <span class="theme-tile__bar" style={{ background: theme.accent }} />
                </span>
                <span class="theme-tile__dots">
                  <span style={{ background: theme.good }} />
                  <span style={{ background: theme.warn }} />
                  <span style={{ background: theme.bad }} />
                </span>
              </span>
              <span class="theme-tile__name">
                {/* One line on every tile, so the Omarchy tile keeps its row the same height. */}
                <span class="theme-tile__label">
                  {theme.name}
                  <Show when={theme.id === OMARCHY_ID}>
                    <span class="theme-tile__follows"> · {followed()}</span>
                  </Show>
                </span>
                <span class="theme-tile__check" aria-hidden="true">
                  {props.value === theme.id ? "✓" : ""}
                </span>
              </span>
            </button>
          )}
        </For>
      </div>
      <Show when={lightNote()}>
        <p class="theme-note">Light themes aren't supported yet, so Tokai keeps its last dark look.</p>
      </Show>
    </>
  );
}
