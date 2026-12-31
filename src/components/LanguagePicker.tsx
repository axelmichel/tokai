import { createSignal, For, Show } from "solid-js";
import { LANGUAGES, type Language, language, offeredLanguage, setLanguage } from "../lib/language";
import { isBrowserPreview } from "../lib/usage";
import "../styles/language.css";

/** Settings → Essentials: the same choice as the panel's language button (`PanelFooter`). */
export function LanguageSelect(props: { id: string }) {
  return (
    <select
      id={props.id}
      class="theme-picker__select"
      value={language()}
      onChange={(e) => setLanguage(e.currentTarget.value as Language)}
    >
      <For each={LANGUAGES}>{(l) => <option value={l.id}>{l.name}</option>}</For>
    </select>
  );
}

const OFFER = {
  "pt-BR": { text: "Tokai também fala português.", yes: "Mudar", no: "Agora não" },
  es: { text: "Tokai también habla español.", yes: "Cambiar", no: "Ahora no" },
};

/** Once, on a computer set to a language Tokai speaks: offers it in that language. Either answer ends it. */
export function LanguageOffer() {
  // Browser preview only: `?system=pt` stands in for the computer's language.
  const system = isBrowserPreview ? new URLSearchParams(window.location.search).get("system") : null;
  const [offer, setOffer] = createSignal(system ? offeredLanguage(system, false) : offeredLanguage());
  const answer = (id: Language) => {
    setLanguage(id);
    setOffer(null);
  };
  return (
    <Show when={offer() as keyof typeof OFFER | null}>
      {(id) => (
        <div class="language-offer" lang={id()}>
          <span>{OFFER[id()].text}</span>
          <button type="button" class="is-primary" onClick={() => answer(id())}>
            {OFFER[id()].yes}
          </button>
          <button type="button" onClick={() => answer("en")}>
            {OFFER[id()].no}
          </button>
        </div>
      )}
    </Show>
  );
}
