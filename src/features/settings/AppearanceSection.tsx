import InfoTip from "../../components/InfoTip";
import { readability } from "../../lib/backdrop";
import { t } from "../../lib/i18n";
import { effectiveOpacity } from "../../lib/readability";
import { type Appearance, MIN_OPACITY, WHOLE_WINDOW_OPACITY } from "../../lib/theme";
import { Setting, SettingsSection, SwitchSetting } from "./Setting";
import ThemePicker from "./ThemePicker";

/** Settings → Appearance: the theme, translucency and Keep text readable. */
export default function AppearanceSection(props: {
  themeId: string;
  onThemeChange: (themeId: string) => void;
  appearance: Appearance;
  onAppearanceChange: (next: Appearance) => void;
}) {
  const a = () => props.appearance;
  const set = (patch: Partial<Appearance>) => props.onAppearanceChange({ ...a(), ...patch });
  const percent = () => Math.round(a().opacity * 100);
  const readableHint = () => {
    if (!a().readable) return t("look.readable.off");
    const info = readability();
    if (!a().translucent || !info) return t("look.readable.idle");
    const now = Math.round(effectiveOpacity(a(), info.floor) * 100);
    const least = Math.round(info.floor * 100);
    if (info.fromDesktop) return t("look.readable.follows", { least, now });
    return t(info.supported ? "look.readable.waiting" : "look.readable.blind", { least, now });
  };

  return (
    <SettingsSection id="appearance" title={t("set.title.appearance")} find="find.appearance">
      <Setting label={t("look.theme")} find="find.theme" hint={t("look.theme.hint")} stack>
        <ThemePicker value={props.themeId} onChange={props.onThemeChange} />
      </Setting>
      <SwitchSetting
        id="translucent-label"
        label={t("look.translucent")}
        find="find.translucent"
        info={
          <InfoTip
            text={t(WHOLE_WINDOW_OPACITY ? "look.translucent.linuxInfo" : "look.translucent.info")}
            label={t("look.translucent.about")}
          />
        }
        hint={t(WHOLE_WINDOW_OPACITY ? "look.translucent.linux" : "look.translucent.hint")}
        on={a().translucent}
        onToggle={() => set({ translucent: !a().translucent })}
      />
      <Setting
        label={t("look.opacity")}
        labelFor="opacity-range"
        find="find.opacity"
        hint={t("look.opacity.hint")}
        dim={!a().translucent}
      >
        <div class="setting__range">
          <input
            id="opacity-range"
            type="range"
            min={Math.round(MIN_OPACITY * 100)}
            max="100"
            step="5"
            value={percent()}
            disabled={!a().translucent}
            onInput={(e) => set({ opacity: Number(e.currentTarget.value) / 100 })}
          />
          <span class="setting__value">{percent()}%</span>
        </div>
      </Setting>
      <SwitchSetting
        id="readable-label"
        label={t("look.readable")}
        find="find.readable"
        hint={readableHint()}
        live
        on={a().readable}
        dim={!a().translucent}
        onToggle={() => set({ readable: !a().readable })}
      />
    </SettingsSection>
  );
}
