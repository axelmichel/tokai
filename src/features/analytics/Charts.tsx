import { createMemo, createSignal, For, Show } from "solid-js";
import { ModelMark } from "../../components/icons";
import { type Column, compact, type ModelRow, modelName, seriesKey } from "../../lib/history";
import { type Series, seriesClass } from "../../lib/series";

/** Round a maximum up to 1, 2 or 5 times a power of ten, so gridlines land on clean values. */
function niceMax(max: number): number {
  if (max <= 0) return 1;
  const power = 10 ** Math.floor(Math.log10(max));
  for (const step of [1, 2, 5, 10]) {
    if (max <= step * power) return step * power;
  }
  return 10 * power;
}

/** Stacked columns by series (tool, or Claude account), one per hour or day. Hover or focus a column for its values. */
export function ColumnChart(props: { cols: Column[]; sources: Series[] }) {
  const [active, setActive] = createSignal<number | null>(null);
  const top = createMemo(() => niceMax(Math.max(0, ...props.cols.map((c) => c.total))));
  const ticks = createMemo(() => [top(), top() / 2, 0]);
  const empty = () => props.cols.every((c) => c.total === 0);

  return (
    <div class="col-chart">
      <Show when={props.sources.length > 1}>
        <div class="chart-legend">
          <For each={props.sources}>
            {(s) => (
              <span class="chart-legend__item">
                <span class={`chart-legend__swatch ${seriesClass(s)}`} />
                {s.name}
              </span>
            )}
          </For>
        </div>
      </Show>
      <Show when={!empty()} fallback={<p class="chart-empty">No tokens in this range.</p>}>
        <div class="col-chart__plot">
          <div class="col-chart__axis" aria-hidden="true">
            <For each={ticks()}>{(t) => <span>{compact(t)}</span>}</For>
          </div>
          <div class="col-chart__area">
            <div class="col-chart__grid" aria-hidden="true">
              <span />
              <span />
              <span />
            </div>
            <div class="col-chart__cols" role="list" aria-label="Tokens per column">
              <For each={props.cols}>
                {(col, i) => (
                  <div
                    class={`col-chart__col${active() === i() ? " is-active" : ""}`}
                    role="listitem"
                    aria-label={`${col.title}: ${compact(col.total)} tokens`}
                    onPointerEnter={() => setActive(i())}
                    onPointerLeave={() => setActive(null)}
                    onFocus={() => setActive(i())}
                    onBlur={() => setActive(null)}
                  >
                    <div class="col-chart__stack" style={{ height: `${(col.total / top()) * 100}%` }}>
                      <For each={props.sources}>
                        {(s) => (
                          <Show when={(col.bySource[s.key] ?? 0) > 0}>
                            <span
                              class={`col-chart__seg ${seriesClass(s)}`}
                              style={{ "flex-grow": col.bySource[s.key] }}
                            />
                          </Show>
                        )}
                      </For>
                    </div>
                    <Show when={active() === i()}>
                      <div class={`chart-tip${i() > props.cols.length * 0.6 ? " chart-tip--left" : ""}`}>
                        <div class="chart-tip__title">{col.title}</div>
                        <For each={props.sources}>
                          {(s) => (
                            <div class="chart-tip__row">
                              <span class={`chart-tip__key ${seriesClass(s)}`} />
                              <strong>{compact(col.bySource[s.key] ?? 0)}</strong>
                              <span>{s.name}</span>
                            </div>
                          )}
                        </For>
                        <Show when={props.sources.length > 1}>
                          <div class="chart-tip__row chart-tip__total">
                            <strong>{compact(col.total)}</strong>
                            <span>Total</span>
                          </div>
                        </Show>
                      </div>
                    </Show>
                  </div>
                )}
              </For>
            </div>
            <div class="col-chart__labels" aria-hidden="true">
              <For each={props.cols}>{(col) => <span>{col.label}</span>}</For>
            </div>
          </div>
        </div>
      </Show>
    </div>
  );
}

/** One whole (all tokens in range) split by series. */
export function ShareBar(props: { parts: { series: Series; tokens: number }[] }) {
  const total = () => props.parts.reduce((n, p) => n + p.tokens, 0) || 1;
  const pct = (tokens: number) => Math.round((tokens / total()) * 100);
  return (
    <div class="share">
      <div
        class="share__bar"
        role="img"
        aria-label={props.parts.map((p) => `${p.series.name} ${pct(p.tokens)}%`).join(", ")}
      >
        <For each={props.parts}>
          {(part) => (
            <span
              class={`share__part ${seriesClass(part.series)}`}
              style={{ "flex-grow": part.tokens }}
              title={`${part.series.name}: ${compact(part.tokens)} tokens (${pct(part.tokens)}%)`}
            >
              <Show when={pct(part.tokens) >= 12}>{pct(part.tokens)}%</Show>
            </span>
          )}
        </For>
      </div>
      <div class="chart-legend">
        <For each={props.parts}>
          {(part) => (
            <span class="chart-legend__item">
              <span class={`chart-legend__swatch ${seriesClass(part.series)}`} />
              {part.series.name}
              <span class="chart-legend__value">{compact(part.tokens)}</span>
            </span>
          )}
        </For>
      </div>
    </div>
  );
}

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/** Tokens by weekday and hour, one blue ramp from quiet to busy. */
export function Heatmap(props: { grid: number[][] }) {
  const [readout, setReadout] = createSignal<string | null>(null);
  const max = createMemo(() => Math.max(0, ...props.grid.flat()));
  const level = (v: number) => (v <= 0 || max() === 0 ? 0 : Math.min(5, Math.ceil((v / max()) * 5)));
  return (
    <div class="heat">
      <Show when={max() > 0} fallback={<p class="chart-empty">No activity in this range.</p>}>
        <div class="heat__grid" role="grid" aria-label="Tokens by weekday and hour">
          <For each={props.grid}>
            {(row, d) => (
              <div class="heat__row" role="row">
                <span class="heat__day">{WEEKDAYS[d()]}</span>
                <For each={row}>
                  {(value, h) => {
                    const text = () => `${WEEKDAYS[d()]} ${String(h()).padStart(2, "0")}:00 · ${compact(value)} tokens`;
                    return (
                      <span
                        class={`heat__cell heat-${level(value)}`}
                        role="gridcell"
                        tabIndex={value > 0 ? 0 : -1}
                        aria-label={text()}
                        onPointerEnter={() => setReadout(text())}
                        onPointerLeave={() => setReadout(null)}
                        onFocus={() => setReadout(text())}
                        onBlur={() => setReadout(null)}
                      />
                    );
                  }}
                </For>
              </div>
            )}
          </For>
          <div class="heat__row heat__hours" aria-hidden="true">
            <span class="heat__day" />
            <For each={Array.from({ length: 24 }, (_, h) => h)}>
              {(h) => <span class="heat__hour">{h % 6 === 0 ? String(h).padStart(2, "0") : ""}</span>}
            </For>
          </div>
        </div>
        <div class="heat__foot">
          <span class="heat__readout">{readout() ?? "Hover a cell for its total."}</span>
          <span class="heat__scale" aria-hidden="true">
            Less
            <For each={[1, 2, 3, 4, 5]}>{(n) => <span class={`heat__cell heat-${n}`} />}</For>
            More
          </span>
        </div>
      </Show>
    </div>
  );
}

/**
 * Tokens per model. With several Claude accounts a model has a row per account,
 * named after it and drawn in its shade (`series`: the chart's series).
 */
export function ModelsTable(props: { rows: ModelRow[]; total: number; series: Series[]; compactView?: boolean }) {
  const seriesOf = (row: ModelRow) => props.series.find((s) => s.key === seriesKey(row));
  const accountName = (row: ModelRow) => seriesOf(row)?.name.split(" · ")[1];
  return (
    <Show when={props.rows.length} fallback={<p class="chart-empty">No model usage in this range.</p>}>
      <table class="model-table">
        <thead>
          <tr>
            <th>Model</th>
            <th class="num">Requests</th>
            <Show when={!props.compactView}>
              <th class="num">Input</th>
              <th class="num">Output</th>
              <th class="num">Cache write</th>
              <th class="num">Cache read</th>
            </Show>
            <th class="num">Tokens</th>
            <th>Share</th>
          </tr>
        </thead>
        <tbody>
          <For each={props.rows}>
            {(row) => {
              const share = () => (props.total > 0 ? Math.round((row.tokens / props.total) * 100) : 0);
              return (
                <tr>
                  <td>
                    <div class="model-table__model" title={row.model}>
                      <ModelMark source={row.source} />
                      {modelName(row.model)}
                      <Show when={accountName(row)}>{(name) => <span class="account-label">{name()}</span>}</Show>
                    </div>
                  </td>
                  <td class="num">{compact(row.requests)}</td>
                  <Show when={!props.compactView}>
                    <td class="num">{compact(row.input)}</td>
                    <td class="num">{compact(row.output)}</td>
                    <td class="num">{compact(row.cacheWrite)}</td>
                    <td class="num">{compact(row.cacheRead)}</td>
                  </Show>
                  <td class="num">{compact(row.tokens)}</td>
                  <td>
                    <div class="model-table__bar-wrap">
                      <span class="meter meter--share">
                        <span
                          class={`meter__fill ${seriesClass(seriesOf(row) ?? { source: row.source, alt: 0 })}`}
                          style={{ width: `${share()}%` }}
                        />
                      </span>
                      <span class="model-table__bar-label">{share()}%</span>
                    </div>
                  </td>
                </tr>
              );
            }}
          </For>
        </tbody>
      </table>
    </Show>
  );
}
