/**
 * Self-check for where the hover tip goes (issue 165). Run: `node src/lib/hoverTip.check.ts`.
 */
import { placeTip } from "./hoverTip.ts";

const failures: string[] = [];
const assert = (ok: unknown, msg: string) => void (ok || failures.push(msg));

const view = { width: 384, height: 800 };
const tip = { width: 200, height: 30 };

// A row in the middle: the tip sits above it, centered on the pointer.
{
  const at = placeTip({ top: 300, bottom: 324 }, tip, 190, view);
  assert(at.top === 300 - 6 - 30, `above the row, got ${at.top}`);
  assert(at.left === 90, `centered on the pointer, got ${at.left}`);
  assert(at.top + tip.height < 300, "never over the row, so never under the pointer");
}

// Pointer near either edge: the tip stays inside the window.
assert(placeTip({ top: 300, bottom: 324 }, tip, 10, view).left === 6, "kept off the left edge");
assert(placeTip({ top: 300, bottom: 324 }, tip, 380, view).left === 384 - 200 - 6, "kept off the right edge");

// The first row, with no room above: the tip goes under the row, not over it.
{
  const at = placeTip({ top: 20, bottom: 44 }, tip, 190, view);
  assert(at.top === 44 + 6, `below the row when there is no room above, got ${at.top}`);
}

// A tip wider than the window starts at the edge.
assert(placeTip({ top: 300, bottom: 324 }, { width: 500, height: 30 }, 190, view).left === 6, "too wide: at the edge");

if (failures.length) throw new Error(`hoverTip checks failed:\n${failures.join("\n")}`);
console.log("hoverTip checks passed");
