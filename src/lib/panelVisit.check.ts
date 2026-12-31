/**
 * Self-check for when the pointer counts as a visit. Run: `node src/lib/panelVisit.check.ts`.
 */
import { createVisitTracker } from "./panelVisit.ts";

const failures: string[] = [];
const assert = (ok: unknown, msg: string) => void (ok || failures.push(msg));

// The panel appears under a pointer standing still: WebKit's moves at that spot are no visit.
const still = createVisitTracker();
assert(!still.move(400, 300), "the first move only marks where the pointer is");
assert(!still.move(400, 300), "a repeated move at the same spot is no visit");

// The pointer moves over the panel: a visit.
assert(still.move(402, 300), "a move to another spot is a visit");

// It left and came back elsewhere: that spot is the new start.
const back = createVisitTracker();
back.move(10, 10);
back.reset();
assert(!back.move(500, 200), "after a reset the first move only marks the spot again");
assert(back.move(500, 201), "then a move is a visit");

if (failures.length) throw new Error(`panelVisit checks failed:\n${failures.join("\n")}`);
console.log("panelVisit checks passed");
