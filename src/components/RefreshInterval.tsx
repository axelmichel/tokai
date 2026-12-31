import { For } from "solid-js";
import { t } from "../lib/i18n";

export type RefreshOption = { ms: number; label: string };

/** The panel header's "5m": how often usage is read. */
export default function RefreshInterval(props: {
  ms: number;
  options: readonly RefreshOption[];
  onChange: (ms: number) => void;
}) {
  return (
    <label class="panel__interval" title={t("panel.refreshHint")}>
      <span class="sr-only">{t("panel.refreshEvery")}</span>
      <select
        class="panel__interval-select"
        aria-label={t("panel.refreshEvery")}
        value={String(props.ms)}
        onChange={(event) => props.onChange(Number(event.currentTarget.value))}
      >
        <For each={props.options}>{(option) => <option value={option.ms}>{option.label}</option>}</For>
      </select>
    </label>
  );
}
