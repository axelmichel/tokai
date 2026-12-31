import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { starLine } from "./numbers-charts.mjs";
import {
  activeCopies,
  downloads,
  loadSnapshots,
  numbersHtml,
  viewDays,
  weeklyStars,
  withStars,
} from "./numbers-page.mjs";
import { assetKind, releaseCounts, snapshot } from "./stats-snapshot.mjs";

const asset = (name, download_count) => ({ name, download_count });

test("release files are told apart by the names the release workflow gives them", () => {
  assert.equal(assetKind("latest.json"), "updateChecks");
  assert.equal(assetKind("Tokai_1.12.1_amd64.AppImage"), "linuxAppImage");
  assert.equal(assetKind("Tokai_1.12.1_amd64.deb"), "linuxDeb");
  assert.equal(assetKind("Tokai-1.12.1-1.x86_64.rpm"), "linuxRpm");
  assert.equal(assetKind("Tokai_1.12.1_universal.dmg"), "macDmg");
  assert.equal(assetKind("Tokai_universal.app.tar.gz"), "macUpdate");
  assert.equal(assetKind("Tokai_1.12.1_x64-setup.exe"), "windowsExe");
  assert.equal(assetKind("Tokai_1.12.1_x64_en-US.msi"), "windowsMsi");
  // Signatures are read from latest.json by the updater, so their downloads say nothing.
  assert.equal(assetKind("Tokai_1.12.1_amd64.deb.sig"), null);
  assert.equal(assetKind("notes.txt"), null);
});

test("a snapshot keeps published, stable releases and leaves traffic out without the token", () => {
  const releases = [
    {
      tag_name: "v1.1.0",
      published_at: "2026-12-10T00:00:00Z",
      assets: [asset("latest.json", 40), asset("a.deb", 3), asset("a.deb.sig", 9)],
    },
    { tag_name: "v1.1.0-rc.1", prerelease: true, assets: [] },
    { tag_name: "v1.2.0", draft: true, assets: [] },
  ];
  const snap = snapshot(
    { repo: { stargazers_count: 10, forks_count: 5, subscribers_count: 2 }, releases, traffic: null },
    new Date("2026-12-14T06:17:00Z"),
  );
  assert.equal(snap.date, "2026-12-14");
  assert.deepEqual(snap.repo, { stars: 10, forks: 5, watchers: 2 });
  assert.deepEqual(snap.releases, [
    { tag: "v1.1.0", publishedAt: "2026-12-10T00:00:00Z", counts: { updateChecks: 40, linuxDeb: 3 } },
  ]);
  assert.equal(snap.traffic, null);
  assert.equal(downloads(releaseCounts(releases[0])), 3, "update checks are not downloads");
});

test("copies in use: update checks per day over the newest release that was the latest for a day, divided by 4 and 2", () => {
  const snap = {
    takenAt: "2026-12-14T12:00:00Z",
    releases: [
      // Out for 6 hours: too short to count.
      { tag: "v1.12.0", publishedAt: "2026-12-14T06:00:00Z", counts: { updateChecks: 11 } },
      // The latest for two days, until 1.12.0: 80 checks, 40 a day.
      { tag: "v1.11.0", publishedAt: "2026-12-12T06:00:00Z", counts: { updateChecks: 80 } },
    ],
  };
  assert.deepEqual(activeCopies(snap), { low: 10, high: 20, release: "v1.11.0", days: 2 });
  assert.equal(activeCopies({ takenAt: "2026-12-14T12:00:00Z", releases: [snap.releases[0]] }), null);
});

test("visitor days across snapshots: one per day, a later reading wins", () => {
  const days = viewDays([
    {
      traffic: {
        views: [
          { date: "2026-12-01", count: 5, uniques: 1 },
          { date: "2026-12-02", count: 6, uniques: 2 },
        ],
      },
    },
    { traffic: null },
    {
      traffic: {
        views: [
          { date: "2026-12-02", count: 9, uniques: 3 },
          { date: "2026-12-03", count: 1, uniques: 1 },
        ],
      },
    },
  ]);
  assert.deepEqual(
    days.map((d) => [d.date, d.count]),
    [
      ["2026-12-01", 5],
      ["2026-12-02", 9],
      ["2026-12-03", 1],
    ],
  );
});

test("the GitHub button shows the stars, and stays 'GitHub' without them", () => {
  const page = '<a class="gh"><span class="gh__count">GitHub</span></a>';
  const shown = withStars(page, 1234);
  assert.match(shown, /gh__count--stars/);
  assert.match(shown, /1,234/);
  assert.match(shown, /Tokai on GitHub, /, "a screen reader hears what the button is");
  assert.equal(withStars(page, null), page);
  assert.equal(withStars(page, undefined), page);
});

test("the page says the numbers are on their way before the first snapshot", () => {
  assert.match(numbersHtml([]), /on their way/);
});

test("the page escapes what comes from GitHub and labels the estimate", () => {
  const body = numbersHtml([
    {
      takenAt: "2026-12-14T06:17:00Z",
      repo: { stars: 10, forks: 5, watchers: 2 },
      releases: [{ tag: "v1.0.0", publishedAt: "2026-12-10T00:00:00Z", counts: { updateChecks: 40, linuxDeb: 3 } }],
      traffic: { views: [], referrers: [{ site: "<script>x</script>", count: 3, uniques: 1 }] },
    },
  ]);
  assert.match(body, /estimated/);
  assert.doesNotMatch(body, /<script>/);
  assert.match(body, /Where it runs/);
  assert.match(body, />3<\/span> downloads in \d+ days/, "the headline is the total");
});

test("snapshots load from a folder, oldest first, skipping damaged files", () => {
  const dir = mkdtempSync(join(tmpdir(), "tokai-stats-"));
  try {
    writeFileSync(join(dir, "2026-12-14.json"), '{"date":"2026-12-14"}');
    writeFileSync(join(dir, "2026-12-07.json"), '{"date":"2026-12-07"}');
    writeFileSync(join(dir, "2026-12-08.json"), "not json");
    assert.deepEqual(
      loadSnapshots(dir).map((s) => s.date),
      ["2026-12-07", "2026-12-14"],
    );
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

const reading = (takenAt, stars) => ({ takenAt, repo: { stars } });

test("stars: one reading per Monday-to-Monday week, the later one kept", () => {
  const points = weeklyStars([
    reading("2026-12-14T06:17:00Z", 10), // Monday
    reading("2026-12-15T02:00:00Z", 11), // Tuesday, run by hand: same week
    reading("2026-12-21T06:17:00Z", 14), // next Monday
  ]);
  assert.deepEqual(
    points.map((p) => p.value),
    [11, 14],
  );
  assert.equal(weeklyStars([reading("2026-12-14T06:17:00Z", 10), reading("2026-12-15T02:00:00Z", 10)]).length, 1);
});

test("stars: an unchanged count draws a level line through the middle, not along the floor", () => {
  const svg = starLine([
    { at: "2026-12-14T06:17:00Z", value: 10 },
    { at: "2026-12-21T06:17:00Z", value: 10 },
  ]);
  const ys = [...svg.matchAll(/<circle cx="[\d.]+" cy="([\d.]+)"/g)].map((m) => Number(m[1]));
  assert.equal(ys.length, 2);
  assert.equal(ys[0], ys[1]);
  assert.ok(ys[0] > 40 && ys[0] < 150, `the line sits mid-chart (y=${ys[0]})`);
});
