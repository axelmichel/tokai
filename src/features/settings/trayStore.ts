import { createSignal } from "solid-js";
import { t } from "../../lib/i18n";
import { getTraySettings, setStartAtLogin, setTrayIcon, type TraySettings } from "../../lib/traySettings";

/**
 * Rust's tray settings, shared by two Settings sections: Essentials (the icon and
 * Start at login) and Tray rings (rings need the icon). Read again each time
 * Settings opens, since a tray host can come and go.
 */
const [settings, setSettings] = createSignal<TraySettings | null>(null);
const [note, setNote] = createSignal("");

export const traySettings = settings;
/** Why the last change failed, if it did. */
export const trayNote = note;

export function reloadTraySettings(): void {
  getTraySettings().then(setSettings, (err) => setNote(t("set.trayFailed", { error: String(err) })));
}

async function change(run: () => Promise<TraySettings>) {
  try {
    setNote("");
    setSettings(await run());
  } catch (err) {
    setNote(t("set.changeFailed", { error: String(err) }));
  }
}

export const iconOn = () => settings()?.showIcon ?? true;

export function toggleTrayIcon(): void {
  void change(() => setTrayIcon(!iconOn()));
}

export function toggleStartAtLogin(): void {
  void change(() => setStartAtLogin(!(settings()?.startAtLogin ?? false)));
}
