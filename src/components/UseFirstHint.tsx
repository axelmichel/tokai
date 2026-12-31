import { createMemo, Show } from "solid-js";
import { withAccount } from "../lib/accounts";
import { tAround } from "../lib/i18n";
import { openAnalyticsOn } from "../lib/layout";
import type { UsageSnapshot } from "../lib/types";
import { orderByUseFirst, type UseFirst, useFirstNext, useFirstPlan, useFirstTitle } from "../lib/useFirst";
import { readUseFirst } from "../lib/useFirstPrefs";
import { ModelMark } from "./icons";

const NAMES: Record<UseFirst["source"], string> = {
  claude: "Claude",
  codex: "Codex",
  cursor: "Cursor",
  opencode: "OpenCode",
  agy: "Antigravity",
};

/**
 * The All tab's suggestion, worked out again with each snapshot so the
 * countdown is as fresh as the figures. Settings → Layout turns it on or off;
 * the panel is rebuilt when Analytics closes, so reading those once is enough.
 */
export function createUseFirst(props: { snapshot: UsageSnapshot; savedAt: number | null }) {
  const prefs = readUseFirst();
  return createMemo(() => {
    const now = Math.floor(Date.now() / 1000);
    const plan = prefs.hint ? useFirstPlan(props.snapshot.providers, now) : { order: [], next: null };
    const order = plan.order;
    // Shown once every tool has answered and the figures are this launch's.
    const settled = !props.snapshot.pending?.length && props.savedAt === null;
    return {
      now,
      first: settled ? (order[0] ?? null) : null,
      /** "Next: Claude", or "Next: Codex, back in 2h" when no other tool is usable now. */
      next: settled ? useFirstNext(plan, now) : null,
      /** The All tab's cards: suggested tools first when Settings asks for it. */
      arrange: (keys: string[]) => (prefs.hint && prefs.sort ? orderByUseFirst(keys, order) : keys),
    };
  });
}

/**
 * "Use Codex now ›" with "Next: Cursor" under it (issue 166): which tool now, which next.
 * The figures are on the cards; the limit, a nearly full side pool and the estimate are
 * in the tooltip. Opens Analytics → Limits.
 */
export default function UseFirstHint(props: {
  hint: { first: UseFirst | null; next: string | null; now: number };
  onOpenAnalytics: () => void;
}) {
  const open = () => {
    openAnalyticsOn("limits");
    props.onOpenAnalytics();
  };
  return (
    <Show when={props.hint.first}>
      {(item) => (
        <button
          type="button"
          class="use-first"
          title={useFirstTitle(item(), props.hint.now)}
          onClick={open}
          data-no-drag
        >
          <ModelMark source={item().source} />
          <span class="use-first__text">
            <span class="use-first__lead">
              {tAround("useFirst.lead", "tool")[0]}
              <strong>{withAccount(NAMES[item().source], item())}</strong>
              {tAround("useFirst.lead", "tool")[1]}
            </span>
            <Show when={props.hint.next}>{(next) => <span class="use-first__next">{next()}</span>}</Show>
          </span>
          <span class="use-first__chevron" aria-hidden="true">
            ›
          </span>
        </button>
      )}
    </Show>
  );
}
