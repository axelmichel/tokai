/**
 * The quick panel's selected tab, kept while Tokai runs. Opening Analytics
 * unmounts the panel; coming back must show the tab the user left, whatever
 * is pinned meanwhile. Open on (the start view) picks only the first tab.
 */
import { createSignal, type Signal } from "solid-js";
import { pinnedPanelTab } from "./layout.ts";
import type { SourceId } from "./types.ts";

let tab: Signal<SourceId> | null = null;

/** The panel's tab signal: created from Open on at the first mount, the same one after. */
export function panelTabSignal(): Signal<SourceId> {
  tab ??= createSignal<SourceId>(pinnedPanelTab());
  return tab;
}

let claudeAccount: Signal<string> | null = null;

/** Which Claude account the Claude tab shows: its provider id, or "" for the first. */
export function claudeAccountSignal(): Signal<string> {
  claudeAccount ??= createSignal("");
  return claudeAccount;
}
