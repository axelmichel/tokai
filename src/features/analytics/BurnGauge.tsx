import { createEffect, createMemo, createSignal, For, on, Show } from "solid-js";
import { type Burn, spanText, type Weekly } from "../../lib/burn";
import { burnOf } from "../../lib/burnNeedles";
import { compact } from "../../lib/history";
import { labelText, t } from "../../lib/i18n";
import { cardTitle } from "../../lib/layout";
import type { HourBucket } from "../../lib/types";
import { paceTimes, ratePercent } from "./burnText";
import { arc, G, polar } from "./gaugeArc";
import { HOUR, limitKey, limitName, when } from "./liveShared";

/** Analytics → Live's burn-rate gauge for one limit, picked from the tool's limits (All Sources: `BurnOverview`). */

/** "ideal 0.61 %/h · 41.2K tokens/h": the tokens only where the tool's records split them. */
function rateText(b: Burn): string {
  const ideal = t("burn.idealRate", { rate: ratePercent(b.idealPct) });
  if (b.tokensPerHour === null) return ideal;
  return `${ideal} · ${t("burn.tokensPerHour", { tokens: compact(b.tokensPerHour) })}`;
}

/** What the ideal pace runs to, and what the figures come from. */
const footText = (w: Weekly, b: Burn, now: number): string =>
  t(w.meterOnly ? "burn.footMeter" : "burn.foot", {
    when: when(w.end),
    left: spanText(b.hoursLeft * HOUR),
    percent: w.limit.usedPercent,
    span: spanText(now - w.start),
    tool: w.name,
  });

export default function BurnGauge(props: { weeklies: Weekly[]; buckets: HourBucket[]; now: number }) {
  const [picked, setPicked] = createSignal<string | null>(null);
  // A pick lasts while the same limits are offered: another tool or All sources starts at its first limit.
  const offered = createMemo(() => props.weeklies.map(limitKey).join("|"));
  createEffect(on(offered, () => setPicked(null), { defer: true }));
  const weekly = createMemo(() => props.weeklies.find((w) => limitKey(w) === picked()) ?? props.weeklies[0] ?? null);
  const burn = createMemo(() => {
    const w = weekly();
    return w ? burnOf(w, props.buckets, props.now) : null;
  });
  const geometry = createMemo(() => {
    const b = burn();
    if (!b) return null;
    const max = Math.max(b.idealPct * 3, b.ratePct * 1.15, 0.01);
    const fill = Math.min(1, b.ratePct / max);
    return { fill, ideal: Math.min(1, b.idealPct / max) };
  });
  const tone = () => {
    const m = burn()?.multiple ?? 0;
    return m > 2 ? "var(--tokai-bad)" : m > 1 ? "var(--tokai-warn)" : "var(--tokai-good)";
  };

  return (
    <>
      <div class="live__head live__head--picker">
        <div>
          <h2 class="card__title">{cardTitle("burn")}</h2>
          <p class="live__sub">
            {weekly()?.meterOnly ? t("burn.subMeter", { limit: labelText(weekly()!.limit.label) }) : t("burn.sub")}
          </p>
        </div>
        <Show when={props.weeklies.length > 1}>
          <select
            class="live__select"
            aria-label={t("burn.limit")}
            value={weekly() ? limitKey(weekly()!) : undefined}
            onChange={(e) => setPicked(e.currentTarget.value)}
          >
            <For each={props.weeklies}>{(w) => <option value={limitKey(w)}>{limitName(w)}</option>}</For>
          </select>
        </Show>
      </div>
      <Show when={weekly()} fallback={<p class="chart-empty">{t("burn.none")}</p>}>
        {(w) => (
          <Show
            when={burn()}
            fallback={
              <p class="chart-empty">
                {w().limit.usedPercent >= 100
                  ? t("burn.reached")
                  : w().meterOnly
                    ? t("burn.unused")
                    : t("burn.unmeasured")}
              </p>
            }
          >
            {(b) => (
              <div class="gauge">
                <svg
                  class="gauge__svg"
                  viewBox={`0 0 ${G.w} ${G.h}`}
                  role="img"
                  aria-label={t("burn.chart", { rate: ratePercent(b().ratePct), ideal: ratePercent(b().idealPct) })}
                >
                  <path class="gauge__track" d={arc(0, 1)} />
                  <Show when={geometry()!.fill > 0.004}>
                    <path class="gauge__fill" d={arc(0, geometry()!.fill)} style={{ stroke: tone() }} />
                  </Show>
                  <line
                    class="gauge__ideal"
                    x1={polar(geometry()!.ideal, G.r - 11)[0]}
                    y1={polar(geometry()!.ideal, G.r - 11)[1]}
                    x2={polar(geometry()!.ideal, G.r + 11)[0]}
                    y2={polar(geometry()!.ideal, G.r + 11)[1]}
                  />
                  <text
                    class="gauge__label"
                    x={polar(geometry()!.ideal, G.r + 17)[0]}
                    y={polar(geometry()!.ideal, G.r + 17)[1] + 3}
                    text-anchor={geometry()!.ideal < 0.4 ? "end" : geometry()!.ideal > 0.6 ? "start" : "middle"}
                  >
                    {t("burn.ideal")}
                  </text>
                  <line
                    class="gauge__needle"
                    x1={G.cx}
                    y1={G.cy}
                    x2={polar(geometry()!.fill, G.r - 16)[0]}
                    y2={polar(geometry()!.fill, G.r - 16)[1]}
                  />
                  <circle class="gauge__hub" cx={G.cx} cy={G.cy} r="5" />
                </svg>
                <div class="gauge__value">
                  {ratePercent(b().ratePct)}
                  <span> %/h</span>
                </div>
                <div class="gauge__ideal-text">{rateText(b())}</div>
                <Show when={b().multiple !== null}>
                  <div class="gauge__pill" style={{ color: tone() }}>
                    {t("burn.pace", { times: paceTimes(b().multiple!) })}
                  </div>
                </Show>
                <p class="gauge__foot">{footText(w(), b(), props.now)}</p>
              </div>
            )}
          </Show>
        )}
      </Show>
    </>
  );
}
