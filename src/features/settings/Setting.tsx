import {
  type Accessor,
  createContext,
  createMemo,
  createSignal,
  For,
  type JSX,
  onCleanup,
  Show,
  useContext,
} from "solid-js";
import { english, type TextKey, t } from "../../lib/i18n";
import { highlightParts, matches } from "./search";

/** Search words for a row, in the chosen language and in English: people type either. */
const wordsOf = (find: TextKey | undefined) => (find ? `${t(find)} ${english(find)}` : "");

/**
 * The pieces every Settings section is built from. A section, a group and a row each
 * know the titles above them, so search can keep a row by its section's name, and
 * each reports how many of its rows a query keeps: an empty group or section hides,
 * and the section links show the counts.
 */

type Scope = {
  /** The titles above, and this scope's own: part of every row's search text. */
  path: Accessor<string>;
  /** Counts a member's kept rows in this scope's total, until the member is gone. */
  join: (count: Accessor<number>) => void;
};

/** The query's words (empty: no search). Provided by the Settings pane. */
export const QueryContext = createContext<Accessor<string[]>>(() => []);
const ScopeContext = createContext<Scope>();
/** Each section's kept rows, by id, for the section links. */
export const CountsContext = createContext<(id: string, count: Accessor<number>) => void>();

function makeScope(path: Accessor<string>): Scope & { count: Accessor<number> } {
  const [members, setMembers] = createSignal<Accessor<number>[]>([]);
  const count = createMemo(() => members().reduce((n, m) => n + m(), 0));
  const join = (member: Accessor<number>) => {
    setMembers((list) => [...list, member]);
    onCleanup(() => setMembers((list) => list.filter((m) => m !== member)));
  };
  return { path, join, count };
}

/** `text` with the query's words marked. */
export function Highlight(props: { text: string }) {
  const words = useContext(QueryContext);
  return (
    <For each={highlightParts(props.text, words())}>
      {(part) => (part.hit ? <mark class="setting__mark">{part.text}</mark> : part.text)}
    </For>
  );
}

export type SettingProps = {
  label: string;
  hint?: JSX.Element;
  /** Extra search words: synonyms people may type ("autostart", "transparency"), a `find.*` text. */
  find?: TextKey;
  /** Names the row holds that a search should find too (the cards in Layout). */
  holds?: string;
  /** The label names this control (`<label for>`). */
  labelFor?: string;
  /** The label's id, for a control's aria-labelledby. */
  labelId?: string;
  /** Beside the label, such as an InfoTip. */
  info?: JSX.Element;
  /** Dimmed: it does nothing until another setting turns it on. */
  dim?: boolean;
  /** The control goes under the text (a gallery, a list) instead of beside it. */
  stack?: boolean;
  /** A live hint, read out when it changes. */
  live?: boolean;
  children?: JSX.Element;
};

/** One setting: its name and what it does, then its control. Hidden when a search leaves it out. */
export function Setting(props: SettingProps) {
  const words = useContext(QueryContext);
  const scope = useContext(ScopeContext);
  const text = () =>
    `${scope?.path() ?? ""} ${props.label} ${typeof props.hint === "string" ? props.hint : ""} ${wordsOf(props.find)} ${props.holds ?? ""}`;
  const kept = createMemo(() => matches(text(), words()));
  scope?.join(() => (kept() ? 1 : 0));
  const label = () => <Highlight text={props.label} />;
  return (
    <Show when={kept()}>
      <div class={`setting${props.stack ? " setting--stack" : ""}${props.dim ? " is-disabled" : ""}`}>
        <div class="setting__text">
          <Show
            when={props.labelFor}
            fallback={
              <span class="setting__label" id={props.labelId}>
                {label()}
                {props.info}
              </span>
            }
          >
            <label class="setting__label" for={props.labelFor}>
              {label()}
              {props.info}
            </label>
          </Show>
          <Show when={props.hint}>
            <span class="setting__hint" aria-live={props.live ? "polite" : undefined}>
              {typeof props.hint === "string" ? <Highlight text={props.hint} /> : props.hint}
            </span>
          </Show>
        </div>
        {props.children}
      </div>
    </Show>
  );
}

/** A setting that is on or off. */
export function SwitchSetting(
  props: Omit<SettingProps, "labelFor" | "labelId" | "children" | "stack"> & {
    id: string;
    on: boolean;
    onToggle: () => void;
    /** The switch cannot be used (still loading, or needs the app). */
    locked?: boolean;
  },
) {
  return (
    <Setting {...props} labelId={props.id}>
      <button
        type="button"
        role="switch"
        class={`switch${props.on ? " is-on" : ""}`}
        aria-checked={props.on}
        aria-labelledby={props.id}
        disabled={props.dim || props.locked}
        onClick={() => props.onToggle()}
      >
        <span class="switch__knob" />
      </button>
    </Setting>
  );
}

/** Rows under a small heading inside a section. The heading hides with its last row. */
export function SettingsGroup(props: { title: string; find?: TextKey; dim?: boolean; children: JSX.Element }) {
  const parent = useContext(ScopeContext);
  const scope = makeScope(() => `${parent?.path() ?? ""} ${props.title} ${wordsOf(props.find)}`);
  parent?.join(scope.count);
  return (
    <div class={`settings-group${props.dim ? " is-disabled" : ""}`} classList={{ "is-empty": scope.count() === 0 }}>
      <h3 class="settings-subtitle">
        <Highlight text={props.title} />
      </h3>
      <ScopeContext.Provider value={scope}>{props.children}</ScopeContext.Provider>
    </div>
  );
}

/** A section card, linked from the bar at the top. It stays mounted while a search hides it. */
export function SettingsSection(props: {
  id: string;
  title: string;
  find?: TextKey;
  intro?: JSX.Element;
  children: JSX.Element;
}) {
  const report = useContext(CountsContext);
  const scope = makeScope(() => `${props.title} ${wordsOf(props.find)}`);
  report?.(props.id, scope.count);
  return (
    <section
      id={`settings-${props.id}`}
      class="card settings-section"
      classList={{ "is-empty": scope.count() === 0 }}
      aria-labelledby={`settings-${props.id}-title`}
    >
      <h2 class="card__title" id={`settings-${props.id}-title`}>
        <Highlight text={props.title} />
      </h2>
      <Show when={props.intro}>
        <p class="setting__hint settings-section__intro">{props.intro}</p>
      </Show>
      <ScopeContext.Provider value={scope}>{props.children}</ScopeContext.Provider>
    </section>
  );
}
