/**
 * Self-check for agent hours (issue 167). Run: `node src/lib/agentHours.check.ts`.
 * Prints "agentHours checks passed" or throws on the first failure.
 */
import { agentDays, averageDay, hoursText, workingShare, workOf } from "./agentHours.ts";
import type { Span, ToolWork } from "./types.ts";

function same(got: unknown, want: unknown, what: string) {
  const [a, b] = [JSON.stringify(got), JSON.stringify(want)];
  if (a !== b) throw new Error(`${what}: got ${a}, want ${b}`);
}

const HOUR = 3600;
const at = (day: number, hour: number) => new Date(2026, 5, day, hour).getTime() / 1000;
const NOW = at(17, 12);

// Work across midnight is cut at it; working and idle fill the whole day, and today ends now.
const days = agentDays(
  [
    [at(15, 22), at(16, 2)],
    [at(16, 10), at(16, 18)],
    [at(17, 9), at(17, 12)],
  ],
  3,
  NOW,
);
same(
  days.map((d) => d.workingSecs / HOUR),
  [2, 10, 3],
  "working hours a day",
);
same(
  days.map((d) => d.secs / HOUR),
  [24, 24, 12],
  "a day is 24 hours, today the time so far",
);
same(
  days.map((d) => d.idle.reduce((sum, [a, b]) => sum + b - a, 0) / HOUR),
  [22, 14, 9],
  "the rest is idle",
);
same(
  days[1].idle,
  [
    [at(16, 2), at(16, 10)],
    [at(16, 18), at(17, 0)],
  ],
  "idle stretches",
);
same(
  days.map((d) => workingShare([d])),
  [8, 42, 25],
  "share of the 24 hours",
);
same(workingShare(days), 25, "share of the whole time");
same(averageDay(days, NOW) / HOUR, 6, "a day's average leaves today out");

// A day with no work is one idle stretch, never a blank.
const [empty] = agentDays([], 1, NOW);
same([empty.idle, workingShare([empty])], [[[at(17, 0), NOW]], 0], "a day without agents");

// Two tools at the same time count once; a picked tool shows its own.
const work: ToolWork[] = [
  { source: "claude", spans: [[0, 100]] },
  {
    source: "codex",
    spans: [
      [50, 150],
      [300, 400],
    ],
  },
];
const both: Span[] = [
  [0, 150],
  [300, 400],
];
same(workOf(work, "all"), both, "all tools");
same(workOf(work, "all"), both, "merging leaves the history as it was");
same(workOf(work, "claude"), [[0, 100]], "one tool");
same([hoursText(25 * 60), hoursText(3 * HOUR + 59 * 60 + 40)], ["25m", "4h 0m"], "hours text");

console.log("agentHours checks passed");
