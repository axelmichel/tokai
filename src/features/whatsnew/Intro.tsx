import { For, Show } from "solid-js";
import { t } from "../../lib/i18n";
import { Branded } from "./Branded";
import { Burst, Odometer } from "./fx";

const SERIES = ["claude", "cursor", "codex", "agy", "opencode"];

/**
 * What's new opens here: a ring in the tools' colors closes round the
 * version, which rolls up from the one before it, and tokens burst out.
 */
export default function Intro(props: {
  from: string | null;
  to: string;
  /** False until the window shows; the animations wait for it. */
  live: boolean;
  loading: boolean;
  summary: string;
  onStart: () => void;
}) {
  return (
    <div class="wn-intro">
      <div class="wn-intro__orb">
        <svg class="wn-intro__ring" viewBox="0 0 200 200" aria-hidden="true">
          <defs>
            <linearGradient id="wn-ring" x1="0" y1="0" x2="1" y2="1">
              <For each={SERIES}>
                {(id, i) => <stop offset={`${i() * 25}%`} style={{ "stop-color": `var(--series-${id})` }} />}
              </For>
            </linearGradient>
          </defs>
          <circle class="wn-intro__track" cx="100" cy="100" r="84" />
          <circle class="wn-intro__glow" cx="100" cy="100" r="84" pathLength="100" transform="rotate(-90 100 100)" />
          <circle class="wn-intro__arc" cx="100" cy="100" r="84" pathLength="100" transform="rotate(-90 100 100)" />
        </svg>
        <Show when={props.live}>
          <Burst delay={1150} spread={150} count={40} />
        </Show>
        <div class="wn-intro__center">
          <span class="wn-intro__kicker">{t(props.from ? "whatsNew.updatedTo" : "whatsNew.youreOn")}</span>
          <Show when={props.live}>
            <Odometer from={props.from} to={props.to} delay={250} />
          </Show>
        </div>
      </div>
      <h1 class="wn-intro__title">
        <Branded text="whatsNew.title" />
      </h1>
      <p class="wn-intro__sub" aria-live="polite">
        {props.summary}
      </p>
      <button type="button" class="wn-cta" onClick={() => props.onStart()} disabled={props.loading}>
        {t(props.loading ? "whatsNew.moment" : "whatsNew.tour")}
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
          <path
            d="M3 8h9M8.5 4.5 12 8l-3.5 3.5"
            fill="none"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
          />
        </svg>
      </button>
    </div>
  );
}
