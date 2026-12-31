import { Show } from "solid-js";
import { t } from "../lib/i18n";
import { limitPace } from "../lib/limitPace";
import type { UsageLimit } from "../lib/types";
import { usageTone } from "../lib/usageTone";
import "../styles/progress.css";

type ProgressBarProps = {
  usedPercent: number;
  tone?: "accent" | "semantic" | "muted";
  /** Share of the limit's window gone (0–1, `limitPace`): the even-pace mark. None without a known window. */
  pace?: number | null;
};

function toneFor(usedPercent: number, mode: "accent" | "semantic" | "muted"): string {
  if (mode === "muted") return "transparent";
  if (mode === "accent") return "var(--tokai-fill)";
  return usageTone(usedPercent);
}

export default function ProgressBar(props: ProgressBarProps) {
  // Accessors: a Solid component runs once, so plain values would freeze the bar.
  const clamped = () => Math.max(0, Math.min(100, props.usedPercent));
  const mode = () => props.tone ?? "accent";
  return (
    <div class="progress" role="progressbar" aria-valuenow={clamped()} aria-valuemin={0} aria-valuemax={100}>
      <div
        class="progress__fill"
        style={{
          width: `${clamped()}%`,
          "background-color": toneFor(clamped(), mode()),
        }}
      />
      <Show when={props.pace != null}>
        <span class="progress__tick" style={{ left: `${(props.pace ?? 0) * 100}%` }} title={t("panel.evenPace")} />
      </Show>
    </div>
  );
}

/** A limit's bar: colored by level, with the even-pace mark when its window is known. */
export function LimitBar(props: { limit: UsageLimit }) {
  return <ProgressBar usedPercent={props.limit.usedPercent} tone="semantic" pace={limitPace(props.limit)?.elapsed} />;
}

/** A panel row's bar: muted with no figure, else like `LimitBar` (the mark only when the row has its limit). */
export function MeterBar(props: { usedPercent: number | null; limit?: UsageLimit }) {
  return (
    <ProgressBar
      usedPercent={props.usedPercent ?? 0}
      tone={props.usedPercent == null ? "muted" : "semantic"}
      pace={props.limit ? limitPace(props.limit)?.elapsed : null}
    />
  );
}
