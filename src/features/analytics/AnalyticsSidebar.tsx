import { createEffect, For, Show } from "solid-js";
import { PinIcon } from "../../components/icons";
import { accountLabel, accountOf, claudeEntries } from "../../lib/accounts";
import { SOURCE_ORDER } from "../../lib/history";
import { t } from "../../lib/i18n";
import { CARD_VIEWS, clickPin, pinnedFirst, type StartView, startView, viewName } from "../../lib/layout";
import { presentSources } from "../../lib/presentSources";
import { TOOL_NAMES } from "../../lib/sessions";
import type { AnalyticsSection, AnalyticsTab, HourBucket, SourceId, UsageSnapshot } from "../../lib/types";
import ShareTokai from "./ShareTokai";

type ProviderSource = Exclude<SourceId, "all">;

/**
 * The Sources filter and the Views of the Analytics tab. On Checkup, Sources
 * and Settings nothing is marked, and a click goes to that Analytics view.
 * Hovering a view shows a pin: the pinned view moves to the top of the list
 * and is the one Tokai opens on.
 * In layout edit mode, a card dropped on a view moves there (`data-view`).
 *
 * Tools the user has come first; the others follow, muted, and open the Sources
 * tab with their setup step. In a narrow window the sidebar is a drawer
 * (`open`), and picking anything in it closes it. Share Tokai sits at its foot.
 */
export default function AnalyticsSidebar(props: {
  source: SourceId;
  /** A Claude account picked under Claude Code (its folder key), or null for every account. */
  account: string | null;
  section: AnalyticsSection;
  /** The Analytics tab is open, so the current source and view are marked. */
  active: boolean;
  snapshot: UsageSnapshot;
  /** The whole read history: a tool with tokens anywhere in it is listed with the others. */
  buckets: HourBucket[];
  /** Shown as a drawer (narrow windows only; wide ones always show the sidebar). */
  open: boolean;
  /** `account` picks one Claude account. */
  onSource: (id: SourceId, account?: string | null) => void;
  onSection: (id: AnalyticsSection) => void;
  /** Any pick goes to the Analytics tab; a tool that is not set up, to Sources for its setup step. */
  onTab: (tab: AnalyticsTab) => void;
  /** After any pick, or a click beside the open drawer: closes the drawer. */
  onPicked: () => void;
}) {
  let aside: HTMLElement | undefined;
  const mark = (on: boolean) => `side__btn${props.active && on ? " is-active" : ""}`;
  const pinned = startView;
  /** The pinned view first, the others in their usual order. */
  const views = () => pinnedFirst(CARD_VIEWS, pinned());
  const pick = (action: () => void, tab: AnalyticsTab = "analytics") => {
    action();
    props.onTab(tab);
    props.onPicked();
  };
  const present = () => presentSources(props.snapshot, props.buckets);
  /** With several Claude accounts, each is listed under Claude Code. */
  const accounts = () => claudeEntries(props.snapshot).filter((p) => p.status !== "not_set_up");
  const absent = () => SOURCE_ORDER.filter((s) => !present().includes(s));
  // An opened drawer takes the focus, so the keyboard lands in it.
  createEffect(() => {
    if (!props.open || !aside) return;
    (aside.querySelector<HTMLButtonElement>("button.is-active") ?? aside.querySelector("button"))?.focus();
  });
  return (
    <>
      <aside
        ref={aside}
        id="analytics-sidebar"
        class={`analytics__sidebar${props.open ? " is-open" : ""}`}
        aria-label={t("side.label")}
      >
        <div>
          <div class="side__group-label">{t("nav.sources")}</div>
          <For each={["all", ...present()] as SourceId[]}>
            {(id) => (
              <>
                <button
                  class={mark(props.source === id && props.account === null)}
                  type="button"
                  onClick={() => pick(() => props.onSource(id))}
                >
                  <span class={`side__dot ${id}`} />
                  {id === "all" ? t("side.all") : TOOL_NAMES[id as ProviderSource]}
                </button>
                <Show when={id === "claude" && accounts().length > 1}>
                  <For each={accounts()}>
                    {(entry) => (
                      <button
                        class={`${mark(props.source === "claude" && props.account === accountOf(entry))} side__btn--account`}
                        type="button"
                        onClick={() => pick(() => props.onSource("claude", accountOf(entry)))}
                      >
                        {accountLabel(entry) || t("accounts.default")}
                      </button>
                    )}
                  </For>
                </Show>
              </>
            )}
          </For>
          <For each={absent()}>
            {(id, i) => (
              <button
                class={`side__btn is-absent${i() === 0 ? " is-first-absent" : ""}`}
                type="button"
                title={t("side.absent", { tool: TOOL_NAMES[id] })}
                onClick={() => pick(() => undefined, "sources")}
              >
                <span class="side__dot" />
                {TOOL_NAMES[id]}
              </button>
            )}
          </For>
        </div>

        <div>
          <div class="side__group-label">{t("side.views")}</div>
          <For each={views()}>
            {({ id }) => {
              const view: StartView = `analytics:${id}`;
              return (
                <div class={`side__row${pinned() === view ? " is-pinned" : ""}`} data-view={id}>
                  <button
                    class={mark(props.section === id)}
                    type="button"
                    onClick={() => pick(() => props.onSection(id))}
                  >
                    {viewName(id)}
                  </button>
                  <button
                    class="side__pin"
                    type="button"
                    aria-pressed={pinned() === view}
                    aria-label={t(pinned() === view ? "side.unpin" : "side.pin", { view: viewName(id) })}
                    title={t(pinned() === view ? "side.unpinHint" : "side.pinHint")}
                    onClick={() => clickPin(view)}
                  >
                    <PinIcon />
                  </button>
                </div>
              );
            }}
          </For>
        </div>
        <ShareTokai />
      </aside>
      {/* Dims the content under an open drawer; a click on it closes the drawer. */}
      <Show when={props.open}>
        <div class="analytics__scrim" aria-hidden="true" onClick={() => props.onPicked()} />
      </Show>
    </>
  );
}
