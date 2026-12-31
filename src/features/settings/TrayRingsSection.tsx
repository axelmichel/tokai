import { For } from "solid-js";
import { t } from "../../lib/i18n";
import { PANEL_TOOLS } from "../../lib/layout";
import { storeTrayPrefs, trayPrefs } from "../../lib/trayIcons";
import { trayPlace } from "./EssentialsSection";
import { Setting, SettingsSection, SwitchSetting } from "./Setting";
import { iconOn } from "./trayStore";

const TOOLS = Object.entries(PANEL_TOOLS).map(([id, label]) => ({ id, label }));

/**
 * Settings → Tray rings: a usage ring per tool in place of the Tokai icon, and which
 * tools get one. Rings need the icon, which is in Essentials.
 */
export default function TrayRingsSection() {
  const shown = (id: string) => !trayPrefs().hidden.includes(id);
  const flip = (id: string) => {
    const { hidden } = trayPrefs();
    storeTrayPrefs({ ...trayPrefs(), hidden: shown(id) ? [...hidden, id] : hidden.filter((h) => h !== id) });
  };

  return (
    <SettingsSection id="rings" title={t("set.title.rings")} find="find.rings">
      <SwitchSetting
        id="tray-rings"
        label={t("rings.on")}
        find="find.ringPerTool"
        hint={t(iconOn() ? "rings.on.hint" : "rings.needIcon", { place: trayPlace() })}
        on={trayPrefs().rings}
        dim={!iconOn()}
        onToggle={() => storeTrayPrefs({ ...trayPrefs(), rings: !trayPrefs().rings })}
      />
      <Setting
        label={t("rings.tools")}
        find="find.ringTools"
        hint={t("rings.tools.hint")}
        dim={!iconOn() || !trayPrefs().rings}
        stack
      >
        <fieldset class="settings-chips" aria-label={t("rings.tools")}>
          <For each={TOOLS}>
            {(tool) => (
              <button
                type="button"
                class="settings-chip"
                aria-pressed={shown(tool.id)}
                disabled={!iconOn() || !trayPrefs().rings}
                onClick={() => flip(tool.id)}
              >
                <span class="settings-chip__check" aria-hidden="true">
                  {shown(tool.id) ? "✓" : ""}
                </span>
                {tool.label}
              </button>
            )}
          </For>
        </fieldset>
      </Setting>
    </SettingsSection>
  );
}
