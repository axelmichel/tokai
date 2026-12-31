import assert from "node:assert/strict";
import { test } from "node:test";
import { lastWeek, siteFigures } from "./goatcounter-read.mjs";
import { numbersHtml } from "./numbers-page.mjs";
import { installActions, siteTotals, siteWeeks, websiteSection } from "./numbers-site.mjs";

const day = (d, daily) => ({ day: d, daily, hourly: [] });

test("the week read is the last whole Monday-to-Monday week, whatever day the run is", () => {
  const week = { from: "2026-12-14T00:00:00Z", to: "2026-12-21T00:00:00Z" };
  assert.deepEqual(lastWeek(new Date("2026-12-21T06:17:00Z")), week, "Monday's scheduled run");
  assert.deepEqual(lastWeek(new Date("2026-12-23T15:00:00Z")), week, "a run by hand on Wednesday");
  assert.deepEqual(lastWeek(new Date("2026-12-27T23:59:00Z")), week, "a run by hand on Sunday");
});

test("GoatCounter's answers: page visits per day added up, clicks apart from pages", () => {
  const hits = {
    hits: [
      { path: "/tokai/", count: 10, event: false, stats: [day("2026-12-14", 6), day("2026-12-15", 4)] },
      { path: "/tokai/numbers/", count: 3, event: false, stats: [day("2026-12-15", 3)] },
      { path: "install-copy-linux", count: 2, event: true, stats: [day("2026-12-15", 2)] },
    ],
  };
  const refs = {
    stats: [
      { name: "news.ycombinator.com", count: 7 },
      { name: "", count: 2 },
    ],
  };
  const site = siteFigures({ hits, refs }, { from: "a", to: "b" });
  assert.equal(site.visits, 13, "clicks are not visits");
  assert.deepEqual(site.days, [
    { date: "2026-12-14", visits: 6 },
    { date: "2026-12-15", visits: 7 },
  ]);
  assert.deepEqual(site.events, [{ name: "install-copy-linux", count: 2 }]);
  assert.deepEqual(site.referrers.at(-1), { name: "Direct or unknown", visits: 2 });
});

const week = (from, to, visits, events = [], referrers = []) => ({
  from,
  to,
  visits,
  days: [{ date: from.slice(0, 10), visits }],
  pages: [],
  events,
  referrers,
});

test("weeks add up: empty weeks before counting began left out, a week read twice keeps the later reading", () => {
  const empty = week("2026-12-08T00:00:00Z", "2026-12-15T00:00:00Z", 0);
  const early = week("2026-12-14T00:00:00Z", "2026-12-21T00:00:00Z", 4);
  const a = week("2026-12-14T00:00:00Z", "2026-12-21T00:00:00Z", 10, [{ name: "download-mac", count: 1 }]);
  const overlapping = week("2026-12-16T00:00:00Z", "2026-12-23T00:00:00Z", 99);
  const b = week("2026-12-21T00:00:00Z", "2026-12-28T00:00:00Z", 5, [{ name: "download-mac", count: 2 }]);
  const weeks = siteWeeks([
    { site: empty },
    { site: early },
    { site: null },
    { site: a },
    { site: overlapping },
    { site: b },
  ]);
  assert.deepEqual(
    weeks.map((w) => w.visits),
    [10, 5],
  );
  assert.deepEqual(siteWeeks([{ site: empty }]), [], "nothing counted yet: no section");
  const totals = siteTotals(weeks);
  assert.equal(totals.visits, 15);
  assert.equal(totals.events.get("download-mac"), 3);
});

test("install actions per system: commands copied plus downloads, most first", () => {
  const events = new Map([
    ["install-copy-linux", 4],
    ["download-linux", 1],
    ["download-mac", 2],
    ["install-tab-windows", 9],
  ]);
  const actions = installActions(events);
  assert.deepEqual(
    actions.map((a) => [a.name, a.value]),
    [
      ["Linux", 5],
      ["macOS", 2],
      ["Windows", 0],
    ],
    "a tab picked is not an install action",
  );
});

test("the website section shows only with site figures, escaped", () => {
  const base = {
    takenAt: "2026-12-21T06:17:00Z",
    repo: { stars: 1, forks: 0, watchers: 0 },
    releases: [],
    traffic: null,
  };
  assert.equal(websiteSection([base]), "");
  assert.doesNotMatch(numbersHtml([base]), /On the website/);
  const site = week(
    "2026-12-14T00:00:00Z",
    "2026-12-21T00:00:00Z",
    12,
    [
      { name: "demo-played-hero", count: 8 },
      { name: "demo-used-hero", count: 3 },
    ],
    [{ name: "<b>x</b>", visits: 4 }],
  );
  const body = numbersHtml([{ ...base, site }]);
  assert.match(body, /On the website/);
  assert.match(body, /12 visits to this website since December 14, 2026/);
  assert.match(body, /The panel \(first launch\)<\/th><td class="num">8<\/td><td class="num">3<\/td>/);
  assert.doesNotMatch(body, /<b>x<\/b>/);
});
