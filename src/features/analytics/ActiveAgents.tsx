import { createMemo, createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { ModelMark } from "../../components/icons";
import { owns, withAccount } from "../../lib/accounts";
import { createCopy, sessionFixPrompt } from "../../lib/fixPrompts";
import { compact, modelName } from "../../lib/history";
import { t } from "../../lib/i18n";
import { dateLocale } from "../../lib/language";
import { cardTitle } from "../../lib/layout";
import { flagHint, flagLabel, type SessionFlag, sessionFlags } from "../../lib/sessionFlags";
import { displayTitle, loadNames, rename, sessionKey, storeNames } from "../../lib/sessionNames";
import { burnShares, getActiveSessions, idleText, sessionsFor, shareTitle, TOOL_NAMES } from "../../lib/sessions";
import { liveSpeed } from "../../lib/tokenSpeed";
import type { ActiveSession, ProviderUsage, SourceId, Subagent } from "../../lib/types";

const SESSIONS_REFRESH_MS = 30_000;

/** A source's line and swatch color. New sources set `--series-<id>` beside the others. */
const seriesColor = (source: string) => `var(--series-${source}, var(--tokai-accent))`;

/**
 * Sessions with activity in the last half hour. A flag chip copies a fix
 * prompt; Rename keeps a local name that wins over the tool's own.
 */
export default function ActiveAgents(props: {
  source: SourceId;
  /** A Claude account picked in the sidebar (its folder key), or null for every account. */
  account: string | null;
  now: number;
  providers: ProviderUsage[];
}) {
  const [read, setSessions] = createSignal<ActiveSession[] | null>(null);
  const sessions = () => {
    const all = read();
    const key = props.account;
    return all && sessionsFor(all, props.source).filter((s) => key === null || (s.account ?? "") === key);
  };
  const [error, setError] = createSignal<string | null>(null);
  let loading = false;

  async function load() {
    if (loading) return;
    loading = true;
    try {
      setSessions(await getActiveSessions());
      setError(null);
    } catch (err) {
      setError(String(err));
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
    const timer = window.setInterval(() => void load(), SESSIONS_REFRESH_MS);
    onCleanup(() => window.clearInterval(timer));
  });

  const shares = createMemo(() => burnShares(sessions() ?? []));
  const flags = (s: ActiveSession) => sessionFlags(s, props.now / 1000);
  const has = (s: ActiveSession, kind: SessionFlag["kind"]) => flags(s).some((f) => f.kind === kind);
  const sourceName = (source: ActiveSession["source"]) => TOOL_NAMES[source] ?? source;

  const [names, setNames] = createSignal(loadNames());
  const [editing, setEditing] = createSignal<string | null>(null);
  const [open, setOpen] = createSignal<string | null>(null);
  const parentTitle = (s: ActiveSession) => {
    const parent = read()?.find((p) => p.source === s.source && p.id === s.parentId);
    return parent ? title(parent) : t("agents.parent", { id: s.parentId?.slice(0, 8) ?? "" });
  };
  const { copied, copy } = createCopy();
  const title = (s: ActiveSession) => displayTitle(s, names());
  function saveName(s: ActiveSession, name: string) {
    const next = rename(names(), sessionKey(s), name);
    setNames(next);
    storeNames(next);
    setEditing(null);
  }

  return (
    <>
      <div class="live__head">
        <div>
          <h2 class="card__title">{cardTitle("active-agents")}</h2>
          <p class="live__sub">{t("agents.sub")}</p>
        </div>
      </div>
      <Show when={error()}>
        <p class="limits__note">{t("agents.error", { error: error()! })}</p>
      </Show>
      <Show
        when={sessions()?.length}
        fallback={<p class="chart-empty">{t(sessions() ? "agents.none" : "agents.reading")}</p>}
      >
        <div class="agents" role="table" aria-label={cardTitle("active-agents")}>
          <div class="agents__row agents__row--head" role="row">
            <span role="columnheader">{t("agents.session")}</span>
            <span role="columnheader">{t("models.model")}</span>
            <span role="columnheader">{t("agents.share")}</span>
            <span class="num" role="columnheader" title={t("agents.contextHint")}>
              {t("agents.context")}
            </span>
            <span class="num" role="columnheader">
              {t("agents.age")}
            </span>
            <span class="num" role="columnheader">
              {t("agents.idle")}
            </span>
          </div>
          <For each={sessions()}>
            {(s, i) => (
              <div class="agents__row" role="row">
                <span class="agents__session" role="cell">
                  <SessionName
                    title={title(s)}
                    editing={editing() === sessionKey(s)}
                    onEdit={() => setEditing(sessionKey(s))}
                    onSave={(name) => saveName(s, name)}
                    onCancel={() => setEditing(null)}
                  />
                  <span class="agents__sub">
                    <span class="agents__badge">
                      <ModelMark source={s.source} />
                      {withAccount(
                        sourceName(s.source),
                        props.providers.find((p) => owns(p, s)),
                      )}
                    </span>
                    <Show when={s.parentId}>
                      <span class="agents__badge" title={t("agents.startedBy", { session: parentTitle(s) })}>
                        {t("agents.subagent")}
                      </span>
                    </Show>
                    <Show when={s.subagentCount}>
                      <button
                        class="agents__workers-btn"
                        type="button"
                        aria-expanded={open() === sessionKey(s)}
                        onClick={() => setOpen(open() === sessionKey(s) ? null : sessionKey(s))}
                      >
                        {t(s.subagentCount === 1 ? "agents.oneWorker" : "agents.workers", { count: s.subagentCount })}
                      </button>
                    </Show>
                    <For each={flags(s)}>
                      {(f) => (
                        <button
                          class="agents__flag"
                          type="button"
                          title={t("agents.copyHint", { hint: flagHint(f) })}
                          onClick={() => void copy(`${sessionKey(s)}:${f.kind}`, sessionFixPrompt(s, f, title(s)))}
                        >
                          {copied(`${sessionKey(s)}:${f.kind}`) ? t("share.copied") : flagLabel(f)}
                        </button>
                      )}
                    </For>
                    <Show when={s.project}>
                      <span>{s.project}</span>
                    </Show>
                  </span>
                  <Show when={open() === sessionKey(s)}>
                    <Workers workers={s.subagents} count={s.subagentCount} now={props.now / 1000} />
                  </Show>
                </span>
                <span class="agents__model" role="cell" title={s.model}>
                  {s.model ? modelName(s.model) : "–"}
                </span>
                <span class="agents__share" role="cell" title={shareTitle(s)}>
                  <span class="agents__share-pct">{Math.round(shares()[i()] * 100)}%</span>
                  <span class="meter meter--share">
                    <span
                      class="meter__fill"
                      style={{ width: `${shares()[i()] * 100}%`, background: seriesColor(s.source) }}
                    />
                  </span>
                </span>
                <span
                  class="num agents__ctx"
                  role="cell"
                  title={`${t("agents.contextTip", { tokens: s.contextTokens.toLocaleString(dateLocale()) })}\n${liveSpeed(s, props.now / 1000).title}`}
                >
                  <span classList={{ "num--warn": has(s, "context") }}>{compact(s.contextTokens)}</span>
                  <span class="agents__speed" classList={{ "is-idle": liveSpeed(s, props.now / 1000).idle }}>
                    {liveSpeed(s, props.now / 1000).text}
                  </span>
                </span>
                <span class="num" classList={{ "num--warn": has(s, "long-lived") }} role="cell">
                  {idleText(props.now / 1000 - s.startedAt)}
                </span>
                <span class="num" role="cell">
                  {idleText(props.now / 1000 - s.lastAt)}
                </span>
              </div>
            )}
          </For>
        </div>
      </Show>
    </>
  );
}

const ago = (secs: number) => (secs < 60 ? t("agents.active") : t("ago.time", { time: idleText(secs) }));

/** A session's workers, newest first: active ones (a turn in the last 30 minutes) get a dot. */
function Workers(props: { workers: Subagent[]; count: number; now: number }) {
  return (
    <ul class="agents__workers" aria-label={t("agents.workersList")}>
      <For each={props.workers}>
        {(w) => (
          <li classList={{ "is-active": props.now - w.lastAt <= 1800 }}>
            <span class="agents__worker-dot" aria-hidden="true" />
            <span class="agents__worker-name" title={w.name}>
              {w.name}
            </span>
            <span class="agents__worker-meta" title={w.model}>
              {w.model ? modelName(w.model) : t("agents.noReply")} · {ago(props.now - w.lastAt)}
            </span>
          </li>
        )}
      </For>
      <Show when={props.count > props.workers.length}>
        <li class="agents__worker-more">{t("agents.more", { count: props.count - props.workers.length })}</li>
      </Show>
    </ul>
  );
}

/** The session's name, or a field to rename it (Enter saves, Escape cancels, empty restores the tool's name). */
function SessionName(props: {
  title: string;
  editing: boolean;
  onEdit: () => void;
  onSave: (name: string) => void;
  onCancel: () => void;
}) {
  // Escape unmounts the field, and a browser may still send it a blur: that must not save.
  let done = false;
  const finish = (save: boolean, value: string) => {
    if (done) return;
    done = true;
    if (save) props.onSave(value);
    else props.onCancel();
  };
  return (
    <Show
      when={props.editing}
      fallback={
        <span class="agents__name">
          <span class="agents__title" title={props.title}>
            {props.title}
          </span>
          <button
            class="agents__rename"
            type="button"
            title={t("agents.renameHint")}
            aria-label={t("agents.renameOf", { session: props.title })}
            onClick={() => props.onEdit()}
          >
            {t("agents.rename")}
          </button>
        </span>
      }
    >
      <input
        class="agents__name-input"
        value={props.title}
        aria-label={t("agents.nameField")}
        ref={(el) => {
          done = false;
          queueMicrotask(() => el.select());
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") finish(true, e.currentTarget.value);
          if (e.key === "Escape") finish(false, "");
        }}
        onBlur={(e) => finish(true, e.currentTarget.value)}
      />
    </Show>
  );
}
