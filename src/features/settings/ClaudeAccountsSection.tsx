import { createResource, createSignal, For, Show } from "solid-js";
import type { ClaudeFolderRow } from "../../lib/claudeFolders";
import { getClaudeFolders, prefsOf, setClaudeFolders } from "../../lib/claudeFolders";
import { t, tAround } from "../../lib/i18n";
import { isBrowserPreview } from "../../lib/usage";
import { Setting, SettingsSection } from "./Setting";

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
      setNote(t("set.saveFailed", { error: String(err) }));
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
    void save([...rows(), row], t("accounts.added"));
  }

  return (
    <SettingsSection
      id="accounts"
      title={t("accounts.title")}
      find="find.accounts"
      intro={
        <>
          {tAround("accounts.intro", "variable")[0]}
          <code>CLAUDE_CONFIG_DIR</code>
          {tAround("accounts.intro", "variable")[1]}
        </>
      }
    >
      <For each={rows()}>
        {(row) => (
          <FolderRow
            row={row}
            onChange={(patch) => change(row.path, patch)}
            onRemove={() => void save(rows().filter((r) => r.path !== row.path))}
          />
        )}
      </For>
      <Setting
        label={t("accounts.add")}
        labelFor="claude-folder-add"
        live
        hint={note() || t(isBrowserPreview ? "accounts.needsApp" : "accounts.addHint")}
      >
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
          {t("accounts.addButton")}
        </button>
      </Setting>
    </SettingsSection>
  );
}

/** "Found · same account as ~/.claude-a, counted there · hidden" */
const hint = (row: ClaudeFolderRow) =>
  [
    t(row.isDefault ? "accounts.defaultFolder" : row.added ? "accounts.addedHere" : "accounts.found"),
    row.sameAs ? t("accounts.sameAs", { folder: row.sameAs }) : null,
    row.hidden ? t("accounts.hidden") : null,
  ]
    .filter(Boolean)
    .join(" · ");

/** One folder: its name field, Remove when it was added here, and whether it is read. */
function FolderRow(props: {
  row: ClaudeFolderRow;
  onChange: (patch: Partial<ClaudeFolderRow>) => void;
  onRemove: () => void;
}) {
  return (
    <Setting label={props.row.path} hint={hint(props.row)}>
      <input
        class="theme-picker__select setting__input"
        type="text"
        aria-label={t("accounts.nameFor", { folder: props.row.path })}
        placeholder={props.row.label}
        maxLength={24}
        value={props.row.name}
        disabled={isBrowserPreview}
        onChange={(e) => props.onChange({ name: e.currentTarget.value })}
      />
      <Show when={props.row.added}>
        <button type="button" class="analytics__back" disabled={isBrowserPreview} onClick={props.onRemove}>
          {t("set.remove")}
        </button>
      </Show>
      <button
        type="button"
        role="switch"
        class={`switch${props.row.hidden ? "" : " is-on"}`}
        aria-checked={!props.row.hidden}
        aria-label={t("accounts.show", { folder: props.row.path })}
        title={t(props.row.hidden ? "accounts.hiddenTitle" : "accounts.shown")}
        disabled={isBrowserPreview}
        onClick={() => props.onChange({ hidden: !props.row.hidden })}
      >
        <span class="switch__knob" />
      </button>
    </Setting>
  );
}
