import { createSignal, For, Show } from "solid-js";
import { ShareIcon } from "../../components/icons";
import { createCopy } from "../../lib/fixPrompts";
import { t } from "../../lib/i18n";
import { shareItems } from "../../lib/share";

/**
 * The foot of the Analytics sidebar (issue 148): Share Tokai opens three copy buttons in place
 * (install link, chat message, agent prompt). Each says "Copied" for a moment. Copying keeps the
 * drawer open, so a second item can be copied too.
 */
export default function ShareTokai() {
  const [open, setOpen] = createSignal(false);
  const { copied, copy } = createCopy();
  return (
    <div class="side__share">
      <button
        class="side__btn"
        type="button"
        aria-expanded={open()}
        aria-controls="side-share-items"
        onClick={() => setOpen(!open())}
      >
        <ShareIcon />
        {t("share.title")}
      </button>
      <Show when={open()}>
        <div id="side-share-items" class="side__share-items">
          <For each={shareItems()}>
            {(item) => (
              <button
                class="side__btn side__share-item"
                type="button"
                title={item.hint}
                onClick={() => void copy(item.key, item.text)}
              >
                {copied(item.key) ? t("share.copied") : item.label}
              </button>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
