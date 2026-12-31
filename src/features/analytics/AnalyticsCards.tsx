import { type Accessor, For, type JSX, Show } from "solid-js";
import { compact, type ModelRow, modelName, type sum, type weekGrid } from "../../lib/history";
import type { Column } from "../../lib/historyColumns";
import { type RangeKey, rangeOf } from "../../lib/historyRanges";
import { t } from "../../lib/i18n";
import { type CardId, cardTitle, type Lane } from "../../lib/layout";
import type { AnalyticsSection, HourBucket, ProviderUsage, SourceId, UsageHistory } from "../../lib/types";
import "../../styles/layout.css";

import type { Series } from "../../lib/series";
import { ColumnChart, Heatmap, ModelsTable, ShareBar } from "./Charts";
import { type CardDragHost, startCardDrag } from "./cardDrag";
import { LimitsList } from "./LimitsList";
import LiveCard from "./LiveView";
import { type LongRange, LongRangeNote } from "./longRange";
import ResetLog from "./ResetLog";

export type CardData = {
  range: Accessor<RangeKey>;
  rangeText: Accessor<string>;
  long: LongRange;
  /** The buckets in range, of the picked source. */
  slice: Accessor<HourBucket[]>;
  totals: Accessor<ReturnType<typeof sum>>;
  models: Accessor<ModelRow[]>;
  cols: Accessor<Column[]>;
  /** The series the token charts split by: tools, and each Claude account when there are several. */
  shownSources: Accessor<Series[]>;
  source: Accessor<SourceId>;
  /** A Claude account picked in the sidebar (its folder key), or null. */
  account: Accessor<string | null>;
  shares: Accessor<{ series: Series; tokens: number }[]>;
  grid: Accessor<ReturnType<typeof weekGrid>>;
  providers: Accessor<ProviderUsage[]>;
  history: Accessor<UsageHistory | null>;
  now: Accessor<number>;
};

/** One card, wherever the layout puts it. */
export function cardFor(card: CardId, d: CardData): JSX.Element {
  switch (card) {
    case "stats":
      return (
        <div class="stat-grid">
          <StatTile
            label={t("stat.tokens", { range: d.rangeText() })}
            value={compact(d.totals().tokens)}
            detail={t("stat.tokensHint")}
          />
          <StatTile label={t("stat.requests")} value={compact(d.totals().requests)} detail={t("stat.requestsHint")} />
          <StatTile label={t("stat.cache")} value={compact(d.totals().cacheRead)} detail={t("stat.cacheHint")} />
          <StatTile
            label={t("stat.topModel")}
            value={d.models()[0] ? modelName(d.models()[0].model) : "–"}
            detail={
              d.models()[0] && d.totals().tokens > 0
                ? t("stat.topModelShare", { percent: Math.round((d.models()[0].tokens / d.totals().tokens) * 100) })
                : t("stat.none")
            }
          />
        </div>
      );
    case "tokens":
      return (
        <section class="card">
          <h2 class="card__title">{t(`chart.tokensBy.${rangeOf(d.range()).grain}`)}</h2>
          <ColumnChart cols={d.cols()} sources={d.shownSources()} />
          <Show when={rangeOf(d.range()).long}>
            <LongRangeNote
              long={d.long}
              range={d.range()}
              buckets={d.slice()}
              sources={[...new Set(d.shownSources().map((s) => s.source))]}
            />
          </Show>
        </section>
      );
    case "share":
      return (
        <Show when={d.source() === "all" && d.shares().length > 1}>
          <section class="card">
            <h2 class="card__title">{cardTitle("share")}</h2>
            <ShareBar parts={d.shares()} />
          </section>
        </Show>
      );
    case "top-models":
      return (
        <section class="card">
          <h2 class="card__title">{cardTitle("top-models")}</h2>
          <ModelsTable rows={d.models().slice(0, 6)} total={d.totals().tokens} series={d.shownSources()} compactView />
        </section>
      );
    case "heatmap":
      return (
        <section class="card">
          {/* Daily totals keep no hours, so a long range shows the widest one that has them. */}
          <h2 class="card__title">{rangeOf(d.range()).long ? t("chart.whenRecent") : cardTitle("heatmap")}</h2>
          <Heatmap grid={d.grid()} />
        </section>
      );
    case "limits-now":
      return (
        <section class="card">
          <h2 class="card__title">{cardTitle("limits-now")}</h2>
          <LimitsList providers={d.providers()} buckets={d.history()?.buckets} />
        </section>
      );
    case "models":
      return (
        <section class="card">
          <h2 class="card__title">{t("chart.modelsIn", { range: d.rangeText() })}</h2>
          <ModelsTable rows={d.models()} total={d.totals().tokens} series={d.shownSources()} />
        </section>
      );
    case "limits":
      return (
        <div class="limits-grid">
          <For each={d.providers()}>
            {(provider) => (
              <section class="card">
                <LimitsList providers={[provider]} buckets={d.history()?.buckets} />
              </section>
            )}
          </For>
          <Show when={!d.providers().length}>
            <p class="analytics__status">{t("limits.none")}</p>
          </Show>
        </div>
      );
    case "reset-log":
      return <ResetLog providers={d.providers()} source={d.source()} now={d.now()} />;
    default:
      return (
        <LiveCard
          card={card}
          providers={d.providers()}
          history={d.history()}
          now={d.now()}
          source={d.source()}
          account={d.account()}
        />
      );
  }
}

/**
 * A view's cards: full width on top, two columns (one when either is empty),
 * full width below. With `edit`, every lane shows (an empty one as a drop
 * zone) and each card can be dragged.
 */
export function Board(props: {
  view: AnalyticsSection;
  lanes: Record<Lane, CardId[]>;
  render: (card: CardId) => JSX.Element;
  edit?: CardDragHost;
}) {
  const shows = (lane: Lane) => Boolean(props.edit) || props.lanes[lane].length > 0;
  const split = () => shows("left") && shows("right");
  const lane = (id: Lane, extra = "") => (
    <Show when={shows(id)}>
      <div class={`stack${extra}`} data-lane={id}>
        <For each={props.lanes[id]}>
          {(card) => (
            <div
              class="board__item"
              data-card={card}
              data-title={cardTitle(card)}
              onPointerDown={(e) => props.edit && startCardDrag(e, card, props.edit)}
            >
              {props.render(card)}
            </div>
          )}
        </For>
        <Show when={props.edit && !props.lanes[id].length}>
          <div class="board__drop">{t(`layout.drop.${id}`)}</div>
        </Show>
      </div>
    </Show>
  );
  return (
    <div class={`board${props.edit ? " board--edit" : ""}`} data-board={props.view}>
      {lane("top", " board__lane")}
      <Show when={shows("left") || shows("right")}>
        <div class={`analytics__body${split() ? "" : " analytics__body--single"}`}>
          {lane("left")}
          {lane("right")}
        </div>
      </Show>
      {lane("bottom", " board__lane")}
    </div>
  );
}

function StatTile(props: { label: string; value: string; detail: string }) {
  return (
    <div class="card stat-tile">
      <div class="stat-tile__label">{props.label}</div>
      <div class="stat-tile__value">{props.value}</div>
      <div class="stat-tile__detail">{props.detail}</div>
    </div>
  );
}
