import { For, Show } from "solid-js";
import { LanguageSelect } from "../../components/LanguagePicker";
import { t } from "../../lib/i18n";
import { START_VIEWS, type StartView, startView, startViewName, storeStartView } from "../../lib/layout";
import { isBrowserPreview } from "../../lib/usage";
import { Setting, SettingsSection, SwitchSetting } from "./Setting";
import { iconOn, toggleStartAtLogin, toggleTrayIcon, trayNote, traySettings } from "./trayStore";

const MAC = /Mac/i.test(navigator.userAgent);
/** "tray", or "menu bar" on macOS. */
export const trayPlace = (): string => t(MAC ? "set.place.menuBar" : "set.place.tray");

type RefreshOption = { ms: number; label: string };

/**
 * Settings → Essentials: what most people set once, first. Start at login, the
 * tray / menu-bar icon (issue #41), how often usage is read, and the view Tokai
 * opens on.
 */
export default function EssentialsSection(props: {
  refreshMs: number;
  refreshOptions: readonly RefreshOption[];
  onRefreshInterval: (ms: number) => void;
}) {
  const s = traySettings;
  const locked = () => !s() || isBrowserPreview;
  const iconHint = () => {
    if (!iconOn()) return t("set.icon.off", { place: trayPlace() });
    if (s() && !s()?.trayAvailable) return t("set.icon.noTray");
    return t("set.icon.on", { place: trayPlace() });
  };

  return (
    <SettingsSection id="essentials" title={t("set.title.essentials")} find="find.essentials">
      <SwitchSetting
        id="start-at-login"
        label={t("set.login")}
        find="find.login"
        hint={iconOn() && s()?.trayAvailable ? t("set.login.quiet", { place: trayPlace() }) : t("set.login.opens")}
        on={s()?.startAtLogin ?? false}
        locked={locked()}
        onToggle={toggleStartAtLogin}
      />
      <SwitchSetting
        id="tray-icon"
        label={t("set.icon", { place: trayPlace() })}
        find="find.icon"
        hint={iconHint()}
        on={iconOn()}
        locked={locked()}
        onToggle={toggleTrayIcon}
      />
      <Setting label={t("language.title")} labelFor="language" find="find.language" hint={t("set.language.hint")}>
        <LanguageSelect id="language" />
      </Setting>
      <Setting label={t("set.refresh")} labelFor="refresh-every" find="find.refresh" hint={t("set.refresh.hint")}>
        <select
          id="refresh-every"
          class="theme-picker__select"
          value={String(props.refreshMs)}
          onChange={(e) => props.onRefreshInterval(Number(e.currentTarget.value))}
        >
          <For each={props.refreshOptions}>{(o) => <option value={o.ms}>{o.label}</option>}</For>
        </select>
      </Setting>
      <Setting label={t("set.openOn")} labelFor="start-view" find="find.openOn" hint={t("set.openOn.hint")}>
        <select
          id="start-view"
          class="theme-picker__select layout__select"
          value={startView()}
          onChange={(e) => storeStartView(e.currentTarget.value as StartView)}
        >
          <For each={["panel", "analytics"] as const}>
            {(group) => (
              <optgroup label={t(group === "panel" ? "set.openOn.panel" : "nav.analytics")}>
                <For each={START_VIEWS.filter((view) => view.group === group)}>
                  {(view) => <option value={view.id}>{startViewName(view.id)}</option>}
                </For>
              </optgroup>
            )}
          </For>
        </select>
      </Setting>
      <Show when={trayNote()}>
        <p class="setting__hint" role="status">
          {trayNote()}
        </p>
      </Show>
    </SettingsSection>
  );
}
