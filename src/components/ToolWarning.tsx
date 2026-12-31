import { Show } from "solid-js";
import { spanText } from "../lib/burn";
import { labelText, t } from "../lib/i18n";
import { backAtClock, backWhen } from "../lib/resetClock";
import { trayRing } from "../lib/trayRings";
import type { ProviderUsage } from "../lib/types";
import { blockedNow } from "../lib/useFirst";
import "../styles/attention.css";

/**
 * "Limit reached" beside a tool's name on the All tab, while the tool cannot be used: its main
 * limit or a whole-tool limit is spent. The same rule as the tray ring's badge (`trayRing`);
 * hover says which limit and when it comes back. A full side pool never shows it.
 * With a known reset, the mark also says when usage is available again ("back at 18:25").
 * Worked out in an accessor, so a refresh that moves the reset updates the text.
 */
export default function ToolWarning(props: { provider: ProviderUsage | undefined }) {
  const flag = () => {
    const provider = props.provider;
    if (!provider) return null;
    const now = Date.now() / 1000;
    if (!trayRing(provider, now)?.alert) return null;
    const blocked = blockedNow(provider, now);
    const limit = labelText(blocked?.label ?? "");
    const backAt = blocked?.backAt ?? null;
    const when = backWhen(backAt, now);
    // "Weekly limit reached, back in 2h 52m (at 18:25)": the countdown and the clock, "back" once.
    const title =
      when && backAt
        ? t("limit.reachedOfBack", { limit, time: spanText(backAt - now), when })
        : t("limit.reachedOf", { limit });
    return { back: backAtClock(backAt, now), title };
  };
  return (
    <Show when={flag()}>
      {(f) => (
        <span class="tool-flag" data-tip={f().title}>
          {f().back ? t("limit.reachedBack", { back: f().back ?? "" }) : t("limit.reached")}
        </span>
      )}
    </Show>
  );
}
