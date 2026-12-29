import { decimal } from "../../lib/language";

/** The burn figures as both gauges write them: %/h, and times the sustainable pace. */
export const ratePercent = (n: number) => decimal(n, n >= 10 ? 1 : 2);
export const paceTimes = (n: number) => decimal(n, n >= 10 ? 0 : 1);
