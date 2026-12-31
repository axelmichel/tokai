/**
 * Self-check for the absolute reset clock. Run: `node src/lib/resetClock.check.ts`.
 * Patterns, not exact strings, where the text follows the locale.
 */
import { backAtClock, clockTime, expiryTitle, resetClock, resetTime, resetTitle } from "./resetClock.ts";

const failures: string[] = [];
const assert = (ok: unknown, msg: string) => void (ok || failures.push(msg));

const DAY = 86_400;
// Local noon, so a reset later today is later than `now` but the same day.
const noon = new Date(2026, 11, 10, 12, 0, 0).getTime() / 1000;
const clock = (at: number) => clockTime(at);

// A reset later today: the time only, no weekday.
assert(resetClock(noon + 3600, noon) === clock(noon + 3600), "a reset later today has no weekday");
// A reset tomorrow: the time after a weekday (any language).
const tomorrow = noon + DAY;
const tomorrowText = resetClock(tomorrow, noon);
assert(
  tomorrowText.endsWith(` ${clock(tomorrow)}`) && tomorrowText.length > clock(tomorrow).length + 1,
  `a reset not today is prefixed with a weekday: ${tomorrowText}`,
);
// Three weeks out (a monthly limit): the date, no clock, so it cannot be read as next week.
const far = noon + 19 * DAY;
assert(!resetClock(far, noon).includes(clock(far)), `a reset weeks away shows its date: ${resetClock(far, noon)}`);
// Just after midnight is 00:05, never 24:05.
const midnight = new Date(2026, 11, 11, 0, 5, 0).getTime() / 1000;
assert(!clock(midnight).startsWith("24"), `just after midnight: ${clock(midnight)}`);
// A back time that is unknown or already past gives no clock.
assert(backAtClock(null, noon) === null, "an unknown back time has no clock");
assert(backAtClock(noon - 60, noon) === null, "a past back time has no clock");
// A future back time gives the hint: "back at" later today, "back" before a day or a date.
assert(backAtClock(noon + 3600, noon) === `back at ${clock(noon + 3600)}`, "later today: back at the clock");
assert(backAtClock(tomorrow, noon) === `back ${tomorrowText}`, "tomorrow: back and the day");

// issue 155: on hover, the time of day even weeks out, where `resetClock` gives the date alone.
assert(resetTime(noon + 3600, noon) === clock(noon + 3600), "hover: later today is the time alone");
assert(resetTime(tomorrow, noon) === tomorrowText, "hover: within the week is the weekday and time");
assert(resetTime(far, noon) === `${resetClock(far, noon)}, ${clock(far)}`, `hover: far out: ${resetTime(far, noon)}`);
// A reset reported a second early reads as the minute it means, day included.
const nextMidnight = new Date(2026, 11, 11, 0, 0, 0).getTime() / 1000;
assert(resetTime(noon + 3599, noon) === clock(noon + 3600), "12:59:59 reads 13:00");
assert(resetTime(nextMidnight - 1, noon) === resetTime(nextMidnight, noon), "23:59:59 is the next day's 00:00");
assert(!backAtClock(nextMidnight - 1, noon)?.startsWith("back at"), "23:59:59 is not later today");

const limit = { label: "Weekly", usedPercent: 10, resetsIn: "1d 0h", resetsAt: tomorrow };
assert(resetTitle(limit, noon) === `Resets in 1d 0h · ${tomorrowText}`, `both times: ${resetTitle(limit, noon)}`);
// No known reset, or one already past: no title, never an invented time.
assert(resetTitle(undefined, noon) === undefined, "no limit, no title");
assert(resetTitle({ ...limit, resetsIn: "weekly", resetsAt: null }, noon) === undefined, "no time, no title");
assert(resetTitle({ ...limit, resetsAt: noon - 60 }, noon) === undefined, "a past reset has no title");
// Limit resets: the soonest still ahead.
const grants = [{ expiresAt: far }, { expiresAt: noon - 60 }, { expiresAt: tomorrow }];
assert(expiryTitle(grants, noon) === `Expires ${tomorrowText}`, `soonest expiry: ${expiryTitle(grants, noon)}`);
assert(expiryTitle([], noon) === undefined && expiryTitle(undefined, noon) === undefined, "no expiry, no title");

if (failures.length) throw new Error(`resetClock checks failed:\n${failures.join("\n")}`);
console.log("resetClock checks passed");
