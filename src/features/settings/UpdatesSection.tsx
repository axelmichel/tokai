import { createResource, Match, Switch } from "solid-js";
import { t, toldText } from "../../lib/i18n";
import { openUpdate, openWhatsNew } from "../../lib/takeover";
import { autoCheck, checkForUpdate, installKind, setAutoCheck, updateBusy, updateState } from "../../lib/updates";
import { Setting, SettingsSection, SwitchSetting } from "./Setting";

/** When the last check said there was nothing newer, in words. */
function checkedAgo(at: number): string {
  const minutes = Math.round((Date.now() - at) / 60_000);
  if (minutes < 1) return t("ago.justNow");
  if (minutes < 60) return t("ago.time", { time: `${minutes} min` });
  return t("ago.time", { time: `${Math.round(minutes / 60)} h` });
}

/** Settings → Updates: the version, a check by hand, automatic checks, and What's new. */
export default function UpdatesSection() {
  const [kind] = createResource(installKind);
  const status = () => {
    const s = updateState();
    switch (s.phase) {
      case "checking":
        return t("update.checkingGitHub");
      case "current":
        return t("update.currentChecked", { age: checkedAgo(s.checkedAt) });
      case "failed":
        return s.update ? t("update.notInstalled", { version: s.update.version }) : t("update.lastFailed");
      case "idle":
        return t(autoCheck() ? "update.soon" : "update.notChecked");
      default:
        return t("update.available", { version: s.update.version });
    }
  };

  return (
    <SettingsSection id="updates" title={t("set.title.updates")} find="find.updates">
      <Setting
        label={`Tokai ${__APP_VERSION__}`}
        find="find.version"
        live
        hint={`${status()}${kind() && !kind()?.canInstall ? ` ${toldText(kind()?.note ?? "")}` : ""}`}
      >
        <Switch
          fallback={
            <button
              type="button"
              class="analytics__back"
              disabled={updateState().phase === "checking"}
              onClick={() => void checkForUpdate(true)}
            >
              {t("update.checkNow")}
            </button>
          }
        >
          <Match when={"update" in updateState() || updateBusy()}>
            <button type="button" class="analytics__back" onClick={openUpdate}>
              {t("update.open")}
            </button>
          </Match>
        </Switch>
      </Setting>
      <SwitchSetting
        id="auto-update-label"
        label={t("update.auto")}
        find="find.autoUpdate"
        hint={t("update.auto.hint")}
        on={autoCheck()}
        onToggle={() => setAutoCheck(!autoCheck())}
      />
      <Setting label={t("whatsNew.name")} find="find.whatsNew" hint={t("update.tour.hint")}>
        <button type="button" class="analytics__back" onClick={openWhatsNew}>
          {t("update.tour.show")}
        </button>
      </Setting>
    </SettingsSection>
  );
}
