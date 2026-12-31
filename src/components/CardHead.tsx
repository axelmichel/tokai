import { Show } from "solid-js";
import { t } from "../lib/i18n";
import type { ProviderUsage, SourceId } from "../lib/types";
import DashboardLink from "./DashboardLink";
import { ModelMark } from "./icons";
import ToolWarning from "./ToolWarning";

type Tool = Exclude<SourceId, "all">;

/** An All card's heading: the name opens the tool's tab, the globe its own page in the browser. */
export default function CardHead(props: {
  card: { source: Tool; name: string; checking: boolean };
  provider: ProviderUsage | undefined;
  /** The tool to use first: its name carries the "Use now" mark. */
  first: boolean;
  /** `entry` is the provider id, so a Claude account's card opens that account. */
  onOpen: (source: Tool, entry?: string) => void;
}) {
  return (
    <div class="usage-card__top">
      <button
        type="button"
        class="usage-card__head"
        data-first={props.first}
        title={t("panel.openTab", { tool: props.card.name })}
        onClick={() => props.onOpen(props.card.source, props.provider?.id)}
      >
        <span class="usage-card__name" data-mark={t("useFirst.badge")}>
          {props.card.name}
        </span>
        <ToolWarning provider={props.provider} />
        <ModelMark source={props.card.source} />
      </button>
      <Show when={!props.card.checking}>
        <DashboardLink source={props.card.source} />
      </Show>
    </div>
  );
}
