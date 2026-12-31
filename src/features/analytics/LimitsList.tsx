import { For, Show } from "solid-js";
import DashboardLink from "../../components/DashboardLink";
import { ModelMark } from "../../components/icons";
import { withAccount } from "../../lib/accounts";
import { projectLimit, runOutText } from "../../lib/burn";
import { detailText, labelText, t, whyText } from "../../lib/i18n";
import { limitPace } from "../../lib/limitPace";
import { expiryTitle, resetTitle } from "../../lib/resetClock";
import { TOOL_NAMES } from "../../lib/sessions";
import type { HourBucket, ProviderUsage, ResetGrant, SourceId, UsageLimit } from "../../lib/types";
import { rowDetail, staleLabel } from "../../lib/usageRows";
import { usageTone } from "../../lib/usageTone";

type ProviderSource = Exclude<SourceId, "all">;
const NAMES: Record<ProviderSource, string> = TOOL_NAMES;

function expiresText(unixSecs: number): string {
  const delta = unixSecs - Date.now() / 1000;
  if (delta <= 0) return t("limits.expiresNow");
  const days = Math.floor(delta / 86_400);
  const hours = Math.floor((delta % 86_400) / 3600);
  const minutes = Math.floor((delta % 3600) / 60);
  return t("limits.expires", { time: days > 0 ? `${days}d ${hours}h` : `${hours}h ${minutes}m` });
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
              <DashboardLink source={provider.source} />
            </div>
            <Show when={provider.status === "error" || (!provider.limits.length && !(provider.info ?? []).length)}>
              <p class="limits__note">{whyText(provider.note ?? "")}</p>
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
                  <span>{labelText(row.label)}</span>
                  <strong>{rowDetail(row)}</strong>
                </div>
              )}
            </For>
          </div>
        )}
      </For>
      <Show when={!props.providers.length}>
        <p class="limits__note">{t("limits.none")}</p>
      </Show>
    </div>
  );
}

function LimitMeter(props: { limit: UsageLimit; runOut: string | null }) {
  const p = () => limitPace(props.limit);
  const reset = () =>
    props.limit.resetsIn && !["n/a", "unknown"].includes(props.limit.resetsIn)
      ? props.limit.resetsIn === "monthly"
        ? t("limits.resetsMonthly")
        : t("detail.resetsIn", { time: props.limit.resetsIn })
      : "";
  return (
    <div class="limit" data-tip={resetTitle(props.limit)}>
      <div class="limit__top">
        <span class="limit__label">{labelText(props.limit.label)}</span>
        <span class="limit__pct">{props.limit.usedPercent}%</span>
      </div>
      <span
        class="meter"
        role="img"
        aria-label={t("limits.used", { limit: labelText(props.limit.label), percent: props.limit.usedPercent })}
      >
        <span
          class="meter__fill"
          style={{
            width: `${Math.min(100, props.limit.usedPercent)}%`,
            background: usageTone(props.limit.usedPercent),
          }}
        />
        <Show when={p()}>
          {(pc) => <span class="meter__tick" style={{ left: `${pc().elapsed * 100}%` }} title={t("panel.evenPace")} />}
        </Show>
      </span>
      <div class="limit__meta">
        <span>{props.limit.detail ? detailText(props.limit.detail) : reset()}</span>
        <Show when={p()}>
          {(pc) => (
            <span class={pc().spent ? "limit__spent" : pc().ahead ? "limit__ahead" : ""}>
              {pc().spent ? `■ ${t("limit.reached")} · ` : pc().ahead ? `▲ ${t("limits.ahead")} · ` : ""}
              {t("limits.elapsed", { percent: Math.round(pc().elapsed * 100) })}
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
        <span class="limit__label" title={labelText(props.grant.title)}>
          {t("label.limitReset")}
          {props.grant.count > 1 ? ` ×${props.grant.count}` : ""}
        </span>
        <span class="limit__pct" data-tip={expiryTitle([props.grant])}>
          {expiresText(props.grant.expiresAt)}
        </span>
      </div>
      <Show when={spent() !== null}>
        <span
          class="meter"
          role="img"
          aria-label={t("limits.grantChart", {
            title: labelText(props.grant.title),
            percent: Math.round(spent()! * 100),
          })}
        >
          <span class="meter__fill" style={{ width: `${spent()! * 100}%`, background: usageTone(spent()! * 100) }} />
        </span>
      </Show>
      <div class="limit__meta">
        <span class="limit__grant">{labelText(props.grant.title)}</span>
      </div>
    </div>
  );
}
