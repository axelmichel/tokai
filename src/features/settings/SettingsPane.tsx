import { type Accessor, createMemo, createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { t } from "../../lib/i18n";
import type { Layout } from "../../lib/layout";
import type { Appearance } from "../../lib/theme";
import AppearanceSection from "./AppearanceSection";
import ClaudeAccountsSection from "./ClaudeAccountsSection";
import ConsoleSpendSection from "./ConsoleSpendSection";
import DataSection from "./DataSection";
import EssentialsSection from "./EssentialsSection";
import LayoutSection from "./LayoutSection";
import NotificationsSection from "./NotificationsSection";
import { CountsContext, QueryContext } from "./Setting";
import SettingsHead from "./SettingsHead";
import { queryWords } from "./search";
import TrayRingsSection from "./TrayRingsSection";
import { reloadTraySettings } from "./trayStore";
import UpdatesSection from "./UpdatesSection";
import "../../styles/settings.css";

type RefreshOption = { ms: number; label: string };

/** The sections in the order they show, most-used first: the links at the top follow it. */
const SECTIONS = [
  "essentials",
  "notifications",
  "appearance",
  "rings",
  "layout",
  "accounts",
  "console",
  "updates",
  "data",
] as const;

/** A key typed into a field is the field's, not a shortcut. */
const typing = (target: EventTarget | null) =>
  target instanceof HTMLElement && (target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName));

/**
 * Analytics → Settings. A search field and a link per section stay at the top; the
 * sections follow, the ones most people change first. A search keeps the rows whose
 * name, description, synonyms or section match every word, and the links show how
 * many each section kept. Ctrl+F (⌘F) or / jumps to the search; Escape clears it.
 */
export default function SettingsPane(props: {
  themeId: string;
  onThemeChange: (themeId: string) => void;
  appearance: Appearance;
  onAppearanceChange: (next: Appearance) => void;
  refreshMs: number;
  refreshOptions: readonly RefreshOption[];
  onRefreshInterval: (ms: number) => void;
  layout: Layout;
  onLayoutChange: (next: Layout) => void;
}) {
  const [query, setQuery] = createSignal("");
  const words = createMemo(() => queryWords(query()));
  const [counts, setCounts] = createSignal<Record<string, Accessor<number>>>({});
  const count = (id: string) => counts()[id]?.() ?? 0;
  const total = () => SECTIONS.reduce((n, id) => n + count(id), 0);
  const [active, setActive] = createSignal<string>(SECTIONS[0]);
  let pane: HTMLDivElement | undefined;
  let head: HTMLDivElement | undefined;
  let search: HTMLInputElement | undefined;

  const scroller = () => pane?.closest(".analytics__main") as HTMLElement | null;

  /** The section whose top has passed under the bar, or the last one at the very bottom. */
  function spy() {
    const box = scroller();
    if (!box || !head) return;
    const line = box.getBoundingClientRect().top + head.offsetHeight + 24;
    const shown = SECTIONS.filter((id) => count(id) > 0);
    const atEnd = box.scrollTop + box.clientHeight >= box.scrollHeight - 4;
    let current: string = shown[0] ?? SECTIONS[0];
    for (const id of shown) {
      const el = document.getElementById(`settings-${id}`);
      if (el && el.getBoundingClientRect().top <= line) current = id;
    }
    setActive(atEnd && shown.length ? shown[shown.length - 1] : current);
  }

  function jump(id: string) {
    document.getElementById(`settings-${id}`)?.scrollIntoView({ block: "start", behavior: "smooth" });
    setActive(id);
  }

  function find(text: string) {
    setQuery(text);
    const box = scroller();
    if (box) box.scrollTop = 0;
  }

  onMount(() => {
    reloadTraySettings();
    const box = scroller();
    box?.addEventListener("scroll", spy, { passive: true });
    const onKey = (e: KeyboardEvent) => {
      const findKey = (e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "f";
      if (findKey || (e.key === "/" && !typing(e.target))) {
        e.preventDefault();
        search?.focus();
        search?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    onCleanup(() => {
      box?.removeEventListener("scroll", spy);
      window.removeEventListener("keydown", onKey);
    });
  });

  return (
    <QueryContext.Provider value={words}>
      <CountsContext.Provider value={(id, n) => setCounts((all) => ({ ...all, [id]: n }))}>
        <div class="settings-pane" ref={pane}>
          <SettingsHead
            sections={SECTIONS.map((id) => ({ id, title: t(`set.title.${id}`) }))}
            query={query()}
            onQuery={find}
            searching={words().length > 0}
            count={count}
            active={active()}
            onJump={jump}
            headRef={(el) => {
              head = el;
            }}
            searchRef={(el) => {
              search = el;
            }}
          />

          <Show when={words().length > 0 && total() === 0}>
            <div class="card settings-empty" role="status">
              <p>{t("set.noMatch", { query: query().trim() })}</p>
              <p class="setting__hint">
                {t("set.try")}{" "}
                <For each={[t("set.try.tray"), t("set.try.alerts"), t("set.try.theme")]}>
                  {(word) => (
                    <button type="button" class="settings-empty__try" onClick={() => find(word)}>
                      {word}
                    </button>
                  )}
                </For>
                .
              </p>
            </div>
          </Show>

          <EssentialsSection
            refreshMs={props.refreshMs}
            refreshOptions={props.refreshOptions}
            onRefreshInterval={props.onRefreshInterval}
          />
          <NotificationsSection />
          <AppearanceSection
            themeId={props.themeId}
            onThemeChange={props.onThemeChange}
            appearance={props.appearance}
            onAppearanceChange={props.onAppearanceChange}
          />
          <TrayRingsSection />
          <LayoutSection layout={props.layout} onLayoutChange={props.onLayoutChange} />
          <ClaudeAccountsSection />
          <ConsoleSpendSection />
          <UpdatesSection />
          <DataSection />
        </div>
      </CountsContext.Provider>
    </QueryContext.Provider>
  );
}
