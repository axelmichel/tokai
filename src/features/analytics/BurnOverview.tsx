import { createMemo, For, Show } from "solid-js";
import { type NoNeedle, needleSteps, SCALE_END, scalePosition, type ToolBurn } from "../../lib/burnNeedles";
import { t } from "../../lib/i18n";
import { cardTitle } from "../../lib/layout";
import { paceTimes, ratePercent } from "./burnText";
import { arc, G, polar } from "./gaugeArc";
import { limitName, seriesColor } from "./liveShared";

/** Analytics → Live's burn-rate gauge with All Sources: one needle per tool, placed by its times-the-pace (issue 187). */

/** The scale's small marks; 1×, the sustainable pace, has its own. */
const MARKS = [2, 5];
const TIP = G.r - 13;
/** How much shorter each needle beside another one is. */
const STEP = 13;

const whyNot = (why: NoNeedle): string => {
  if (why === "reached") return t("burn.reached");
  if (why === "unused") return t("burn.unused");
  return why === "none" ? t("burn.none") : t("burn.unmeasured");
};
const nameOf = (b: ToolBurn) => (b.weekly ? limitName(b.weekly) : b.name);

/** "Codex 1.2×, 0.40 percent per hour", or the tool and why it has no needle. */
function spoken(b: ToolBurn): string {
  if (!b.burn) return t("burn.chartNone", { tool: nameOf(b), reason: whyNot(b.why) });
  const [tool, times, rate] = [nameOf(b), paceTimes(b.multiple), ratePercent(b.burn.ratePct)];
  return b.weekly.meterOnly ? t("burn.chartMeter", { tool, times, rate }) : t("burn.chartTool", { tool, times, rate });
}

function Mark(props: { at: number; long?: boolean }) {
  const f = () => scalePosition(props.at);
  const [reach, label] = props.long ? [11, 17] : [7, 15];
  return (
    <>
      <line
        class={props.long ? "gauge__ideal" : "gauge__mark"}
        x1={polar(f(), G.r - reach)[0]}
        y1={polar(f(), G.r - reach)[1]}
        x2={polar(f(), G.r + reach)[0]}
        y2={polar(f(), G.r + reach)[1]}
      />
      <text
        class={`gauge__label${props.long ? " gauge__label--pace" : ""}`}
        x={polar(f(), G.r + label)[0]}
        y={polar(f(), G.r + label)[1] + 3}
        text-anchor={props.long ? "middle" : "start"}
      >
        {t("burn.times", { times: props.at })}
      </text>
    </>
  );
}

export default function BurnOverview(props: { burns: ToolBurn[] }) {
  const needles = createMemo(() => {
    const shown = props.burns.flatMap((b) => (b.burn ? [{ source: b.source, at: scalePosition(b.multiple) }] : []));
    const steps = needleSteps(shown.map((n) => n.at));
    // The shortest last, on top, so every tip shows.
    return shown.map((n, i) => ({ ...n, step: steps[i] })).sort((a, b) => a.step - b.step);
  });
  return (
    <>
      <div class="live__head">
        <div>
          <h2 class="card__title">{cardTitle("burn")}</h2>
          <p class="live__sub">{t("burn.subAll")}</p>
        </div>
      </div>
      <div class="gauge">
        <svg
          class="gauge__svg"
          viewBox={`0 0 ${G.w} ${G.h}`}
          role="img"
          aria-label={t("burn.chartAll", { tools: props.burns.map(spoken).join("; ") })}
        >
          <path class="gauge__track" d={arc(0, 1)} />
          <For each={MARKS}>{(at) => <Mark at={at} />}</For>
          <Mark at={1} long />
          <For each={[0, SCALE_END]}>
            {(at) => (
              <text class="gauge__label" x={polar(scalePosition(at), G.r)[0]} y={G.cy + 18} text-anchor="middle">
                {t("burn.times", { times: at })}
              </text>
            )}
          </For>
          <For each={needles()}>
            {(n) => {
              const [x, y] = polar(n.at, TIP - n.step * STEP);
              return (
                <g class="gauge__tool" style={{ color: seriesColor(n.source) }}>
                  <line x1={G.cx} y1={G.cy} x2={x} y2={y} />
                  <circle cx={x} cy={y} r="4.5" />
                </g>
              );
            }}
          </For>
          <circle class="gauge__hub" cx={G.cx} cy={G.cy} r="5" />
        </svg>
      </div>
      <ul class="burn-legend">
        <For each={props.burns}>
          {(b) => (
            <li class="burn-legend__row">
              <span
                class={`burn-legend__dot${b.burn ? "" : " is-off"}`}
                style={{ color: seriesColor(b.source) }}
                aria-hidden="true"
              />
              <span class="burn-legend__name">{nameOf(b)}</span>
              <Show when={b.burn && b} fallback={<span class="burn-legend__note">{!b.burn && whyNot(b.why)}</span>}>
                {(shown) => (
                  <>
                    <strong class="burn-legend__times">
                      {t("burn.times", { times: paceTimes(shown().multiple) })}
                    </strong>
                    <span class="burn-legend__rate">{ratePercent(shown().burn.ratePct)} %/h</span>
                    <Show when={shown().weekly.meterOnly}>
                      <span class="burn-legend__note">{t("burn.average")}</span>
                    </Show>
                  </>
                )}
              </Show>
            </li>
          )}
        </For>
      </ul>
    </>
  );
}
