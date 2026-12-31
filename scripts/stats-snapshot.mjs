#!/usr/bin/env node
// One dated snapshot of Tokai's public numbers, from what GitHub already has
// (#102). Tokai itself sends no usage data; this reads only GitHub's API.
//
//   node scripts/stats-snapshot.mjs <out-dir>
//
// Writes <out-dir>/<YYYY-MM-DD>.json. Run weekly by .github/workflows/stats.yml,
// which keeps the snapshots on the `stats` branch. GITHUB_TOKEN reads the public
// endpoints; the traffic endpoints (views, clones, referrers) need repository
// Administration read, so they are read only when STATS_TOKEN is set. The
// website's own visit counts come from GoatCounter with GOATCOUNTER_TOKEN
// (scripts/goatcounter-read.mjs, #125).

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { readSite } from "./goatcounter-read.mjs";

const REPO = "rsaz/tokai";
const API = `https://api.github.com/repos/${REPO}`;

/** What a release file is, by the names the release workflow gives them. */
export function assetKind(name) {
  if (name === "latest.json") return "updateChecks";
  if (name.endsWith(".sig")) return null; // the updater reads signatures from latest.json, not these
  if (name.endsWith(".AppImage")) return "linuxAppImage";
  if (name.endsWith(".deb")) return "linuxDeb";
  if (name.endsWith(".rpm")) return "linuxRpm";
  if (name.endsWith(".dmg")) return "macDmg";
  if (name.endsWith(".app.tar.gz")) return "macUpdate";
  if (name.endsWith("-setup.exe")) return "windowsExe";
  if (name.endsWith(".msi")) return "windowsMsi";
  return null;
}

/** A release's download counts by kind; `updateChecks` is latest.json's. */
export function releaseCounts(release) {
  const counts = {};
  for (const asset of release.assets ?? []) {
    const kind = assetKind(asset.name);
    if (kind) counts[kind] = (counts[kind] ?? 0) + (asset.download_count ?? 0);
  }
  return {
    tag: release.tag_name,
    publishedAt: release.published_at,
    counts,
  };
}

/** The snapshot from the API answers; traffic and site are null without their tokens. */
export function snapshot({ repo, releases, traffic, site = null }, now = new Date()) {
  return {
    date: now.toISOString().slice(0, 10),
    takenAt: now.toISOString(),
    repo: {
      stars: repo.stargazers_count,
      forks: repo.forks_count,
      watchers: repo.subscribers_count,
    },
    releases: releases.filter((r) => !r.draft && !r.prerelease).map(releaseCounts),
    traffic,
    site,
  };
}

async function get(path, token) {
  const headers = { Accept: "application/vnd.github+json", "User-Agent": "tokai-stats" };
  if (token) headers.Authorization = `Bearer ${token}`;
  const response = await fetch(`${API}${path}`, { headers, signal: AbortSignal.timeout(20_000) });
  if (!response.ok) throw new Error(`${path}: GitHub answered HTTP ${response.status}`);
  return response.json();
}

async function readTraffic(token) {
  if (!token) return null;
  try {
    const [views, clones, referrers, paths] = await Promise.all([
      get("/traffic/views", token),
      get("/traffic/clones", token),
      get("/traffic/popular/referrers", token),
      get("/traffic/popular/paths", token),
    ]);
    const days = (list) => list.map((d) => ({ date: d.timestamp.slice(0, 10), count: d.count, uniques: d.uniques }));
    return {
      views: days(views.views ?? []),
      clones: days(clones.clones ?? []),
      referrers: referrers.map((r) => ({ site: r.referrer, count: r.count, uniques: r.uniques })),
      paths: paths.map((p) => ({ path: p.path, count: p.count, uniques: p.uniques })),
    };
  } catch (err) {
    // The rest of the snapshot is still worth keeping.
    console.warn(`Traffic not read: ${err.message}`);
    return null;
  }
}

async function main(outDir) {
  const token = process.env.GITHUB_TOKEN;
  const [repo, releases] = await Promise.all([get("", token), get("/releases?per_page=100", token)]);
  const [traffic, site] = await Promise.all([
    readTraffic(process.env.STATS_TOKEN),
    readSite(process.env.GOATCOUNTER_TOKEN),
  ]);
  const snap = snapshot({ repo, releases, traffic, site });
  mkdirSync(outDir, { recursive: true });
  const file = join(outDir, `${snap.date}.json`);
  writeFileSync(file, `${JSON.stringify(snap, null, 2)}\n`);
  console.log(
    `Wrote ${file}: ${snap.repo.stars} stars, ${snap.releases.length} releases, traffic ${traffic ? "read" : "left out"}, site visits ${site ? "read" : "left out"}.`,
  );
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const outDir = process.argv[2];
  if (!outDir) {
    console.error("usage: node scripts/stats-snapshot.mjs <out-dir>");
    process.exit(2);
  }
  await main(outDir);
}
