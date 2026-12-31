import { type Accessor, createEffect, createMemo, createSignal, onCleanup, untrack } from "solid-js";
import { countdownsOf, countdownTickMs, liveSnapshot, nextResetRefresh } from "./liveResets";
import { offlineRetryMs, SETTLE_MS, sleptBetween, WAKE_TICK_MS } from "./readAgain";
import type { UsageSnapshot } from "./types";

const nowSecs = () => Date.now() / 1000;

/**
 * The snapshot as shown: countdowns worked out from `resetsAt` between reads (#79). The time is
 * checked every 5 s, and every second in a limit's last minute, when it counts seconds (#96). A
 * new snapshot goes out only when some countdown's text changes, so the panel redraws about once
 * a minute outside those last minutes and is never more than a few seconds behind.
 */
export function createLiveSnapshot(snapshot: Accessor<UsageSnapshot>): Accessor<UsageSnapshot> {
  const [tick, setTick] = createSignal(0);
  let timer = 0;
  const schedule = () => {
    timer = window.setTimeout(
      () => {
        setTick((n) => n + 1);
        schedule();
      },
      countdownTickMs(untrack(snapshot), nowSecs()),
    );
  };
  schedule();
  onCleanup(() => window.clearTimeout(timer));
  let last: { read: UsageSnapshot; shown: UsageSnapshot; text: string } | null = null;
  return createMemo(() => {
    tick();
    const read = snapshot();
    const shown = liveSnapshot(read, nowSecs());
    const text = countdownsOf(shown);
    if (last && last.read === read && last.text === text) return last.shown;
    last = { read, shown, text };
    return shown;
  });
}

/**
 * When the panel reads usage again: every `refreshMs` (the user's interval), and also just after
 * the soonest limit reset (#79). Each new snapshot schedules the next reset read, so a reset the
 * provider moves is followed and limits resetting together share one read. A computer asleep at
 * the reset reads on waking. A read that found no connection is tried again soon, and a wake or the
 * network coming back reads after a short wait (issue 145, `readAgain.ts`).
 */
export function createRefreshSchedule(
  refreshMs: Accessor<number>,
  snapshot: Accessor<UsageSnapshot>,
  refresh: () => void,
): void {
  createEffect(() => {
    const timer = window.setInterval(refresh, refreshMs());
    onCleanup(() => window.clearInterval(timer));
  });
  let lastRead: number | null = null;
  createEffect(() => {
    const at = nextResetRefresh(snapshot(), nowSecs(), lastRead);
    if (at === null) return;
    const timer = window.setTimeout(
      () => {
        lastRead = nowSecs();
        refresh();
      },
      Math.max(0, (at - nowSecs()) * 1000),
    );
    onCleanup(() => window.clearTimeout(timer));
  });
  let offlineReads = 0;
  createEffect(() => {
    if (!snapshot().providers.some((p) => p.offline)) {
      offlineReads = 0;
      return;
    }
    const timer = window.setTimeout(
      () => {
        offlineReads += 1;
        refresh();
      },
      offlineRetryMs(offlineReads, untrack(refreshMs)),
    );
    onCleanup(() => window.clearTimeout(timer));
  });
  let settle: number | undefined;
  const readSoon = () => {
    window.clearTimeout(settle);
    settle = window.setTimeout(refresh, SETTLE_MS);
  };
  let lastTick = Date.now();
  const tick = window.setInterval(() => {
    const now = Date.now();
    if (sleptBetween(lastTick, now)) readSoon();
    lastTick = now;
  }, WAKE_TICK_MS);
  window.addEventListener("online", readSoon);
  onCleanup(() => {
    window.clearInterval(tick);
    window.clearTimeout(settle);
    window.removeEventListener("online", readSoon);
  });
}
