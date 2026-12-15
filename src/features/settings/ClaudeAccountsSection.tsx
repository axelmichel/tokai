import { createResource, createSignal, For, Show } from "solid-js";
import { getClaudeFolders, prefsOf, setClaudeFolders } from "../../lib/claudeFolders";
import type { ClaudeFolderRow } from "../../lib/types";
import { isBrowserPreview } from "../../lib/usage";

/**
 * Settings → Claude Code accounts: each Claude Code config folder is one
 * account with its own limits, tokens and Checkup. Tokai finds them; here they
 * get a name, are hidden, or are added when they live somewhere else.
 */
export default function ClaudeAccountsSection() {
  const [loaded] = createResource(getClaudeFolders);
  const [override, setOverride] = createSignal<ClaudeFolderRow[] | null>(null);
  const [draft, setDraft] = createSignal("");
  const [note, setNote] = createSignal("");
  const rows = () => override() ?? loaded() ?? [];

  async function save(next: ClaudeFolderRow[], done = "") {
    try {
      setOverride(await setClaudeFolders(prefsOf(next)));
      setNote(done);
    } catch (err) {
      setNote(`Could not save: ${String(err)}`);
    }
  }

  const change = (path: string, patch: Partial<ClaudeFolderRow>) =>
    void save(rows().map((row) => (row.path === path ? { ...row, ...patch } : row)));

  function add() {
    const path = draft().trim();
    if (!path) return;
    setDraft("");
    const row: ClaudeFolderRow = {
      path,
      label: path,
      name: "",
      hidden: false,
      added: true,
      isDefault: false,
      sameAs: null,
    };
    void save([...rows(), row], "Added. It shows after the next refresh if Claude Code is signed in there.");
  }

  const hint = (row: ClaudeFolderRow) =>
    [
      row.isDefault ? "Default folder" : row.added ? "Added here" : "Found",
      row.sameAs ? `same account as ${row.sameAs}, counted there` : null,
      row.hidden ? "hidden" : null,
    ]
      .filter(Boolean)
      .join(" · ");

  return (
    <section class="card settings-section">
      <h2 class="card__title">Claude Code accounts</h2>
      <p class="setting__hint">
        Each Claude Code config folder is its own account, with its own limits, token history and Checkup: ~/.claude,
        the folder <code>CLAUDE_CONFIG_DIR</code> names, and every ~/.claude-* folder Claude Code has used. Name one,
        hide one, or add a folder Tokai does not find. Sign-ins stay read-only.
      </p>
      <For each={rows()}>
        {(row) => (
          <div class="setting claude-folder">
            <div class="setting__text">
              <code class="setting__label">{row.path}</code>
              <span class="setting__hint">{hint(row)}</span>
            </div>
            <input
              class="theme-picker__select setting__input"
              type="text"
              aria-label={`Name for ${row.path}`}
              placeholder={row.label}
              maxLength={24}
              value={row.name}
              disabled={isBrowserPreview}
              onChange={(e) => change(row.path, { name: e.currentTarget.value })}
            />
            <Show when={row.added}>
              <button
                type="button"
                class="analytics__back"
                disabled={isBrowserPreview}
                onClick={() => void save(rows().filter((r) => r.path !== row.path))}
              >
                Remove
              </button>
            </Show>
            <button
              type="button"
              role="switch"
              class={`switch${row.hidden ? "" : " is-on"}`}
              aria-checked={!row.hidden}
              aria-label={`Show ${row.path}`}
              title={row.hidden ? "Hidden: not read" : "Shown"}
              disabled={isBrowserPreview}
              onClick={() => change(row.path, { hidden: !row.hidden })}
            >
              <span class="switch__knob" />
            </button>
          </div>
        )}
      </For>
      <div class="setting claude-folder">
        <div class="setting__text">
          <label class="setting__label" for="claude-folder-add">
            Add a folder
          </label>
          <span class="setting__hint" role="status">
            {note() || (isBrowserPreview ? "Changing folders needs the app." : "A Claude Code config folder.")}
          </span>
        </div>
        <input
          id="claude-folder-add"
          class="theme-picker__select setting__input"
          type="text"
          spellcheck={false}
          placeholder="~/work/.claude"
          value={draft()}
          onInput={(e) => setDraft(e.currentTarget.value)}
          onKeyDown={(e) => e.key === "Enter" && add()}
        />
        <button type="button" class="analytics__back" disabled={!draft().trim() || isBrowserPreview} onClick={add}>
          Add
        </button>
      </div>
    </section>
  );
}
