import { For, Show } from "solid-js";
import { ModelMark } from "../../components/icons";
import { withAccount } from "../../lib/accounts";
import { projectLimit, runOutText } from "../../lib/burn";
import { limitPace } from "../../lib/limitPace";
import { TOOL_NAMES } from "../../lib/sessions";
import type { HourBucket, ProviderUsage, ResetGrant, SourceId, UsageLimit } from "../../lib/types";
import { staleLabel } from "../../lib/usageRows";
import { usageTone } from "../../lib/usageTone";

type ProviderSource = Exclude<SourceId, "all">;
const NAMES: Record<ProviderSource, string> = TOOL_NAMES;

function until(unixSecs: number): string {
  const delta = unixSecs - Date.now() / 1000;
  if (delta <= 0) return "now";
  const days = Math.floor(delta / 86_400);
  const hours = Math.floor((delta % 86_400) / 3600);
  if (days > 0) return `${days}d ${hours}h`;
  return `${hours}h ${Math.floor((delta % 3600) / 60)}m`;
}

/** Live limits per provider: a meter per limit with an even-pace tick, resets as expiry bars, values last. */
export function LimitsList(props: { providers: ProviderUsage[]; buckets?: HourBucket[] }) {
  return (
    <div class="limits">
      <For each={props.providers}>
        {(provider) => (
          <div class="limits__provider">
            <div class="limits__head">
              <ModelMark source={provider.source} />
              <span class="limits__name">{withAccount(NAMES[provider.source], provider)}</span>
              <Show when={provider.plan && provider.plan !== "Unavailable"}>
                <span class="limits__plan">{provider.plan}</span>
              </Show>
              <Show when={staleLabel(provider.fetchedAt)}>{(label) => <span class="usage-stale">{label()}</span>}</Show>
            </div>
            <Show when={provider.status === "error" || (!provider.limits.length && !(provider.info ?? []).length)}>
              <p class="limits__note">{provider.note}</p>
            </Show>
            <For each={provider.limits}>
              {(limit) => (
                <LimitMeter
                  limit={limit}
                  runOut={runOutText(
                    projectLimit(provider, limit, props.buckets ?? [], Date.now() / 1000),
                    Date.now() / 1000,
                  )}
                />
              )}
            </For>
            <For each={provider.resets ?? []}>{(grant) => <ResetMeter grant={grant} />}</For>
            <For
              each={(provider.info ?? []).filter((row) => !(provider.resets?.length && row.label === "Limit resets"))}
            >
              {(row) => (
                <div class="limits__value">
                  <span>{row.label}</span>
                  <strong>{row.detail}</strong>
                </div>
              )}
            </For>
          </div>
        )}
      </For>
      <Show when={!props.providers.length}>
        <p class="limits__note">No connected provider for this source.</p>
      </Show>
    </div>
  );
}

function LimitMeter(props: { limit: UsageLimit; runOut: string | null }) {
  const p = () => limitPace(props.limit);
  const reset = () =>
    props.limit.resetsIn && !["n/a", "unknown"].includes(props.limit.resetsIn)
      ? props.limit.resetsIn === "monthly"
        ? "resets monthly"
        : `resets in ${props.limit.resetsIn}`
      : "";
  return (
    <div class="limit">
      <div class="limit__top">
        <span class="limit__label">{props.limit.label}</span>
        <span class="limit__pct">{props.limit.usedPercent}%</span>
      </div>
      <span class="meter" role="img" aria-label={`${props.limit.label} ${props.limit.usedPercent}% used`}>
        <span
          class="meter__fill"
          style={{
            width: `${Math.min(100, props.limit.usedPercent)}%`,
            background: usageTone(props.limit.usedPercent),
          }}
        />
        <Show when={p()}>
          {(pc) => <span class="meter__tick" style={{ left: `${pc().elapsed * 100}%` }} title="Even pace" />}
        </Show>
      </span>
      <div class="limit__meta">
        <span>{props.limit.detail ?? reset()}</span>
        <Show when={p()}>
          {(pc) => (
            <span class={pc().spent ? "limit__spent" : pc().ahead ? "limit__ahead" : ""}>
              {pc().spent ? "■ Limit reached · " : pc().ahead ? "▲ Ahead of pace · " : ""}
              {Math.round(pc().elapsed * 100)}% of window gone
            </span>
          )}
        </Show>
      </div>
      <Show when={p()?.ahead && props.runOut}>{(text) => <div class="limit__runout">{text()}</div>}</Show>
    </div>
  );
}

/** A limit reset drawn against its own lifetime: the bar fills as expiry nears. */
function ResetMeter(props: { grant: ResetGrant }) {
  const spent = () => {
    const g = props.grant;
    if (!g.grantedAt || g.expiresAt <= g.grantedAt) return null;
    const now = Date.now() / 1000;
    return Math.min(1, Math.max(0, (now - g.grantedAt) / (g.expiresAt - g.grantedAt)));
  };
  return (
    <div class="limit">
      <div class="limit__top">
        <span class="limit__label" title={props.grant.title}>
          Limit reset{props.grant.count > 1 ? ` ×${props.grant.count}` : ""}
        </span>
        <span class="limit__pct">expires in {until(props.grant.expiresAt)}</span>
      </div>
      <Show when={spent() !== null}>
        <span
          class="meter"
          role="img"
          aria-label={`${props.grant.title}, ${Math.round(spent()! * 100)}% of its time gone`}
        >
          <span class="meter__fill" style={{ width: `${spent()! * 100}%`, background: usageTone(spent()! * 100) }} />
        </span>
      </Show>
      <div class="limit__meta">
        <span class="limit__grant">{props.grant.title}</span>
      </div>
    </div>
  );
}
