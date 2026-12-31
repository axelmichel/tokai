import { invoke } from "@tauri-apps/api/core";
import { isBrowserPreview } from "./usage";

/** Settings → Essentials (the icon, Start at login; issue #41). Rust owns both; this only asks and sets. */
export type TraySettings = {
  /** Show Tokai's tray / menu-bar icon (on by default). */
  showIcon: boolean;
  /** A tray is on the desktop now (on Linux: a StatusNotifier host, e.g. GNOME's AppIndicator extension). */
  trayAvailable: boolean;
  startAtLogin: boolean;
};

const PREVIEW: TraySettings = { showIcon: true, trayAvailable: true, startAtLogin: false };

export async function getTraySettings(): Promise<TraySettings> {
  if (isBrowserPreview) return PREVIEW;
  return invoke<TraySettings>("get_tray_settings");
}

/** Shows or removes the icon; the panel switches between hiding to the tray and minimizing. */
export async function setTrayIcon(show: boolean): Promise<TraySettings> {
  return invoke<TraySettings>("set_tray_icon", { show });
}

export async function setStartAtLogin(on: boolean): Promise<TraySettings> {
  return invoke<TraySettings>("set_start_at_login", { on });
}
