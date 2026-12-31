import { type JSX, Show } from "solid-js";
import { labelText, t } from "../lib/i18n";
import type { ProviderUsage, SourceId } from "../lib/types";
import { staleLabel } from "../lib/usageRows";
import DashboardLink from "./DashboardLink";

/**
 * A tool tab's first line: account type, plan, API, the Claude account picker
 * (`children`), the age of old figures, and the tool's own page.
 */
export default function AccountRow(props: {
  source: Exclude<SourceId, "all">;
  identity: { type: string | null; option: string | null; hasApi: boolean };
  provider: ProviderUsage | undefined;
  children?: JSX.Element;
}) {
  return (
    <div class="panel__account-row">
      <div class="panel__identity">
        <Show when={props.identity.type && props.identity.option}>
          <span class="panel__identity-type">{labelText(props.identity.type ?? "")}</span>
        </Show>
        <Show when={props.identity.option}>
          <span class={`panel__badge panel__badge--${props.source === "claude" ? "plan" : props.source}`}>
            {props.identity.option}
          </span>
        </Show>
        <Show when={props.identity.type && !props.identity.option}>
          <span class={`panel__badge panel__badge--${props.identity.type === "API" ? "api" : "type"}`}>
            {labelText(props.identity.type ?? "")}
          </span>
        </Show>
        <Show when={props.identity.hasApi}>
          <span class="panel__badge panel__badge--api">API</span>
        </Show>
      </div>
      {props.children}
      <Show when={staleLabel(props.provider?.fetchedAt, Date.now(), props.provider?.status === "error")}>
        {(label) => (
          <span class="usage-stale" title={t("panel.lastFigures")}>
            {label()}
          </span>
        )}
      </Show>
      <DashboardLink source={props.source} />
    </div>
  );
}
