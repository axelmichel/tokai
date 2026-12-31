import { createSignal, For, Show } from "solid-js";
import { applyRepairs } from "../../lib/checkup";
import { checkText, t } from "../../lib/i18n";
import { TOOL_NAMES } from "../../lib/sessions";
import type { ConfigRepair, RepairResult } from "../../lib/types";

/**
 * The Auto Fix checklist: every repair that would change a file, all ticked.
 * Nothing is written until "Back up and apply"; each changed file is copied
 * to `<file>.tokai-backup` first.
 */
export default function AutoFix(props: { repairs: ConfigRepair[]; onClose: () => void; onApplied: () => void }) {
  const [picked, setPicked] = createSignal(new Set(props.repairs.map((r) => r.id)));
  const [busy, setBusy] = createSignal(false);
  const [result, setResult] = createSignal<RepairResult | null>(null);
  const [error, setError] = createSignal<string | null>(null);

  /** The ticked repairs still offered: a tool can drop out of the list while it is open (issue 185). */
  const chosen = () => props.repairs.map((r) => r.id).filter((id) => picked().has(id));

  function toggle(id: string, on: boolean) {
    const next = new Set(picked());
    if (on) next.add(id);
    else next.delete(id);
    setPicked(next);
  }

  async function apply() {
    setBusy(true);
    setError(null);
    try {
      setResult(await applyRepairs(chosen()));
      props.onApplied();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section class="card checkup__card checkup__autofix" aria-label={t("checkup.autoFix")}>
      <div class="limits__head">
        <span class="limits__name">{t("checkup.autoFix")}</span>
      </div>
      <Show
        when={result()}
        fallback={
          <>
            <p class="checkup__detail">{t("fix.help")}</p>
            <For each={props.repairs}>
              {(r) => (
                <label class="checkup__pick">
                  <input
                    type="checkbox"
                    checked={picked().has(r.id)}
                    onChange={(e) => toggle(r.id, e.currentTarget.checked)}
                  />
                  <span>
                    <span class="checkup__name">
                      {TOOL_NAMES[r.tool]}
                      {r.accountLabel ? ` · ${r.accountLabel}` : ""}: {checkText(r.label)}
                    </span>
                    <span class="checkup__detail">{checkText(r.detail)}</span>
                  </span>
                </label>
              )}
            </For>
            <Show when={error()}>
              <p class="limits__note">{checkText(error()!)}</p>
            </Show>
            <div class="checkup__actions">
              <button class="analytics__back" type="button" onClick={() => props.onClose()}>
                {t("fix.cancel")}
              </button>
              <button
                class="analytics__back checkup__fix"
                type="button"
                disabled={busy() || !chosen().length}
                onClick={() => void apply()}
              >
                {t(busy() ? "fix.applying" : "fix.apply")}
              </button>
            </div>
          </>
        }
      >
        {(done) => (
          <>
            <Show when={done().updated.length} fallback={<p class="checkup__detail">{t("fix.current")}</p>}>
              <For each={done().backups}>{(b) => <p class="checkup__detail">{t("fix.backup", { file: b })}</p>}</For>
              <For each={done().updated}>{(u) => <p class="checkup__detail">{t("fix.updated", { file: u })}</p>}</For>
              <p class="checkup__detail">{t("fix.restart")}</p>
            </Show>
            <div class="checkup__actions">
              <button class="analytics__back" type="button" onClick={() => props.onClose()}>
                {t("fix.done")}
              </button>
            </div>
          </>
        )}
      </Show>
    </section>
  );
}
