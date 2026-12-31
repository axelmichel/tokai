/** The picked range's buckets, read from daily totals for 90D, 12M and 24M, and the line under a long chart. */
import { listen } from "@tauri-apps/api/event";
import { type Accessor, createEffect, createMemo, createSignal, For, on, onCleanup, Show } from "solid-js";
import { dayBuckets, deletions, type FillStep, fillText, recordStarts } from "../../lib/dailyTotals";
import { fillDailyTotals, inRange, readDailyTotals } from "../../lib/history";
import { type RangeKey, rangeOf, rangeStart } from "../../lib/historyRanges";
import { readText, t } from "../../lib/i18n";
import { dateLocale } from "../../lib/language";
import { TOOL_NAMES } from "../../lib/sessions";
import type { HourBucket, SourceId, UsageHistory } from "../../lib/types";
import { isBrowserPreview } from "../../lib/usage";
import "../../styles/long-range.css";

type ProviderSource = Exclude<SourceId, "all">;

export type LongRange = {
  /** What is still being read, while it is. */
  reading: Accessor<string | null>;
  /** A sentence per tool whose older records could not be read in full. */
  problems: Accessor<string[]>;
};

/**
 * Reads the daily totals while a long range is picked, and the tools' older
 * records the first time. `slice` is the range's buckets for the picked source;
 * `timed` is the same with hours: daily totals have none, so a long range gets
 * its last 30 days there.
 */
export function createRangeData(
  range: Accessor<RangeKey>,
  source: Accessor<SourceId>,
  history: Accessor<UsageHistory | null>,
  /** Keeps only a picked Claude account's buckets (`accountPick.ts`). */
  keep: (b: HourBucket) => boolean = () => true,
): LongRange & { slice: Accessor<HourBucket[]>; timed: Accessor<HourBucket[]> } {
  const [days, setDays] = createSignal<HourBucket[]>([]);
  const [steps, setSteps] = createSignal<FillStep[]>([]);
  const [problems, setProblems] = createSignal<string[]>([]);
  const long = createMemo(() => Boolean(rangeOf(range()).long));
  let busy = false;
  let again = false;

  const show = async () => void setDays(dayBuckets(await readDailyTotals()));

  async function load() {
    // Asked again meanwhile (a sync, a deletion): one more round when this one ends.
    if (busy) {
      again = true;
      return;
    }
    busy = true;
    try {
      // What is kept shows at once; older records fill in behind it.
      await show();
      const failed = await fillDailyTotals();
      setProblems(failed.map((p) => t("long.incomplete", { tool: TOOL_NAMES[p.source], note: readText(p.note) })));
      await show();
    } catch (err) {
      setProblems([t("long.failed", { error: String(err) })]);
    } finally {
      busy = false;
      setSteps([]);
    }
    if (again) {
      again = false;
      void load();
    }
  }

  createEffect(on([long, () => history()?.readAt, deletions], ([isLong]) => void (isLong && load())));

  if (!isBrowserPreview) {
    const stop = listen<FillStep>("daily-totals-progress", ({ payload }) => {
      setSteps((list) => [...list.filter((s) => s.source !== payload.source), payload]);
      if (long()) void show().catch(() => undefined);
    });
    onCleanup(() => void stop.then((unlisten) => unlisten()));
  }

  const recent = (key: RangeKey) => inRange(history()?.buckets ?? [], key, source()).filter(keep);
  // Finished days, plus today from the regular read.
  const slice = createMemo(() =>
    long() ? [...inRange(days(), range(), source()).filter(keep), ...recent("today")] : recent(range()),
  );
  const timed = createMemo(() => (long() ? recent("30d") : slice()));
  return { slice, timed, reading: () => fillText(steps(), TOOL_NAMES), problems };
}

/** Under a long chart: what is still being read, what failed, and where each tool's records begin. */
export function LongRangeNote(props: {
  long: LongRange;
  range: RangeKey;
  /** The chart's buckets and the tools its legend names. */
  buckets: HourBucket[];
  sources: ProviderSource[];
}) {
  const starts = createMemo(() => recordStarts(props.buckets, props.sources, rangeStart(props.range)));
  const date = (at: number) =>
    new Date(at * 1000).toLocaleDateString(dateLocale(), { month: "short", day: "numeric", year: "numeric" });
  return (
    <div class="long-note">
      <Show when={props.long.reading()}>
        {(text) => (
          <p role="status">
            <span class="analytics__spinner" aria-hidden="true" />
            {text()}
          </p>
        )}
      </Show>
      <For each={props.long.problems()}>{(problem) => <p>{problem}</p>}</For>
      <Show when={!props.long.reading() && starts().length}>
        <p title={t("long.startsHint")}>
          {t("long.starts", {
            tools: starts()
              .map((s) => `${TOOL_NAMES[s.source]} ${date(s.at)}`)
              .join(" · "),
          })}
        </p>
      </Show>
    </div>
  );
}
