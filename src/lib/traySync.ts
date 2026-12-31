import { type Accessor, createEffect } from "solid-js";
import { language } from "./language";
import { showTray } from "./trayIcons";
import type { UsageSnapshot } from "./types";
import { isBrowserPreview } from "./usage";
import { sendLanguage } from "./windowMode";

/** Keeps what Rust shows in step with the panel: the language, and the tray's figures. Call once, from the app. */
export function createTraySync(snapshot: Accessor<UsageSnapshot>, themeId: Accessor<string>): void {
  // The tray menus' actions and the alerts are Rust's own words.
  createEffect(() => void sendLanguage(language()));

  // The tray tooltip, status line, dot and rings follow each complete snapshot, and the language.
  createEffect(() => {
    const current = snapshot();
    if (current.pending?.length || !current.providers.length || isBrowserPreview) return;
    showTray(current, themeId());
  });
}
