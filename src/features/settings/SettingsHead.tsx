import { For, Show } from "solid-js";
import { t } from "../../lib/i18n";

export type SectionLink = { id: string; title: string };

/**
 * The top of Settings, kept in view while the sections scroll: the title, the search
 * field and a link per section. While a search runs, each link shows how many rows
 * its section kept, and a section that kept none cannot be picked.
 */
export default function SettingsHead(props: {
  sections: readonly SectionLink[];
  query: string;
  onQuery: (text: string) => void;
  searching: boolean;
  count: (id: string) => number;
  active: string;
  onJump: (id: string) => void;
  headRef: (el: HTMLDivElement) => void;
  searchRef: (el: HTMLInputElement) => void;
}) {
  const current = (id: string) => props.active === id && !props.searching;
  return (
    <div class="settings-head" ref={props.headRef}>
      <div class="settings-head__top">
        <div>
          <h1 class="analytics__title">{t("nav.settings")}</h1>
          <p class="analytics__subtitle">{t("set.subtitle")}</p>
        </div>
        <label class="settings-search">
          <svg class="settings-search__icon" viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" stroke-width="1.6" />
            <path d="m10.5 10.5 3 3" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
          </svg>
          <input
            ref={props.searchRef}
            type="search"
            class="settings-search__input"
            placeholder={t("set.search")}
            aria-label={t("set.search")}
            aria-keyshortcuts="Control+F /"
            autocomplete="off"
            spellcheck={false}
            value={props.query}
            onInput={(e) => props.onQuery(e.currentTarget.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape" && props.query) {
                e.stopPropagation();
                props.onQuery("");
              }
            }}
          />
          <Show when={!props.query}>
            <span class="settings-search__key" aria-hidden="true">
              /
            </span>
          </Show>
        </label>
      </div>
      <nav class="settings-nav" aria-label={t("set.sections")}>
        <For each={props.sections}>
          {(s) => (
            <button
              type="button"
              class="settings-nav__link"
              classList={{ "is-active": current(s.id), "is-empty": props.count(s.id) === 0 }}
              aria-current={current(s.id) ? "true" : undefined}
              disabled={props.count(s.id) === 0}
              onClick={() => props.onJump(s.id)}
            >
              {s.title}
              <Show when={props.searching && props.count(s.id) > 0}>
                <span class="settings-nav__count">{props.count(s.id)}</span>
              </Show>
            </button>
          )}
        </For>
      </nav>
    </div>
  );
}
