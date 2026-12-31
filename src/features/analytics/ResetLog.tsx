import { createEffect, createSignal, For, on, onCleanup, Show } from "solid-js";
import { ModelMark } from "../../components/icons";
import { deletions } from "../../lib/dailyTotals";
import { readResetLog, SOURCE_ORDER } from "../../lib/history";
import { labelText, t } from "../../lib/i18n";
import { cardTitle } from "../../lib/layout";
import { resetTime } from "../../lib/resetClock";
import { firstReset, type ResetSeries, resetSeries, slotTitle } from "../../lib/resetLog";
import { TOOL_NAMES } from "../../lib/sessions";
import type { ProviderUsage, ResetWindow, SourceId } from "../../lib/types";
import "../../styles/reset-log.css";

/** What each limit had left at its last resets: a small chart per limit, never one total across them. */
export default function ResetLog(props: { providers: ProviderUsage[]; source: SourceId; now: number }) {
  const [log, setLog] = createSignal<ResetWindow[] | null>(null);
  const [error, setError] = createSignal("");
  let gone = false;
  onCleanup(() => (gone = true));

  async function load() {
    try {
      const windows = await readResetLog();
      if (gone) return;
      setLog(windows);
      setError("");
    } catch (err) {
      if (!gone) setError(String(err));
    }
  }
  // A refresh may have closed a window.
  createEffect(on([() => props.providers, deletions], () => void load()));

  const rows = () => resetSeries(log() ?? [], props.source, SOURCE_ORDER, props.now / 1000);
  const next = () => firstReset(props.providers, props.now / 1000);

  return (
    <section class="card">
      <h2 class="card__title">{cardTitle("reset-log")}</h2>
      <Show when={error()}>
        <p class="reset-log__note">{t("resetLog.error", { error: error() })}</p>
      </Show>
      <Show when={log() && !error() && !rows().length}>
        <p class="reset-log__note">
          {t("resetLog.empty")}
          <Show when={next()}>
            {(first) =>
              ` ${t("resetLog.first", {
                tool: TOOL_NAMES[first().source],
                limit: labelText(first().label),
                when: resetTime(first().at, props.now / 1000),
              })}`
            }
          </Show>
        </p>
      </Show>
      <div class="reset-log">
        <For each={rows()}>{(row) => <LimitResets row={row} now={props.now / 1000} />}</For>
      </div>
    </section>
  );
}

function summary(row: ResetSeries): string {
  if (row.average === null) return t("resetLog.noneClose");
  return row.read === 1 ? t("resetLog.last") : t("resetLog.average", { count: row.read });
}

function LimitResets(props: { row: ResetSeries; now: number }) {
  return (
    <div class="reset-log__limit">
      <div class="reset-log__head">
        <ModelMark source={props.row.source} />
        <span class="limit__label">{labelText(props.row.label)}</span>
      </div>
      <div class="reset-log__stat">
        <Show when={props.row.average !== null}>
          <strong>{props.row.average}%</strong>
        </Show>
        <span>{summary(props.row)}</span>
      </div>
      <ul
        class="reset-log__cols"
        aria-label={t("resetLog.chart", { tool: TOOL_NAMES[props.row.source], limit: labelText(props.row.label) })}
      >
        <For each={props.row.slots}>
          {(slot) => (
            <li class={`reset-log__col is-${slot.kind}`} data-tip={slotTitle(slot, props.now)}>
              <Show when={slot.kind !== "unknown" && slot.left > 0 && slot}>
                {(read) => <span class={`series-${props.row.source}`} style={{ height: `${read().left}%` }} />}
              </Show>
              <span class="reset-log__text">{slotTitle(slot, props.now)}</span>
            </li>
          )}
        </For>
      </ul>
    </div>
  );
}
