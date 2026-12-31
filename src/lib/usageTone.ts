export type UsageLevel = "good" | "warn" | "bad";

/** How full a limit is: good under 50%, warn from 50%, bad from 80%. The panel's bars and the tray card's limit rows; the rings themselves follow pace (`paceTone`). */
export function usageLevel(usedPercent: number): UsageLevel {
  if (usedPercent >= 80) return "bad";
  if (usedPercent >= 50) return "warn";
  return "good";
}

/** Quota color: green under 50%, yellow from 50%, red from 80%. */
export function usageTone(usedPercent: number): string {
  return `var(--tokai-${usageLevel(usedPercent)})`;
}
