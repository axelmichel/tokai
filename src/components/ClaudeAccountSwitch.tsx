import { For, Show } from "solid-js";
import { accountLabel } from "../lib/accounts";
import type { ProviderUsage } from "../lib/types";

/**
 * The Claude tab's account picker, shown only with two or more Claude
 * accounts (Claude Code config folders). Each keeps its own figures.
 */
export default function ClaudeAccountSwitch(props: {
  entries: ProviderUsage[];
  selected: string | undefined;
  onSelect: (id: string) => void;
}) {
  return (
    <Show when={props.entries.length > 1}>
      <div class="account-switch" role="tablist" aria-label="Claude account" data-no-drag>
        <For each={props.entries}>
          {(entry) => (
            <button
              type="button"
              role="tab"
              class={`account-switch__item${entry.id === props.selected ? " is-active" : ""}`}
              aria-selected={entry.id === props.selected}
              title={`Show the ${accountLabel(entry) || "default"} Claude account`}
              onClick={() => props.onSelect(entry.id)}
            >
              {accountLabel(entry) || "default"}
            </button>
          )}
        </For>
      </div>
    </Show>
  );
}
