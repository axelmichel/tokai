import { createSignal, Show } from "solid-js";
import { deleteDailyTotals } from "../../lib/dailyTotals";
import { type TextKey, t, tAround } from "../../lib/i18n";
import { isBrowserPreview } from "../../lib/usage";
import { Setting, SettingsSection } from "./Setting";

function cacheFolder(): string {
  const ua = navigator.userAgent;
  if (/Mac/i.test(ua)) return "~/Library/Caches/tokai";
  if (/Win/i.test(ua)) return "%LOCALAPPDATA%\\tokai";
  return "~/.cache/tokai";
}

function savedFile(name: string): string {
  const ua = navigator.userAgent;
  if (/Mac/i.test(ua)) return `~/Library/Application Support/tokai/${name}`;
  if (/Win/i.test(ua)) return `%APPDATA%\\tokai\\${name}`;
  return `~/.config/tokai/${name}`;
}

/** Deletes the daily totals and past resets, on a second click: neither can be read again in full. */
function SavedHistory() {
  const [asking, setAsking] = createSignal(false);
  const [note, setNote] = createSignal("");

  async function remove() {
    setAsking(false);
    try {
      await deleteDailyTotals();
      setNote(t("data.history.deleted"));
    } catch (err) {
      setNote(t("set.deleteFailed", { error: String(err) }));
    }
  }

  return (
    <Setting label={t("data.history")} find="find.history" live hint={note() || t("data.history.hint")}>
      <Show
        when={asking()}
        fallback={
          <button type="button" class="analytics__back" disabled={isBrowserPreview} onClick={() => setAsking(true)}>
            {t("data.delete")}
          </button>
        }
      >
        <button type="button" class="analytics__back" onClick={() => setAsking(false)}>
          {t("data.keep")}
        </button>
        <button type="button" class="analytics__back" onClick={() => void remove()}>
          {t("data.deleteForGood")}
        </button>
      </Show>
    </Setting>
  );
}

/** A fact that names a file or folder. */
function Fact(props: { text: TextKey; value: string; path: string }) {
  return (
    <li>
      {tAround(props.text, props.value)[0]}
      <code>{props.path}</code>
      {tAround(props.text, props.value)[1]}
    </li>
  );
}

/** Settings → Your data: what Tokai reads, what it sends where, and what it keeps. */
export default function DataSection() {
  return (
    <SettingsSection id="data" title={t("set.title.data")} find="find.data">
      <Setting label={t("data.facts")} find="find.facts" stack>
        <ul class="settings-facts">
          <li>{t("data.fact.signIns")}</li>
          <li>{t("data.fact.logs")}</li>
          <Fact text="data.fact.cache" value="folder" path={cacheFolder()} />
          <Fact text="data.fact.daily" value="file" path={savedFile("daily-totals.json")} />
          <Fact text="data.fact.resets" value="file" path={savedFile("limit-resets.json")} />
        </ul>
      </Setting>
      <SavedHistory />
    </SettingsSection>
  );
}
