import { createMemo, createSignal, For, onMount, Show } from "solid-js";
import { ModelMark } from "../../components/icons";
import { getCheckup } from "../../lib/checkup";
import { checkFixPrompt, createCopy, sessionFixPrompt } from "../../lib/fixPrompts";
import { sessionFlags } from "../../lib/sessionFlags";
import { displayTitle, loadNames, sessionKey } from "../../lib/sessionNames";
import { getActiveSessions, TOOL_NAMES } from "../../lib/sessions";
import type { ActiveSession, Checkup, ConfigCheck, UsageHistory } from "../../lib/types";
import AutoFix from "./AutoFix";
import LeakRanking from "./LeakRanking";
import "../../styles/checkup.css";

/**
 * Checkup: Claude Code and Codex settings against Token Furnace's targets,
 * and the active sessions that leak tokens. Every problem copies a fix prompt
 * for an agent; Auto Fix applies the setting repairs after a backup.
 */
export default function CheckupPane(props: { history: UsageHistory | null }) {
  const [checkup, setCheckup] = createSignal<Checkup | null>(null);
  const [sessions, setSessions] = createSignal<ActiveSession[] | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [fixing, setFixing] = createSignal(false);
  const [reading, setReading] = createSignal(false);

  async function load() {
    setReading(true);
    try {
      const [c, s] = await Promise.all([getCheckup(), getActiveSessions().catch(() => [])]);
      setCheckup(c);
      setSessions(s);
      setError(null);
    } catch (err) {
      setError(String(err));
    } finally {
      setReading(false);
    }
  }
  onMount(() => void load());

  // One card per tool, and per Claude Code folder when there are several.
  const tools = createMemo(() => {
    const checks = checkup()?.checks ?? [];
    return (["claude", "codex"] as const).flatMap((tool) => {
      const mine = checks.filter((c) => c.tool === tool);
      const accounts = [...new Set(mine.map((c) => c.account ?? ""))];
      return accounts.map((account) => {
        const own = mine.filter((c) => (c.account ?? "") === account);
        const label = own.find((c) => c.accountLabel)?.accountLabel;
        const name = label ? `${TOOL_NAMES[tool]} · ${label}` : TOOL_NAMES[tool];
        return { tool, name, file: label ? own.find((c) => c.file)?.file : undefined, checks: own };
      });
    });
  });
  const failing = () => checkup()?.checks.filter((c) => !c.ok).length ?? 0;
  const repairs = () => checkup()?.repairs ?? [];

  return (
    <div class="checkup">
      <div class="sources-pane__head">
        <div>
          <h1 class="analytics__title">Checkup</h1>
          <p class="analytics__subtitle">
            Settings and habits that waste tokens, judged against targets that keep token use down. Tokai only reads
            these files; Auto Fix writes only when you apply it, after a backup.
          </p>
        </div>
        <div class="checkup__actions">
          <button class="analytics__back" type="button" disabled={reading()} onClick={() => void load()}>
            {reading() ? "Checking…" : "Check again"}
          </button>
          <button
            class="analytics__back checkup__fix"
            type="button"
            disabled={!repairs().length || fixing()}
            title={repairs().length ? "Review the repairs before anything is written" : "Nothing to repair"}
            onClick={() => setFixing(true)}
          >
            Auto Fix{repairs().length ? ` (${repairs().length})` : ""}
          </button>
        </div>
      </div>

      <Show when={error()}>
        <p class="limits__note">Could not run the checkup. {error()}</p>
      </Show>
      <For each={checkup()?.errors ?? []}>{(e) => <p class="limits__note">{e}</p>}</For>
      <Show when={fixing()}>
        <AutoFix repairs={repairs()} onClose={() => setFixing(false)} onApplied={() => void load()} />
      </Show>
      <Show when={checkup()} fallback={<p class="chart-empty">{error() ? "" : "Reading settings…"}</p>}>
        {(c) => (
          <>
            <p class="checkup__summary">
              {failing()
                ? `${failing()} of ${c().checks.length} settings miss their target.`
                : "Every setting meets its target."}
            </p>
            <Show when={!tools().length}>
              <p class="chart-empty">Neither Claude Code nor Codex is set up on this computer.</p>
            </Show>
          </>
        )}
      </Show>
      <For each={tools()}>
        {(group) => (
          <section class="card checkup__card">
            <div class="limits__head">
              <ModelMark source={group.tool} />
              <span class="limits__name">{group.name}</span>
              <Show when={group.file}>{(file) => <code class="account-label">{file()}</code>}</Show>
            </div>
            <For each={group.checks}>{(c) => <CheckRow check={c} />}</For>
          </section>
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
          {props.check.name}
          <span class="checkup__value">
            {props.check.value} · target {props.check.target} · {props.check.ok ? "ok" : "misses target"}
          </span>
        </div>
        <div class="checkup__detail">{props.check.detail}</div>
      </div>
      <Show when={!props.check.ok}>
        <button
          class="checkup__copy"
          type="button"
          onClick={() => void copies.copy(props.check.id, checkFixPrompt(props.check))}
        >
          {copies.copied(props.check.id) ? "Copied" : "Copy fix prompt"}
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
        <span class="limits__name">Active sessions</span>
      </div>
      <Show
        when={rows().length}
        fallback={
          <p class="chart-empty">
            {props.sessions ? "No session active in the last 30 minutes is flagged." : "Reading sessions…"}
          </p>
        }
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
                    {flag.label}
                    <span class="checkup__value">
                      {TOOL_NAMES[s.source]} · {title}
                    </span>
                  </div>
                  <div class="checkup__detail">{flag.hint}</div>
                </div>
                <button
                  class="checkup__copy"
                  type="button"
                  onClick={() => void copies.copy(key, sessionFixPrompt(s, flag, title))}
                >
                  {copies.copied(key) ? "Copied" : "Copy fix prompt"}
                </button>
              </div>
            );
          }}
        </For>
      </Show>
    </section>
  );
}
