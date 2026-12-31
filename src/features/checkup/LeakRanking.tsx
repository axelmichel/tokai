import { createMemo, For, Show } from "solid-js";
import { createCopy, leakFixPrompt } from "../../lib/fixPrompts";
import { HISTORY_DAYS } from "../../lib/history";
import { t } from "../../lib/i18n";
import { leakIssues, leakMeasure, leakTitle } from "../../lib/insights";
import { dateLocale } from "../../lib/language";
import { TOOL_NAMES } from "../../lib/sessions";
import type { UsageHistory } from "../../lib/types";

/** Sessions shown under each leak; the fix prompt lists more. */
const SHOWN = 3;

/**
 * The four session leaks over every Claude Code and Codex session of the
 * last 30 days, not only the ones running now. Ranked by the part of the
 * range's weighted tokens the flagged sessions used.
 */
export default function LeakRanking(props: { history: UsageHistory | null }) {
  const issues = createMemo(() => (props.history ? leakIssues(props.history) : []));
  const { copied, copy } = createCopy();
  const day = (at: number) => new Date(at * 1000).toLocaleDateString(dateLocale(), { day: "numeric", month: "short" });
  return (
    <section class="card checkup__card">
      <div class="limits__head">
        <span class="limits__name">{t("checkup.leaks", { count: HISTORY_DAYS })}</span>
      </div>
      <Show
        when={issues().length}
        fallback={<p class="chart-empty">{t(props.history ? "checkup.noLeaks" : "checkup.readingHistory")}</p>}
      >
        <For each={issues()}>
          {(issue) => {
            const key = `${issue.source}:${issue.kind}`;
            return (
              <div class="checkup__row">
                <span class="checkup__dot" aria-hidden="true" />
                <div class="checkup__text">
                  <div class="checkup__name">
                    {leakTitle(issue.kind)}
                    <span class="checkup__value">
                      {t(issue.sessions.length === 1 ? "checkup.leakOne" : "checkup.leakMany", {
                        tool: TOOL_NAMES[issue.source],
                        count: issue.sessions.length,
                        percent: Math.round(issue.share * 100),
                      })}
                    </span>
                  </div>
                  <For each={issue.sessions.slice(0, SHOWN)}>
                    {(s) => (
                      <div class="checkup__detail" title={s.path}>
                        {s.project || t("checkup.unknownProject")} · {day(s.lastAt)} · {leakMeasure(s, issue.kind)}
                      </div>
                    )}
                  </For>
                </div>
                <button class="checkup__copy" type="button" onClick={() => void copy(key, leakFixPrompt(issue))}>
                  {t(copied(key) ? "share.copied" : "copy.prompt")}
                </button>
              </div>
            );
          }}
        </For>
      </Show>
    </section>
  );
}
