import { createMemo, For, Show } from "solid-js";
import { projectAverage, projectWeekly, type Weekly, weeklyCurve } from "../../lib/burn";
import { andList, labelText, t } from "../../lib/i18n";
import { dateLocale } from "../../lib/language";
import { cardTitle } from "../../lib/layout";
import type { HourBucket } from "../../lib/types";
import {
  bySchedule,
  limitColor,
  limitName,
  offChartText,
  overlaps,
  scheduleTitle,
  when,
  windowMates,
} from "./liveShared";
import "../../styles/quota.css";

/** The Live view's quota chart: each limit's use across its window, even pace and projection. */

/** Most day lines the quota chart draws (a monthly plan spans a month). */
const MAX_DAYS = 31;
/** Most day labels under the quota chart; a month labels every few days. */
const MAX_DAY_LABELS = 10;

const C = { w: 640, h: 260, l: 38, r: 14, t: 22, b: 28 };

type Line = {
  weekly: Weekly;
  curve: { t: number; pct: number }[] | null;
  endAt: number | null;
  endPct: number;
  runsOutAt: number | null;
};

/** A line's place among the lines drawn on the same pixels: `at` of `size`. */
type Place = { size: number; at: number };
const placeIn = (group: number[], i: number): Place => ({ size: group.length, at: group.indexOf(i) });

/** On a shared line each limit keeps every nth dash of `dash` px, `gap` px apart. */
const stripe = (place: Place, dash: number, gap: number) =>
  place.size > 1
    ? {
        "stroke-dasharray": `${dash} ${(dash + gap) * place.size - dash}`,
        "stroke-dashoffset": `${-(dash + gap) * place.at}`,
      }
    : undefined;

/** One limit on the chart: even pace, measured curve, projection with its end tick, and the dot at now. */
function QuotaLine(props: {
  line: Line;
  color: string;
  /** Among the limits on the very same line, and among those on the same window (one even-pace line). */
  shared: Place;
  mate: Place;
  now: number;
  x: (t: number) => number;
  y: (pct: number) => number;
}) {
  const used = () => props.line.weekly.limit.usedPercent;
  const path = (points: [number, number][]) =>
    points.map(([t, pct], i) => `${i ? "L" : "M"}${props.x(t).toFixed(1)} ${props.y(pct).toFixed(1)}`).join(" ");
  // A shared end tick is cut in slices, one per limit.
  const tickY = (slice: number) => props.y(props.line.endPct) - 5 + (10 * slice) / props.shared.size;
  return (
    <g style={{ color: props.color }}>
      <path
        class="quota__even"
        style={stripe(props.mate, 10, 0)}
        d={path([
          [props.line.weekly.start, 0],
          [props.line.weekly.end, 100],
        ])}
      />
      <Show when={props.line.curve}>
        {(curve) => <path class="quota__curve" d={path(curve().map((p) => [p.t, p.pct]))} />}
      </Show>
      <Show when={props.line.endAt}>
        {(end) => (
          <>
            <path
              class="quota__projection"
              style={stripe(props.shared, 5, 4)}
              d={path([
                [props.now, used()],
                [end(), props.line.endPct],
              ])}
            />
            <line
              class="quota__end"
              x1={props.x(end())}
              x2={props.x(end())}
              y1={tickY(props.shared.at)}
              y2={tickY(props.shared.at + 1)}
            />
          </>
        )}
      </Show>
      {/* The first limit on a point keeps the dot; each next one is a ring around it. */}
      <circle
        class={`quota__dot${props.shared.at > 0 ? " quota__dot--ring" : ""}`}
        cx={props.x(props.now)}
        cy={props.y(used())}
        r={4 + 3 * props.shared.at}
      />
    </g>
  );
}

function LegendRow(props: { line: Line; color: string; sharedWith: string[] }) {
  const percent = () => props.line.weekly.limit.usedPercent;
  return (
    <li>
      <span class="quota__swatch" style={{ background: props.color }} />
      <span>
        <strong>{limitName(props.line.weekly)}</strong>{" "}
        {props.line.runsOutAt
          ? t("quota.runsOut", { percent: percent(), when: when(props.line.runsOutAt) })
          : t("quota.resets", { percent: percent(), when: when(props.line.weekly.end) })}
        <Show when={props.line.weekly.meterOnly}>
          <span class="quota__note"> · {t("quota.fromMeter")}</span>
        </Show>
        <Show when={!props.line.curve && !props.line.weekly.meterOnly}>
          <span class="quota__note"> · {t("quota.noTokens")}</span>
        </Show>
        <Show when={props.sharedWith.length}>
          <span class="quota__note quota__note--shared">
            {" "}
            · {t("quota.sameLine", { limits: andList(props.sharedWith) })}
          </span>
        </Show>
      </span>
    </li>
  );
}

type QuotaProps = { weeklies: Weekly[]; offChart: Weekly[]; buckets: HourBucket[]; now: number };

/**
 * The quota card. One tool whose limits reset on different schedules (Cursor's monthly pools and
 * Grok Bot's week) gets a small chart per schedule, side by side when there is room (#71), so a
 * week is never squeezed into a month. Anything else, All sources included, is one chart.
 */
export default function QuotaCard(props: QuotaProps & { split: boolean }) {
  const parts = createMemo(() => (props.split ? bySchedule(props.weeklies) : [props.weeklies]));
  return (
    <Show when={parts().length > 1} fallback={<WeeklyQuota {...props} />}>
      <QuotaHead split />
      <div class="quota-split">
        <For each={parts()}>
          {(part) => (
            <div class="quota-split__part">
              <WeeklyQuota
                {...props}
                weeklies={part}
                offChart={[]}
                part={{ title: scheduleTitle(part), all: props.weeklies }}
              />
            </div>
          )}
        </For>
      </div>
      <QuotaKeys weeklies={props.weeklies} curve={props.weeklies.some((w) => !w.meterOnly)} />
    </Show>
  );
}

function QuotaHead(props: { split?: boolean }) {
  return (
    <div class="live__head">
      <div>
        <h2 class="card__title">{cardTitle("weekly-quota")}</h2>
        <p class="live__sub">{t(props.split ? "quota.subSplit" : "quota.sub")}</p>
      </div>
    </div>
  );
}

/** What the even-pace line, the measured curve and the dashed projection mean, once per card. */
function QuotaKeys(props: { weeklies: Weekly[]; curve: boolean }) {
  return (
    <p class="quota__keys" aria-hidden="true">
      <span>
        <i class="quota__key quota__key--even" /> {t("quota.even")}
      </span>
      <Show when={props.curve}>
        <span>
          <i class="quota__key quota__key--curve" /> {t("quota.used")}
        </span>
      </Show>
      <span>
        <i class="quota__key quota__key--projection" />{" "}
        {props.weeklies.every((w) => w.meterOnly)
          ? t("quota.byAverage")
          : props.weeklies.some((w) => w.meterOnly)
            ? t("quota.byBoth")
            : t("quota.byDay")}
      </span>
    </p>
  );
}

/**
 * One quota chart. As one `part` of a split card it draws only its own limits, under the
 * schedule's name, with colors taken from the whole tool so each limit keeps its color.
 */
function WeeklyQuota(props: QuotaProps & { part?: { title: string; all: Weekly[] } }) {
  const colorOf = (i: number) => {
    const all = props.part?.all ?? props.weeklies;
    return limitColor(all, Math.max(0, all.indexOf(props.weeklies[i])));
  };
  const lines = createMemo<Line[]>(() =>
    props.weeklies.map((weekly) => {
      // Meter-only limits (Cursor's pools) share one token record: no curve, the meter's average.
      const projection = weekly.meterOnly
        ? projectAverage(weekly.limit, props.now)
        : projectWeekly(props.buckets, weekly, props.now);
      return {
        weekly,
        curve: weekly.meterOnly ? null : weeklyCurve(props.buckets, weekly, props.now),
        endAt: projection?.endAt ?? null,
        endPct: projection?.endPct ?? weekly.limit.usedPercent,
        runsOutAt: projection?.runsOutAt ?? null,
      };
    }),
  );
  // Limits drawn on the same pixels (two Cursor pools at 2%): striped in each color, and named in the legend.
  const groups = createMemo(() => overlaps(lines()));
  const mates = createMemo(() => windowMates(lines()));
  /** "Other models" beside a line of the same tool, "Codex" beside another tool's. */
  const sharedWith = (i: number) =>
    groups()
      [i].filter((j) => j !== i)
      .map((j) => {
        const [mine, other] = [lines()[i].weekly, lines()[j].weekly];
        return mine.source === other.source ? labelText(other.limit.label) : limitName(other);
      });
  const span = createMemo(() => ({
    from: Math.min(...props.weeklies.map((w) => w.start)),
    to: Math.max(...props.weeklies.map((w) => w.end)),
  }));
  const x = (t: number) => C.l + ((t - span().from) / (span().to - span().from)) * (C.w - C.l - C.r);
  const y = (pct: number) => C.t + (1 - Math.min(100, Math.max(0, pct)) / 100) * (C.h - C.t - C.b);
  const days = createMemo(() => {
    const out: number[] = [];
    const d = new Date(span().from * 1000);
    d.setHours(24, 0, 0, 0);
    // A weekly chart spans about a week; the cap keeps a bad reset time
    // (milliseconds, or a stale window) from building a huge grid.
    for (; d.getTime() / 1000 < span().to && out.length < MAX_DAYS; d.setDate(d.getDate() + 1)) {
      out.push(d.getTime() / 1000);
    }
    return out;
  });
  const labelEvery = () => Math.ceil(days().length / MAX_DAY_LABELS);
  /** "Now" is centered on its line, but kept inside the chart when the line is near an edge. */
  const nowAnchor = () => (x(props.now) > C.w - C.r - 14 ? "end" : x(props.now) < C.l + 14 ? "start" : "middle");
  const dayLabel = (day: number) =>
    new Date(day * 1000).toLocaleDateString(dateLocale(), { weekday: "short", day: "numeric" });

  return (
    <>
      <Show when={props.part} fallback={<QuotaHead />}>
        {(part) => <h3 class="quota__part-title">{part().title}</h3>}
      </Show>
      <Show when={props.weeklies.length} fallback={<p class="chart-empty">{t("quota.none")}</p>}>
        <svg class="quota" viewBox={`0 0 ${C.w} ${C.h}`} role="img" aria-label={t("quota.chart")}>
          <For each={[0, 25, 50, 75, 100]}>
            {(g) => (
              <>
                <line class="quota__grid" x1={C.l} x2={C.w - C.r} y1={y(g)} y2={y(g)} />
                <text class="quota__tick" x={C.l - 6} y={y(g) + 3.5} text-anchor="end">
                  {g}%
                </text>
              </>
            )}
          </For>
          <For each={days()}>
            {(day, i) => (
              <>
                <line class="quota__day" x1={x(day)} x2={x(day)} y1={C.t} y2={C.h - C.b} />
                <Show when={i() % labelEvery() === 0}>
                  <text class="quota__tick" x={x(day)} y={C.h - 9} text-anchor="middle">
                    {dayLabel(day)}
                  </text>
                </Show>
              </>
            )}
          </For>
          <line class="quota__now" x1={x(props.now)} x2={x(props.now)} y1={C.t} y2={C.h - C.b} />
          <text class="quota__now-label" x={x(props.now)} y={C.t - 7} text-anchor={nowAnchor()}>
            {t("quota.now")}
          </text>
          <For each={lines()}>
            {(line, i) => (
              <QuotaLine
                line={line}
                color={colorOf(i())}
                shared={placeIn(groups()[i()], i())}
                mate={placeIn(mates()[i()], i())}
                now={props.now}
                x={x}
                y={y}
              />
            )}
          </For>
        </svg>
        <ul class="quota__legend">
          <For each={lines()}>
            {(line, i) => <LegendRow line={line} color={colorOf(i())} sharedWith={sharedWith(i())} />}
          </For>
        </ul>
        <Show when={props.offChart.length}>
          <p class="quota__off">{t("quota.offChart", { limits: offChartText(props.offChart) })}</p>
        </Show>
        <Show when={!props.part}>
          <QuotaKeys weeklies={props.weeklies} curve={lines().some((l) => l.curve)} />
        </Show>
      </Show>
    </>
  );
}
