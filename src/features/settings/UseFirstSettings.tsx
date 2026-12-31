import { createSignal } from "solid-js";
import { t } from "../../lib/i18n";
import { readUseFirst, storeUseFirst, type UseFirstPrefs } from "../../lib/useFirstPrefs";
import { SwitchSetting } from "./Setting";

/** Settings → Layout: the All tab's "Use … now" line, and whether its cards follow it. */
export default function UseFirstSettings() {
  const [prefs, setPrefs] = createSignal<UseFirstPrefs>(readUseFirst());
  const flip = (key: keyof UseFirstPrefs) => {
    const next = { ...prefs(), [key]: !prefs()[key] };
    setPrefs(next);
    storeUseFirst(next);
  };
  return (
    <>
      <SwitchSetting
        id="use-first-hint"
        label={t("set.useFirst")}
        find="find.useFirst"
        hint={t("set.useFirst.hint")}
        on={prefs().hint}
        onToggle={() => flip("hint")}
      />
      <SwitchSetting
        id="use-first-sort"
        label={t("set.useFirstSort")}
        find="find.useFirstSort"
        hint={t("set.useFirstSort.hint")}
        on={prefs().sort}
        dim={!prefs().hint}
        onToggle={() => flip("sort")}
      />
    </>
  );
}
