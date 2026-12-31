import { For, Show } from "solid-js";
import { detailText, labelText } from "../lib/i18n";
import type { SourceId, UsageLimit } from "../lib/types";
import { ModelMark } from "./icons";
import { MeterBar } from "./ProgressBar";

export type MeterRow = {
  id: string;
  label: string;
  usedPercent: number | null;
  detail: string | null;
  source: Exclude<SourceId, "all">;
  /** A count or balance with no cap: shown as a value, never a bar. */
  info?: boolean;
  /** First row of the bottom section: drawn with a divider above. */
  separator?: boolean;
  /** The limit behind the row: its bar gets the even-pace mark. */
  limit?: UsageLimit;
  /** On hover: when it resets or expires, on the clock. */
  title?: string;
};

/** A tool tab's rows under its ring: a bar per limit, then values. */
export default function MeterRows(props: { rows: MeterRow[] }) {
  return (
    <div class="panel__models" data-no-drag>
      <For each={props.rows}>
        {(row) => (
          <div
            class={`model-row model-row--meter${row.info ? " model-row--info" : ""}${row.separator ? " model-row--separated" : ""}`}
            data-tip={row.title}
          >
            <ModelMark source={row.source} />
            <Show
              when={!row.info}
              fallback={
                <>
                  <span class="model-row__name">{labelText(row.label)}</span>
                  <span class="model-row__value">{row.detail}</span>
                </>
              }
            >
              <div class="model-row__copy">
                <span class="model-row__name">{labelText(row.label)}</span>
                <Show when={row.detail}>
                  <span class="model-row__detail">{detailText(row.detail ?? "")}</span>
                </Show>
              </div>
              <MeterBar usedPercent={row.usedPercent} limit={row.limit} />
              <span class="model-row__pct">{row.usedPercent == null ? "–" : `${row.usedPercent}%`}</span>
            </Show>
          </div>
        )}
      </For>
    </div>
  );
}
