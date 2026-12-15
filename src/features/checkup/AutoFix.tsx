import { createSignal, For, Show } from "solid-js";
import { applyRepairs } from "../../lib/checkup";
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
      setResult(await applyRepairs([...picked()]));
      props.onApplied();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section class="card checkup__card checkup__autofix" aria-label="Auto Fix">
      <div class="limits__head">
        <span class="limits__name">Auto Fix</span>
      </div>
      <Show
        when={result()}
        fallback={
          <>
            <p class="checkup__detail">
              Untick anything you want to keep as it is. Each changed file is backed up beside the original first.
            </p>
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
                      {r.accountLabel ? ` · ${r.accountLabel}` : ""}: {r.label}
                    </span>
                    <span class="checkup__detail">{r.detail}</span>
                  </span>
                </label>
              )}
            </For>
            <Show when={error()}>
              <p class="limits__note">{error()}</p>
            </Show>
            <div class="checkup__actions">
              <button class="analytics__back" type="button" onClick={() => props.onClose()}>
                Cancel
              </button>
              <button
                class="analytics__back checkup__fix"
                type="button"
                disabled={busy() || !picked().size}
                onClick={() => void apply()}
              >
                {busy() ? "Applying…" : "Back up and apply"}
              </button>
            </div>
          </>
        }
      >
        {(done) => (
          <>
            <Show
              when={done().updated.length}
              fallback={<p class="checkup__detail">Already current. No file changed.</p>}
            >
              <For each={done().backups}>{(b) => <p class="checkup__detail">Backup: {b}</p>}</For>
              <For each={done().updated}>{(u) => <p class="checkup__detail">Updated: {u}</p>}</For>
              <p class="checkup__detail">Restart Claude Code and Codex sessions so they load the changes.</p>
            </Show>
            <div class="checkup__actions">
              <button class="analytics__back" type="button" onClick={() => props.onClose()}>
                Done
              </button>
            </div>
          </>
        )}
      </Show>
    </section>
  );
}
