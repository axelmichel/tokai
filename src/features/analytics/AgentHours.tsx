import { createMemo, For, Show } from "solid-js";
import {
  type AgentDay,
  agentDays,
  averageDay,
  hoursText,
  TIMED_TOOLS,
  workingShare,
  workOf,
} from "../../lib/agentHours";
import { t, tAround } from "../../lib/i18n";
import { dateLocale } from "../../lib/language";
import { cardTitle } from "../../lib/layout";
import { clockTime } from "../../lib/resetClock";
import { TOOL_NAMES } from "../../lib/sessions";
import type { SourceId, ToolWork } from "../../lib/types";
import "../../styles/agent-hours.css";

const DAYS = 7;

/** Each of the last days on a 24-hour clock: an agent was working, or none was. */
export default function AgentHours(props: { work: ToolWork[]; source: SourceId; now: number }) {
  const days = createMemo(() => agentDays(workOf(props.work, props.source), DAYS, props.now));
  const worked = () => days().some((d) => d.workingSecs > 0);
  const timed = () => props.source === "all" || TIMED_TOOLS.includes(props.source);
  return (
    <>
      <div class="live__head">
        <div>
          <h2 class="card__title">{cardTitle("agent-hours")}</h2>
          <p class="live__sub">{t("hours.sub")}</p>
        </div>
        <Show when={worked()}>
          <p class="agent-hours__top">
            {tAround("hours.perDay", "hours")[0]}
            <strong>{hoursText(averageDay(days(), props.now))}</strong>
            {tAround("hours.perDay", "hours")[1]} · {tAround("hours.share", "share")[0]}
            <strong>{workingShare(days())}%</strong>
            {tAround("hours.share", "share")[1]}
          </p>
        </Show>
      </div>
      <Show
        when={worked()}
        fallback={
          <p class="chart-empty">
            {timed()
              ? t("hours.none", { count: DAYS })
              : t("hours.notTimed", { tool: TOOL_NAMES[props.source as Exclude<SourceId, "all">] })}
          </p>
        }
      >
        <div class="agent-hours">
          <For each={days()}>{(day) => <DayRow day={day} />}</For>
          <div class="agent-hours__axis" aria-hidden="true">
            <For each={["00", "06", "12", "18", "24"]}>{(hour) => <span>{hour}</span>}</For>
          </div>
        </div>
        <div class="agent-hours__legend">
          <span class="is-working">{t("hours.working")}</span>
          <span class="is-idle">{t("hours.idle")}</span>
          <Show when={props.source === "all"}>
            <em>{t("hours.measured")}</em>
          </Show>
        </div>
      </Show>
    </>
  );
}

function DayRow(props: { day: AgentDay }) {
  const name = () =>
    new Date(props.day.start * 1000).toLocaleDateString(dateLocale(), { weekday: "short", day: "numeric" });
  const share = (secs: number) => `${(secs / (props.day.end - props.day.start)) * 100}%`;
  const band = (kind: "working" | "idle") => (
    <For each={props.day[kind]}>
      {([a, b]) => (
        <span
          class={`agent-hours__span is-${kind}`}
          style={{ left: share(a - props.day.start), width: share(b - a) }}
          data-tip={t(`hours.tip.${kind}`, {
            day: name(),
            from: clockTime(a),
            to: clockTime(b),
            time: hoursText(b - a),
          })}
        />
      )}
    </For>
  );
  return (
    <div class="agent-hours__row">
      <span class="agent-hours__day">{name()}</span>
      <div class="agent-hours__track">
        {band("idle")}
        {band("working")}
      </div>
      <span class="agent-hours__sum">
        <strong>{hoursText(props.day.workingSecs)}</strong> {workingShare([props.day])}%
      </span>
    </div>
  );
}
