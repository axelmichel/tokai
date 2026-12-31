import { For } from "solid-js";
import { resizeFromCorner } from "../lib/analyticsCorners";

/** Corners to resize the window from, while they are cut round (shown by analytics-window.css). */
export default function AnalyticsCornerGrips() {
  return (
    <For each={["NorthWest", "NorthEast", "SouthWest", "SouthEast"] as const}>
      {(corner) => (
        <button
          type="button"
          class={`analytics__grip analytics__grip--${corner}`}
          tabIndex={-1}
          aria-hidden="true"
          data-no-drag
          onMouseDown={(event) => resizeFromCorner(event, corner)}
        />
      )}
    </For>
  );
}
