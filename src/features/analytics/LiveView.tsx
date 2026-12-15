import { createMemo, Show } from "solid-js";
import { liveView } from "../../lib/burn";
import type { ProviderUsage, SourceId, UsageHistory } from "../../lib/types";
import ActiveAgents from "./ActiveAgents";
import AgentPeaks from "./AgentPeaks";
import BurnGauge from "./BurnGauge";
import QuotaCard from "./QuotaChart";
import "../../styles/live.css";

type LiveCardProps = {
  card: "burn" | "weekly-quota" | "active-agents" | "agent-peaks";
  providers: ProviderUsage[];
  history: UsageHistory | null;
  /** Milliseconds, ticks every 30 s. */
  now: number;
  /** The tool picked in the sidebar, or all. */
  source: SourceId;
  /** A Claude account picked under it (its folder key), or null. */
  account: string | null;
};

/** One card of the live picture of the plan: burn-rate gauge, weekly quota chart, active agents or agent peaks. */
export default function LiveCard(props: LiveCardProps) {
  // All sources draws one weekly calendar; a monthly limit is named under it and stays in the burn picker.
  const view = createMemo(() => liveView(props.providers, props.source === "all"));
  const every = createMemo(() => liveView(props.providers, false).chart);
  const nowSecs = () => props.now / 1000;
  const buckets = () => props.history?.buckets ?? [];
  return (
    <section class="card">
      <Show when={props.card === "burn"}>
        <BurnGauge weeklies={every()} buckets={buckets()} now={nowSecs()} />
      </Show>
      <Show when={props.card === "weekly-quota"}>
        <QuotaCard
          weeklies={view().chart}
          offChart={view().offChart}
          split={props.source !== "all"}
          buckets={buckets()}
          now={nowSecs()}
        />
      </Show>
      <Show when={props.card === "active-agents"}>
        <ActiveAgents source={props.source} account={props.account} now={props.now} providers={props.providers} />
      </Show>
      <Show when={props.card === "agent-peaks"}>
        <AgentPeaks activity={props.history?.activity ?? []} now={nowSecs()} />
      </Show>
    </section>
  );
}
