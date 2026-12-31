import { Show } from "solid-js";
import { t } from "../../lib/i18n";
import { openUpdate, openWhatsNew } from "../../lib/takeover";
import { waitingUpdate } from "../../lib/updates";
import "../../styles/updates.css";

/**
 * The running version beside the tokai name. It opens What's new for this
 * version; while a newer one waits on GitHub it turns into the update pill.
 */
export default function VersionChip() {
  return (
    <Show
      when={waitingUpdate()}
      fallback={
        <button
          type="button"
          class="app-version app-version--button"
          title={t("version.whatsNew", { version: __APP_VERSION__ })}
          onClick={openWhatsNew}
        >
          v{__APP_VERSION__}
        </button>
      }
    >
      {(update) => (
        <button
          type="button"
          class="app-update"
          title={t("version.available", { version: update().version, current: update().current })}
          onClick={openUpdate}
        >
          <span class="app-update__ping" aria-hidden="true" />
          {t("version.update", { version: update().version })}
        </button>
      )}
    </Show>
  );
}
