/**
 * The absolute local reset time: beside a blocked tool ("back at 18:25"), in the tray, and on hover
 * wherever a countdown shows (issue 155). Pure, so `node src/lib/resetClock.check.ts` can check it.
 */

import { t } from "./i18n.ts";
import { dateLocale } from "./language.ts";
import type { ResetGrant, UsageLimit } from "./types.ts";

const DAY = 86_400;

/** Clock time of `at` (unix seconds), in the user's locale, on a 24-hour clock (00:05, never 24:05). */
export function clockTime(at: number): string {
  return new Date(at * 1000).toLocaleTimeString(dateLocale(), { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
}

/** Some resets are reported a second early (05:59:59): to the nearest minute, as the clock shows it. */
const toMinute = (at: number) => Math.round(at / 60) * 60;

const sameDay = (at: number, now: number) => new Date(at * 1000).toDateString() === new Date(now * 1000).toDateString();

/**
 * Clock text for a reset: "18:25" later today, "Fri 18:25" within six days, "Dec 30" further
 * out (a monthly limit), where a weekday alone would not say which week.
 */
export function resetClock(resetsAt: number, now: number): string {
  const at = toMinute(resetsAt);
  const date = new Date(at * 1000);
  if (sameDay(at, now)) return clockTime(at);
  if (at - now < 6 * DAY) return `${date.toLocaleDateString(dateLocale(), { weekday: "short" })} ${clockTime(at)}`;
  return date.toLocaleDateString(dateLocale(), { month: "short", day: "numeric" });
}

/**
 * When a blocked limit is back: "at 18:25", "Fri 18:25", "Dec 30". Null when the reset is
 * unknown or already past: never an invented time.
 */
export function backWhen(backAt: number | null, now: number): string | null {
  if (backAt === null || backAt <= now) return null;
  const time = resetClock(backAt, now);
  return sameDay(toMinute(backAt), now) ? t("reset.at", { time }) : time;
}

/** The same as a hint: "back at 18:25", "back Fri 18:25", "back Dec 30". */
export function backAtClock(backAt: number | null, now: number): string | null {
  const when = backWhen(backAt, now);
  return when && t("reset.back", { when });
}

/** `resetClock` with the time of day on far dates too: "18:25", "Fri 18:25", "Dec 30, 18:25". */
export function resetTime(at: number, now: number): string {
  const clock = resetClock(at, now);
  const time = clockTime(toMinute(at));
  return clock.endsWith(time) ? clock : `${clock}, ${time}`;
}

/** A limit's reset time when it is known and still ahead; null otherwise, never a guess. */
export function limitResetTime(limit: Pick<UsageLimit, "resetsAt">, now: number): string | null {
  return limit.resetsAt && limit.resetsAt > now ? resetTime(limit.resetsAt, now) : null;
}

/** On hover over a limit: "Resets in 2d 4h · Fri 18:25". Nothing when the time is not known. */
export function resetTitle(limit: UsageLimit | undefined, now = Date.now() / 1000): string | undefined {
  const time = limit && limitResetTime(limit, now);
  return time ? `${t("reset.in", { time: limit.resetsIn })} · ${time}` : undefined;
}

/** On hover over limit resets: when the soonest one still ahead expires, "Expires Dec 30, 18:25". */
export function expiryTitle(
  resets: readonly Pick<ResetGrant, "expiresAt">[] | undefined,
  now = Date.now() / 1000,
): string | undefined {
  const ahead = (resets ?? []).map((r) => r.expiresAt).filter((at) => at > now);
  return ahead.length ? t("reset.expires", { time: resetTime(Math.min(...ahead), now) }) : undefined;
}
