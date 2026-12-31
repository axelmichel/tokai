// Analytics on Linux: the window is cut to the corners the page draws, with nothing square showing behind them.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { RADIUS } from "../src/lib/analyticsCorners.ts";

const css = (name) => readFileSync(new URL(`../src/styles/${name}`, import.meta.url), "utf8");

test("the window is cut to the same corners Analytics draws", () => {
  const rule = css("analytics.css").match(/^\.analytics \{[^}]*border-radius: (\d+)px/m);
  assert.equal(Number(rule?.[1]), RADIUS);
});

test("Analytics reaches the edges of a window that is cut, so no square backing shows", () => {
  const rule = css("analytics-window.css").match(/html\.tokai-analytics-rounded \.analytics,[^{]*\{([^}]*)\}/);
  assert.match(rule?.[1] ?? "", /margin: 0;/);
  assert.match(rule?.[1] ?? "", /height: 100%;/);
});
