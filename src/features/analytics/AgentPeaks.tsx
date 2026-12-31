import { createMemo, For, Show } from "solid-js";
import { HISTORY_DAYS } from "../../lib/history";
import { t, tAround } from "../../lib/i18n";
import { dailyPeaks } from "../../lib/insights";
import { dateLocale } from "../../lib/language";
import { cardTitle } from "../../lib/layout";
import type { ActivitySlot } from "../../lib/types";

const C = { w: 640, h: 180, l: 30, r: 14, t: 12, b: 26 };
const DAY = 86_400;

/**
 * The most Claude Code and Codex sessions running at the same time on each
 * day (a session counts for 30 minutes after each turn), and the highest
 * peak of the last 30 days. Ported from Token Furnace PRD-028.
 */
export default function AgentPeaks(props: { activity: ActivitySlot[]; now: number }) {
  const peaks = createMemo(() => dailyPeaks(props.activity, props.now - (HISTORY_DAYS - 1) * DAY, props.now));
  const max = () => Math.max(4, ...peaks().days.map((d) => d.peak));
  const step = () => (C.w - C.l - C.r) / Math.max(peaks().days.length - 1, 1);
  const x = (i: number) => C.l + i * step();
  /** Today's date ends at the chart's edge: centered on its dot, "24 de dez." was cut off. */
  const last = (i: number) => i === peaks().days.length - 1;
  const y = (n: number) => C.t + (1 - n / max()) * (C.h - C.t - C.b);
  const ticks = () => [0, Math.round(max() / 2), max()];
  const path = () =>
    peaks()
      .days.map((d, i) => `${i ? "L" : "M"}${x(i).toFixed(1)} ${y(d.peak).toFixed(1)}`)
      .join(" ");
  const label = (at: number, opts: Intl.DateTimeFormatOptions) =>
    new Date(at * 1000).toLocaleString(dateLocale(), opts);

  return (
    <>
      <div class="live__head">
        <div>
          <h2 class="card__title">{cardTitle("agent-peaks")}</h2>
          <p class="live__sub">{t("peaks.sub", { count: HISTORY_DAYS })}</p>
        </div>
        <Show when={peaks().top}>
          {(top) => (
            <p class="peaks__top">
              {tAround("peaks.top", "count")[0]}
              <strong>{top().sessions}</strong>
              {tAround("peaks.top", "count")[1]} ·{" "}
              {label(top().slot, {
                weekday: "short",
                day: "numeric",
                month: "short",
                hour: "2-digit",
                minute: "2-digit",
              })}
            </p>
          )}
        </Show>
      </div>
      <Show when={peaks().top} fallback={<p class="chart-empty">{t("peaks.none")}</p>}>
        <svg
          class="quota"
          viewBox={`0 0 ${C.w} ${C.h}`}
          role="img"
          aria-label={t("peaks.chart", { count: peaks().top?.sessions ?? 0 })}
        >
          <For each={ticks()}>
            {(n) => (
              <>
                <line class="quota__grid" x1={C.l} x2={C.w - C.r} y1={y(n)} y2={y(n)} />
                <text class="quota__tick" x={C.l - 6} y={y(n) + 3.5} text-anchor="end">
                  {n}
                </text>
              </>
            )}
          </For>
          <For each={peaks().days}>
            {(d, i) => (
              <>
                <Show when={i() % 7 === (peaks().days.length - 1) % 7}>
                  <text
                    class="quota__tick"
                    x={last(i()) ? C.w : x(i())}
                    y={C.h - 8}
                    text-anchor={last(i()) ? "end" : "middle"}
                  >
                    {label(d.day, { day: "numeric", month: "short" })}
                  </text>
                </Show>
                <circle class="peaks__dot" cx={x(i())} cy={y(d.peak)} r="2.5">
                  <title>
                    {t("peaks.tip", {
                      day: label(d.day, { weekday: "short", day: "numeric", month: "short" }),
                      count: d.peak,
                    })}
                  </title>
                </circle>
              </>
            )}
          </For>
          <path class="quota__curve peaks__line" d={path()} />
        </svg>
      </Show>
    </>
  );
}
