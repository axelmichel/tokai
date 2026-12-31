import { createSignal, For, type JSX, onCleanup, Show } from "solid-js";
import { createCopy } from "../lib/fixPrompts";
import { t } from "../lib/i18n";
import { LANGUAGES, language, setLanguage } from "../lib/language";
import { shareItems } from "../lib/share";
import "../styles/share.css";
import { ExternalIcon, ShareIcon } from "./icons";

/** The quick panel's last row: Open Analytics, the language (issue 169) and a share button (issue 148). */
export default function PanelFooter(props: { onOpenAnalytics: () => void }) {
  const { copied, copy } = createCopy();
  return (
    <footer class="panel__footer">
      <button class="panel__analytics" type="button" onClick={props.onOpenAnalytics}>
        <span>{t("panel.openAnalytics")}</span>
        <ExternalIcon />
      </button>
      <FooterMenu label={t("language.title")} face={LANGUAGES.find((l) => l.id === language())?.short}>
        {(close) => (
          <For each={LANGUAGES}>
            {(l) => (
              <button
                type="button"
                role="menuitemradio"
                aria-checked={language() === l.id}
                lang={l.id}
                onClick={() => {
                  setLanguage(l.id);
                  close();
                }}
              >
                {l.name}
              </button>
            )}
          </For>
        )}
      </FooterMenu>
      {/* The same three copies as Analytics' Share Tokai. */}
      <FooterMenu label={t("share.title")} face={<ShareIcon />}>
        {() => (
          <For each={shareItems()}>
            {(item) => (
              <button type="button" role="menuitem" title={item.hint} onClick={() => void copy(item.key, item.text)}>
                {copied(item.key) ? t("share.copied") : item.label}
              </button>
            )}
          </For>
        )}
      </FooterMenu>
    </footer>
  );
}

/**
 * A small button whose menu opens above the row, over the cards, so the panel keeps its size.
 * Escape or a click outside closes it. The chosen item, else the first, has the focus.
 */
function FooterMenu(props: { label: string; face: JSX.Element; children: (close: () => void) => JSX.Element }) {
  const [open, setOpen] = createSignal(false);
  let box: HTMLDivElement | undefined;
  let toggle: HTMLButtonElement | undefined;
  const close = () => {
    setOpen(false);
    toggle?.focus();
  };
  const onPointer = (event: PointerEvent) => {
    if (open() && box && !box.contains(event.target as Node)) setOpen(false);
  };
  const onKey = (event: KeyboardEvent) => {
    if (open() && event.key === "Escape") close();
  };
  document.addEventListener("pointerdown", onPointer);
  document.addEventListener("keydown", onKey);
  onCleanup(() => {
    document.removeEventListener("pointerdown", onPointer);
    document.removeEventListener("keydown", onKey);
  });
  const focusItem = (menu: HTMLElement) =>
    queueMicrotask(() =>
      (menu.querySelector<HTMLElement>('[aria-checked="true"]') ?? menu.querySelector("button"))?.focus(),
    );
  return (
    <div class="panel__menu" ref={box}>
      <button
        ref={toggle}
        class="panel__share"
        type="button"
        aria-label={props.label}
        title={props.label}
        aria-haspopup="menu"
        aria-expanded={open()}
        onClick={() => setOpen(!open())}
      >
        {props.face}
      </button>
      <Show when={open()}>
        <div class="panel__share-menu" role="menu" aria-label={props.label} ref={focusItem}>
          {props.children(close)}
        </div>
      </Show>
    </div>
  );
}
