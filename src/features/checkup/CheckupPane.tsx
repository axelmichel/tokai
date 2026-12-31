import { createMemo, createSignal, For, onMount, Show } from "solid-js";
import { ModelMark } from "../../components/icons";
import { CHECKUP_TOOLS, type CheckupInUse, checkupPending, getCheckup } from "../../lib/checkup";
import { checkFixPrompt, createCopy, sessionFixPrompt } from "../../lib/fixPrompts";
import { checkText, t } from "../../lib/i18n";
import { flagHint, flagLabel, sessionFlags } from "../../lib/sessionFlags";
import { displayTitle, loadNames, sessionKey } from "../../lib/sessionNames";
import { getActiveSessions, TOOL_NAMES } from "../../lib/sessions";
import type { ActiveSession, ConfigCheck, UsageHistory } from "../../lib/types";
import AutoFix from "./AutoFix";
import LeakRanking from "./LeakRanking";
import "../../styles/checkup.css";

/**
 * Checkup: Claude Code and Codex settings against Token Furnace's targets,
 * and the active sessions that leak tokens. Every problem copies a fix prompt
 * for an agent; Auto Fix applies the setting repairs after a backup.
 * A tool that is not in use gets one line in place of its card (issue 185).
 */
export default function CheckupPane(props: { checkup: CheckupInUse | null; history: UsageHistory | null }) {
  const [sessions, setSessions] = createSignal<ActiveSession[] | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [fixing, setFixing] = createSignal(false);
  const [reading, setReading] = createSignal(false);

  async function load() {
    setReading(true);
    try {
      const [, s] = await Promise.all([getCheckup(), getActiveSessions().catch(() => [])]);
      setSessions(s);
      setError(null);
    } catch (err) {
      setError(String(err));
    } finally {
      setReading(false);
    }
  }
  onMount(() => void load());

  // Per tool, one group per Claude Code folder when there are several.
  const groupsOf = (tool: (typeof CHECKUP_TOOLS)[number]) => {
    const mine = props.checkup?.checks.filter((c) => c.tool === tool) ?? [];
    const accounts = [...new Set(mine.map((c) => c.account ?? ""))];
    return accounts.map((account) => {
      const own = mine.filter((c) => (c.account ?? "") === account);
      const label = own.find((c) => c.accountLabel)?.accountLabel;
      const name = label ? `${TOOL_NAMES[tool]} · ${label}` : TOOL_NAMES[tool];
      return { name, file: label ? own.find((c) => c.file)?.file : undefined, checks: own };
    });
  };
  const failing = () => checkupPending(props.checkup);
  const repairs = () => props.checkup?.repairs ?? [];

  return (
    <div class="checkup">
      <div class="sources-pane__head">
        <div>
          <h1 class="analytics__title">{t("nav.checkup")}</h1>
          <p class="analytics__subtitle">{t("checkup.subtitle")}</p>
        </div>
        <div class="checkup__actions">
          <button class="analytics__back" type="button" disabled={reading()} onClick={() => void load()}>
            {t(reading() ? "status.label.checking" : "sources.checkAgain")}
          </button>
          <button
            class="analytics__back checkup__fix"
            type="button"
            disabled={!repairs().length || fixing()}
            title={t(repairs().length ? "checkup.reviewHint" : "checkup.noRepairs")}
            onClick={() => setFixing(true)}
          >
            {repairs().length ? t("checkup.autoFixCount", { count: repairs().length }) : t("checkup.autoFix")}
          </button>
        </div>
      </div>

      <Show when={error()}>
        <p class="limits__note">{t("checkup.error", { error: error()! })}</p>
      </Show>
      <For each={props.checkup?.errors ?? []}>{(e) => <p class="limits__note">{checkText(e.text)}</p>}</For>
      <Show when={fixing()}>
        <AutoFix repairs={repairs()} onClose={() => setFixing(false)} onApplied={() => void load()} />
      </Show>
      <Show
        when={props.checkup && !props.checkup.waiting.length && props.checkup}
        fallback={<p class="chart-empty">{error() ? "" : t("checkup.reading")}</p>}
      >
        {(c) => (
          <>
            <Show when={c().checks.length}>
              <p class="checkup__summary">
                {failing() ? t("checkup.missing", { count: failing(), total: c().checks.length }) : t("checkup.allOk")}
              </p>
            </Show>
            <Show when={!c().checks.length && !c().hidden.length}>
              <p class="chart-empty">{t("checkup.noTools")}</p>
            </Show>
          </>
        )}
      </Show>
      <For each={CHECKUP_TOOLS}>
        {(tool) => (
          <>
            <For each={groupsOf(tool)}>
              {(group) => (
                <section class="card checkup__card">
                  <div class="limits__head">
                    <ModelMark source={tool} />
                    <span class="limits__name">{group.name}</span>
                    <Show when={group.file}>{(file) => <code class="account-label">{file()}</code>}</Show>
                  </div>
                  <For each={group.checks}>{(c) => <CheckRow check={c} />}</For>
                </section>
              )}
            </For>
            <Show when={props.checkup?.hidden.includes(tool)}>
              <p class="chart-empty">{t("checkup.notConnected", { tool: TOOL_NAMES[tool] })}</p>
            </Show>
          </>
        )}
      </For>
      <SessionsToFix sessions={sessions()} />
      <LeakRanking history={props.history} />
    </div>
  );
}

const copies = createCopy();

function CheckRow(props: { check: ConfigCheck }) {
  return (
    <div class="checkup__row" classList={{ "is-ok": props.check.ok }}>
      <span class="checkup__dot" aria-hidden="true" />
      <div class="checkup__text">
        <div class="checkup__name">
          {checkText(props.check.name)}
          <span class="checkup__value">
            {t(props.check.ok ? "checkup.rowOk" : "checkup.rowMiss", {
              value: checkText(props.check.value),
              target: checkText(props.check.target),
            })}
          </span>
        </div>
        <div class="checkup__detail">{checkText(props.check.detail)}</div>
      </div>
      <Show when={!props.check.ok}>
        <button
          class="checkup__copy"
          type="button"
          onClick={() => void copies.copy(props.check.id, checkFixPrompt(props.check))}
        >
          {t(copies.copied(props.check.id) ? "share.copied" : "copy.prompt")}
        </button>
      </Show>
    </div>
  );
}

/** Active sessions with a leak flag, one row per flag. */
function SessionsToFix(props: { sessions: ActiveSession[] | null }) {
  const names = loadNames();
  const now = () => Date.now() / 1000;
  const rows = createMemo(() =>
    (props.sessions ?? []).flatMap((s) => sessionFlags(s, now()).map((flag) => ({ s, flag }))),
  );
  return (
    <section class="card checkup__card">
      <div class="limits__head">
        <span class="limits__name">{t("checkup.sessions")}</span>
      </div>
      <Show
        when={rows().length}
        fallback={<p class="chart-empty">{t(props.sessions ? "checkup.noneFlagged" : "agents.reading")}</p>}
      >
        <For each={rows()}>
          {({ s, flag }) => {
            const key = `${sessionKey(s)}:${flag.kind}`;
            const title = displayTitle(s, names);
            return (
              <div class="checkup__row">
                <span class="checkup__dot" aria-hidden="true" />
                <div class="checkup__text">
                  <div class="checkup__name">
                    {flagLabel(flag)}
                    <span class="checkup__value">
                      {TOOL_NAMES[s.source]} · {title}
                    </span>
                  </div>
                  <div class="checkup__detail">{flagHint(flag)}</div>
                </div>
                <button
                  class="checkup__copy"
                  type="button"
                  onClick={() => void copies.copy(key, sessionFixPrompt(s, flag, title))}
                >
                  {t(copies.copied(key) ? "share.copied" : "copy.prompt")}
                </button>
              </div>
            );
          }}
        </For>
      </Show>
    </section>
  );
}
