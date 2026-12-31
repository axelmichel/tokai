import { createResource, createSignal, Show } from "solid-js";
import { consoleKeyHint, removeConsoleKey, saveConsoleKey } from "../../lib/consoleKey";
import { t, tAround, toldText } from "../../lib/i18n";
import { isBrowserPreview } from "../../lib/usage";
import { Setting, SettingsSection } from "./Setting";

/**
 * Settings → Claude Console spend: paste or remove the Admin key that lets the
 * Claude card's API row show this month's Console spend. The key never comes
 * back to the page; only its last four characters do.
 */
export default function ConsoleSpendSection() {
  const [loaded] = createResource(consoleKeyHint);
  const [hint, setHint] = createSignal<string | null | undefined>(undefined);
  const [draft, setDraft] = createSignal("");
  const [note, setNote] = createSignal("");
  const saved = () => (hint() === undefined ? (loaded() ?? null) : hint());

  async function save() {
    try {
      setHint(await saveConsoleKey(draft()));
      setDraft("");
      setNote(t("console.saved"));
    } catch (err) {
      setNote(t("set.saveFailed", { error: toldText(String(err)) }));
    }
  }

  async function remove() {
    try {
      await removeConsoleKey();
      setHint(null);
      setNote(t("console.removed"));
    } catch (err) {
      setNote(t("set.removeFailed", { error: String(err) }));
    }
  }

  return (
    <SettingsSection
      id="console"
      title={t("console.title")}
      find="find.console"
      intro={
        <>
          {tAround("console.intro", "scope")[0]}
          <code>read:analytics</code>
          {tAround("console.intro", "scope")[1]}
        </>
      }
    >
      <Show
        when={saved()}
        fallback={
          <Setting
            label={t("console.key")}
            labelFor="console-admin-key"
            live
            hint={note() || t(isBrowserPreview ? "console.needsApp" : "console.notSet")}
          >
            <input
              id="console-admin-key"
              class="theme-picker__select setting__input"
              type="password"
              autocomplete="off"
              spellcheck={false}
              placeholder="sk-ant-admin…"
              value={draft()}
              onInput={(e) => setDraft(e.currentTarget.value)}
            />
            <button
              type="button"
              class="analytics__back"
              disabled={!draft().trim() || isBrowserPreview}
              onClick={() => void save()}
            >
              {t("set.save")}
            </button>
          </Setting>
        }
      >
        {(h) => (
          <Setting label={t("console.key")} live hint={note() || t("console.ending", { end: h() })}>
            <button type="button" class="analytics__back" onClick={() => void remove()}>
              {t("set.remove")}
            </button>
          </Setting>
        )}
      </Show>
    </SettingsSection>
  );
}
