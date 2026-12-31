import type { ResetWindow } from "../lib/types";

const HOUR = 3600;
const DAY = 24 * HOUR;

/** Browser preview only: made-up resets, with one Tokai did not see and one it last read days before. */
export function sampleResetLog(): ResetWindow[] {
  const now = Math.floor(Date.now() / 1000);
  // Source, limit, window, seconds until the next reset (as in usage.ts), and % used at each past reset; null: not seen.
  const limits: [ResetWindow["source"], string, number, number, (number | null)[]][] = [
    ["claude", "Weekly · all models", 7 * DAY, 3 * DAY + 4 * HOUR, [62, 71, 88, 100, null, 93, 79, 84, 96, 91]],
    ["claude", "Fable weekly", 7 * DAY, 3 * DAY + 4 * HOUR, [20, 34, 41, 52, null, 30, 47, 55, 38, 44]],
    ["claude", "Current Session", 5 * HOUR, 2 * HOUR, [35, 80, 64, 100, 22, 71, 48, 90, 55, 67, 100, 74]],
    ["codex", "Weekly limit", 7 * DAY, 2 * DAY, [12, 28, 45, 33, 51, 60]],
    ["cursor", "Cursor models", 30 * DAY, 18 * DAY, [58, 73, 81, 66]],
  ];
  return limits.flatMap(([source, label, windowSecs, next, used]) =>
    used.flatMap((usedPercent, i) => {
      if (usedPercent === null) return [];
      const resetsAt = now + next - (used.length - i) * windowSecs;
      const early = label === "Weekly limit" && i === 3;
      return [{ source, label, resetsAt, windowSecs, usedPercent, seenAt: resetsAt - (early ? 2 * DAY : 200) }];
    }),
  );
}
