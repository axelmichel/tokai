// The moving parts of What's new and the update card: a drifting aurora in
// the tools' colors, a burst of tokens, a version odometer and a sigil per
// feature. Every element's resting style is its final frame, so with reduced
// motion (tokens.css turns animations off) everything simply shows.
import { For, Index } from "solid-js";
import { t } from "../../lib/i18n";

/** Tool colors, in the order the charts use them. */
const SERIES = ["claude", "codex", "cursor", "opencode", "agy"] as const;
const series = (id: string) => `var(--series-${id})`;

/** A small, stable hash: the same text always draws the same picture. */
function hash(text: string): number {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
  return h >>> 0;
}

/** Deterministic random numbers in [0, 1) from a seed (mulberry32). */
function random(seed: number): () => number {
  let state = seed || 1;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Slow color clouds behind the content. */
export function Aurora() {
  return (
    <div class="fx-aurora" aria-hidden="true">
      <For each={["claude", "cursor", "codex", "agy"]}>
        {(id, i) => <span class={`fx-aurora__blob fx-aurora__blob--${i()}`} style={{ "--c": series(id) }} />}
      </For>
    </div>
  );
}

/** Tokens flying out of the middle, once. `delay` in ms. */
export function Burst(props: { count?: number; delay?: number; spread?: number }) {
  const rand = random(7);
  const parts = Array.from({ length: props.count ?? 34 }, (_, i) => {
    const angle = (i / (props.count ?? 34)) * Math.PI * 2 + rand() * 0.4;
    const dist = (props.spread ?? 110) * (0.55 + rand() * 0.6);
    return {
      x: `${Math.cos(angle) * dist}px`,
      y: `${Math.sin(angle) * dist}px`,
      c: series(SERIES[i % SERIES.length]),
      s: `${3 + Math.round(rand() * 4)}px`,
      d: `${(props.delay ?? 0) + Math.round(rand() * 120)}ms`,
      r: rand() > 0.5 ? "50%" : "2px",
    };
  });
  return (
    <div class="fx-burst" aria-hidden="true">
      <For each={parts}>
        {(p) => (
          <span
            class="fx-burst__p"
            style={{ "--x": p.x, "--y": p.y, "--c": p.c, "--s": p.s, "--d": p.d, "border-radius": p.r }}
          />
        )}
      </For>
    </div>
  );
}

/**
 * A version that rolls into place digit by digit, like an odometer: each
 * changed part spins up from the old version's digits.
 */
export function Odometer(props: { from: string | null; to: string; delay?: number }) {
  const cells = () => {
    const to = props.to.split(".");
    const from = (props.from ?? "").split(".");
    const out: { digit?: number[]; text?: string; dur: string; delay: string }[] = [];
    let place = 0;
    to.forEach((part, seg) => {
      if (seg) out.push({ text: ".", dur: "0s", delay: "0s" });
      const old = (from[seg] ?? "0").padStart(part.length, "0").slice(-part.length);
      const changed = old !== part;
      [...part].forEach((ch, i) => {
        const target = Number(ch);
        const start = Number(old[i]) || 0;
        const spins = changed ? 1 : 0;
        const steps = ((target - start + 10) % 10) + spins * 10;
        const digits = Array.from({ length: steps + 1 }, (_, k) => (start + k) % 10);
        place++;
        out.push({ digit: digits, dur: `${900 + place * 140}ms`, delay: `${props.delay ?? 0}ms` });
      });
    });
    return out;
  };
  return (
    <span class="fx-odo" role="img" aria-label={t("whatsNew.version", { version: props.to })}>
      <Index each={cells()}>
        {(cell) =>
          cell().text ? (
            <span class="fx-odo__dot" aria-hidden="true">
              {cell().text}
            </span>
          ) : (
            <span class="fx-odo__col" aria-hidden="true">
              <span
                class="fx-odo__strip"
                style={{
                  "--n": String((cell().digit?.length ?? 1) - 1),
                  "--dur": cell().dur,
                  "--delay": cell().delay,
                }}
              >
                <Index each={cell().digit}>{(d) => <span>{d()}</span>}</Index>
              </span>
            </span>
          )
        }
      </Index>
    </span>
  );
}

const KEYWORDS: [RegExp, string][] = [
  [/claude|anthropic|console/i, "claude"],
  [/codex|chatgpt|openai/i, "codex"],
  [/cursor/i, "cursor"],
  [/opencode/i, "opencode"],
  [/antigravity|\bagy\b/i, "agy"],
];

/** The colors a feature is about: its tools' colors, or all of them. */
function paletteFor(text: string): string[] {
  const found = KEYWORDS.filter(([re]) => re.test(text)).map(([, id]) => series(id));
  return found.length ? found : SERIES.map(series);
}

/**
 * A feature's sigil: rings and arcs like Tokai's usage meters, drawn from the
 * feature's text, so every feature has its own picture and keeps it.
 */
export function Sigil(props: { seed: string; label: string; size?: number }) {
  const rings = () => {
    const rand = random(hash(props.seed));
    const palette = paletteFor(props.seed);
    const count = 4 + Math.floor(rand() * 3);
    return Array.from({ length: count }, (_, i) => ({
      r: 26 + i * 9 + Math.round(rand() * 3),
      len: 18 + Math.round(rand() * 64),
      rot: Math.round(rand() * 360),
      w: i === count - 1 ? 2 : 2.5 + Math.round(rand() * 3),
      color: palette[(i + Math.floor(rand() * palette.length)) % palette.length],
      dotted: rand() > 0.72,
      dur: `${22 + Math.round(rand() * 40)}s`,
      dir: i % 2 ? "reverse" : "normal",
      delay: `${120 + i * 90}ms`,
      orbit: rand() > 0.55,
    }));
  };
  return (
    <svg class="fx-sigil" viewBox="0 0 160 160" width={props.size ?? 150} height={props.size ?? 150} aria-hidden="true">
      <defs>
        <radialGradient id="fx-core">
          <stop offset="0%" stop-color="var(--tokai-fg)" stop-opacity="0.95" />
          <stop offset="100%" stop-color="var(--tokai-accent)" stop-opacity="0" />
        </radialGradient>
      </defs>
      <circle class="fx-sigil__core" cx="80" cy="80" r="18" fill="url(#fx-core)" />
      <For each={rings()}>
        {(ring) => (
          <g class="fx-sigil__spin" style={{ "--dur": ring.dur, "animation-direction": ring.dir }}>
            <circle class="fx-sigil__track" cx="80" cy="80" r={ring.r} />
            <circle
              class={`fx-sigil__arc${ring.dotted ? " is-dotted" : ""}`}
              cx="80"
              cy="80"
              r={ring.r}
              pathLength="100"
              transform={`rotate(${ring.rot} 80 80)`}
              style={{
                stroke: ring.color,
                "stroke-width": String(ring.w),
                "--len": String(ring.len),
                "--delay": ring.delay,
              }}
            />
            {ring.orbit && (
              <circle class="fx-sigil__moon" cx={80 + ring.r} cy="80" r="2.6" style={{ fill: ring.color }} />
            )}
          </g>
        )}
      </For>
      <text class="fx-sigil__label" x="80" y="80" text-anchor="middle" dominant-baseline="central">
        {props.label}
      </text>
    </svg>
  );
}
