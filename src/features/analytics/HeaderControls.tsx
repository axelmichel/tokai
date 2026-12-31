/** The Analytics header's sync status, range picker and layout edit controls. */
import { For } from "solid-js";
import { LayoutIcon } from "../../components/icons";
import { ageText, sourceNotes } from "../../lib/history";
import { RANGES, type RangeKey } from "../../lib/historyRanges";
import { t } from "../../lib/i18n";
import { TOOL_NAMES } from "../../lib/sessions";
import type { UsageHistory } from "../../lib/types";

/** How old the token figures are, and what the last read could not get. */
export function SyncStatus(props: { history: UsageHistory; reading: boolean; error: string | null; now: number }) {
  const text = () => {
    const age = ageText(props.history.readAt, props.now);
    if (props.reading) return t("analytics.loadingLast", { age });
    if (props.error) return t("analytics.syncFailed", { age });
    return t("analytics.updated", { age }) + sourceNotes(props.history.sources, TOOL_NAMES, props.now);
  };
  return (
    <span
      class="sync-status"
      role="status"
      title={props.error ? t("analytics.syncFailedHint", { error: props.error }) : undefined}
    >
      {text()}
    </span>
  );
}

export function RangePicker(props: { range: RangeKey; onRange: (range: RangeKey) => void }) {
  return (
    // biome-ignore lint/a11y/useSemanticElements: moved from AnalyticsView as is; a fieldset brings its own border and padding
    <div class="range" role="group" aria-label={t("range.label")}>
      <For each={RANGES}>
        {(item) => (
          <button
            class={`range__btn${props.range === item.id ? " is-active" : ""}`}
            type="button"
            aria-pressed={props.range === item.id}
            title={t(`range.hint.${item.id}`)}
            onClick={() => props.onRange(item.id)}
          >
            {t(`range.short.${item.id}`)}
          </button>
        )}
      </For>
    </div>
  );
}

/** Shown in layout edit mode, above the cards. */
export function LayoutBar(props: { onReset: () => void; onDone: () => void }) {
  return (
    <div class="layout-bar" role="status">
      <span>{t("layout.help")}</span>
      <button type="button" class="layout-bar__btn" onClick={props.onReset}>
        {t("layout.reset")}
      </button>
      <button type="button" class="layout-bar__btn is-primary" onClick={props.onDone}>
        {t("layout.done")}
      </button>
    </div>
  );
}

/** The icon that turns layout edit mode on and off. */
export function EditLayoutButton(props: { editing: boolean; onToggle: () => void }) {
  return (
    <button
      class={`sync-btn layout-btn${props.editing ? " is-active" : ""}`}
      type="button"
      aria-pressed={props.editing}
      aria-label={t("layout.edit")}
      onClick={props.onToggle}
      title={t(props.editing ? "layout.doneHint" : "layout.editHint")}
    >
      <LayoutIcon />
    </button>
  );
}
