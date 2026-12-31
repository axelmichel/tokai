// The site's Numbers page (site/numbers/, #102): Tokai's public numbers from
// the weekly snapshots .github/workflows/stats.yml keeps on the `stats` branch
// (scripts/stats-snapshot.mjs). Built with the site; without snapshots the
// page says the numbers are on their way. The charts are in numbers-charts.mjs.
//
//   import { buildNumbersPage } from "./numbers-page.mjs";
//   buildNumbersPage("site/numbers/index.html", "_site/numbers/index.html", snapshots);

import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import {
  DATE,
  html,
  NUM,
  platformCards,
  referrerBars,
  releaseColumns,
  short,
  splitBar,
  starLine,
  stat,
  viewColumns,
} from "./numbers-charts.mjs";
import { websiteSection } from "./numbers-site.mjs";

const DAY_MS = 86_400_000;

/** Download kinds, grouped by platform, as the page lists them. */
export const PLATFORMS = [
  [
    "Linux",
    [
      ["linuxAppImage", "AppImage"],
      ["linuxDeb", ".deb"],
      ["linuxRpm", ".rpm"],
    ],
  ],
  [
    "Windows",
    [
      ["windowsExe", "Installer (.exe)"],
      ["windowsMsi", ".msi"],
    ],
  ],
  [
    "macOS",
    [
      ["macDmg", ".dmg"],
      ["macUpdate", "App update"],
    ],
  ],
];
const KINDS = PLATFORMS.flatMap(([, kinds]) => kinds.map(([kind]) => kind));

/** Downloads of one release: every installer, not the update checks. */
export const downloads = (release) => KINDS.reduce((sum, kind) => sum + (release.counts[kind] ?? 0), 0);

/**
 * Active copies with update checks on, from latest.json's downloads: each copy
 * reads it 20 s after launch and then every 6 hours, so 2 to 4 times a day.
 * Uses the newest release that was the latest for at least a day, over its
 * own time as the latest (until the next release, or the snapshot).
 */
export function activeCopies(snap) {
  const releases = [...snap.releases].sort((a, b) => Date.parse(b.publishedAt) - Date.parse(a.publishedAt));
  let end = Date.parse(snap.takenAt);
  for (const release of releases) {
    const start = Date.parse(release.publishedAt);
    const days = (end - start) / DAY_MS;
    end = start;
    if (days < 1) continue;
    const perDay = (release.counts.updateChecks ?? 0) / days;
    return { low: Math.round(perDay / 4), high: Math.round(perDay / 2), release: release.tag, days };
  }
  return null;
}

/** Each day's views across snapshots; a later snapshot's count for a day wins. */
export function viewDays(snapshots) {
  const days = new Map();
  for (const snap of snapshots) for (const day of snap.traffic?.views ?? []) days.set(day.date, day);
  return [...days.values()].sort((a, b) => a.date.localeCompare(b.date));
}

/**
 * Stars, one reading per week (Monday to Monday, UTC): a run by hand in the
 * same week as another keeps only the later one, so the line is weekly.
 */
export function weeklyStars(snapshots) {
  const weeks = new Map();
  for (const snap of snapshots) {
    const day = new Date(snap.takenAt);
    const monday = Date.UTC(day.getUTCFullYear(), day.getUTCMonth(), day.getUTCDate() - ((day.getUTCDay() + 6) % 7));
    weeks.set(monday, { at: snap.takenAt, value: snap.repo.stars });
  }
  return [...weeks.values()].sort((a, b) => Date.parse(a.at) - Date.parse(b.at));
}

/** Platform totals and their file kinds, largest platform first. */
function platformTotals(releases) {
  const sum = (kind) => releases.reduce((s, r) => s + (r.counts[kind] ?? 0), 0);
  return PLATFORMS.map(([name, kinds]) => {
    const rows = kinds.map(([kind, label]) => ({ label, value: sum(kind) }));
    return { name, value: rows.reduce((s, k) => s + k.value, 0), kinds: rows };
  }).sort((a, b) => b.value - a.value);
}

const section = (id, title, intro, body) =>
  `<section class="block" aria-labelledby="${id}"><header class="block__head"><h2 id="${id}">${html(title)}</h2>${intro ? `<p>${intro}</p>` : ""}</header>${body}</section>`;

/** Stars over time, once two weeks have a reading; "" before that. */
function starsSection(snapshots) {
  const stars = weeklyStars(snapshots);
  if (stars.length < 2) return "";
  const [from, to] = [stars[0], stars.at(-1)];
  const change = to.value - from.value;
  const intro =
    change === 0
      ? `One reading a week. No change since ${short(from.at)}.`
      : `One reading a week: ${change > 0 ? "+" : ""}${NUM.format(change)} since ${short(from.at)}.`;
  return section("stars", "Stars over time", intro, starLine(stars));
}

/** The page body for the snapshots, oldest first. */
export function numbersHtml(snapshots) {
  const snap = snapshots.at(-1);
  if (!snap) {
    return '<p class="numbers__pending">The first numbers are on their way: they are read from GitHub once a week. Meanwhile, every release and its downloads are on <a href="https://github.com/rsaz/tokai/releases">GitHub</a>.</p>';
  }
  const releases = [...snap.releases].sort((a, b) => Date.parse(a.publishedAt) - Date.parse(b.publishedAt));
  const total = releases.reduce((sum, r) => sum + downloads(r), 0);
  const platforms = platformTotals(releases);
  const copies = activeCopies(snap);
  const first = releases[0];
  const days = first ? Math.max(1, Math.round((Date.parse(snap.takenAt) - Date.parse(first.publishedAt)) / DAY_MS)) : 0;
  const span =
    days && days <= 60
      ? `in ${NUM.format(days)} days`
      : first
        ? `since ${DATE.format(new Date(first.publishedAt))}`
        : "";
  const copiesText = copies ? `${NUM.format(copies.low)}–${NUM.format(copies.high)}` : "–";

  const parts = [
    `<header class="numbers__hero">
  <p class="numbers__eyebrow">Tokai in numbers</p>
  <h1><span class="num">${NUM.format(total)}</span> downloads ${html(span)}.</h1>
  <p class="lead">${NUM.format(releases.length)} releases for Linux, Windows and macOS, and about ${copiesText} copies in use right now. Read from GitHub, never from your computer: Tokai itself sends no usage data.</p>
  <p class="numbers__asof">Read on <time datetime="${html(snap.takenAt)}">${DATE.format(new Date(snap.takenAt))}</time> · updated every week</p>
</header>`,
    `<dl class="stats">${[
      stat(NUM.format(total), "Downloads", "every installer, every release"),
      stat(
        copiesText,
        "Copies in use",
        copies
          ? `estimated, from update checks while ${html(copies.release.replace(/^v/, ""))} was the latest`
          : "estimated once a release has been out a day",
      ),
      stat(NUM.format(releases.length), "Releases", first ? `since ${short(first.publishedAt)}` : ""),
      stat(
        NUM.format(snap.repo.stars),
        "GitHub stars",
        `${NUM.format(snap.repo.forks)} forks · ${NUM.format(snap.repo.watchers)} watching`,
      ),
    ].join("")}</dl>`,
    section(
      "platforms",
      "Where it runs",
      "Downloads by platform across every release, and the files people chose.",
      splitBar(platforms, total) + platformCards(platforms, total),
    ),
  ];

  const table = releases
    .slice()
    .reverse()
    .map(
      (r) =>
        `<tr><th scope="row"><a href="https://github.com/rsaz/tokai/releases/tag/${html(r.tag)}">${html(r.tag.replace(/^v/, ""))}</a></th><td>${DATE.format(new Date(r.publishedAt))}</td><td class="num">${NUM.format(downloads(r))}</td><td class="num">${r.counts.updateChecks === undefined ? "–" : NUM.format(r.counts.updateChecks)}</td></tr>`,
    )
    .join("\n");
  parts.push(
    section(
      "releases",
      "Release by release",
      "Downloads of each version, oldest to newest; the latest is brightest. Hover a column for its date and update checks.",
      `${releaseColumns(releases, downloads)}<details class="numbers__details"><summary>Every release in a table</summary><div class="table-wrap"><table class="numbers__table"><thead><tr><th scope="col">Version</th><th scope="col">Published</th><th scope="col" class="num">Downloads</th><th scope="col" class="num">Update checks</th></tr></thead><tbody>\n${table}\n</tbody></table></div></details>`,
    ),
  );

  const stars = starsSection(snapshots);
  if (stars) parts.push(stars);

  const views = viewDays(snapshots);
  if (views.length) {
    const recent = views.slice(-14);
    const [count, uniques] = recent.reduce(([c, u], d) => [c + d.count, u + d.uniques], [0, 0]);
    const referrers = (snap.traffic?.referrers ?? []).slice(0, 8);
    parts.push(
      section(
        "visitors",
        "Visitors to the repository",
        `${NUM.format(count)} views by about ${NUM.format(uniques)} visitors in the last ${recent.length} days on record.`,
        viewColumns(views) +
          (referrers.length ? `<h3 class="numbers__sub">Where visitors came from</h3>${referrerBars(referrers)}` : ""),
      ),
    );
  }
  const website = websiteSection(snapshots);
  if (website) parts.push(website);
  return parts.join("\n");
}

export function buildNumbersPage(templatePath, outPath, snapshots) {
  const page = readFileSync(templatePath, "utf8").replace("<!-- NUMBERS -->", numbersHtml(snapshots));
  writeFileSync(outPath, page);
  console.log(`Numbers: ${snapshots.length} snapshots.`);
}

/**
 * The snapshots, oldest first: from STATS_DIR when set (a local preview),
 * else from the `stats` branch (origin's, or a local one). None when neither
 * is there.
 */
export function loadSnapshots(dir = process.env.STATS_DIR) {
  const parse = (text) => {
    try {
      return JSON.parse(text);
    } catch {
      return null;
    }
  };
  if (dir) {
    return readdirSync(dir)
      .filter((f) => f.endsWith(".json"))
      .sort()
      .map((f) => parse(readFileSync(join(dir, f), "utf8")))
      .filter(Boolean);
  }
  const git = (...args) => execFileSync("git", args, { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
  for (const ref of ["origin/stats", "stats"]) {
    try {
      const files = git("ls-tree", "--name-only", `${ref}:snapshots`)
        .split("\n")
        .filter((f) => f.endsWith(".json"));
      return files
        .sort()
        .map((f) => parse(git("show", `${ref}:snapshots/${f}`)))
        .filter(Boolean);
    } catch {
      // Not this ref.
    }
  }
  return [];
}

const STAR =
  '<svg class="gh__star" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M8 .25a.75.75 0 0 1 .673.418l1.882 3.815 4.21.612a.75.75 0 0 1 .416 1.279l-3.046 2.97.719 4.192a.751.751 0 0 1-1.088.791L8 12.347l-3.766 1.98a.75.75 0 0 1-1.088-.79l.72-4.194L.818 6.374a.75.75 0 0 1 .416-1.28l4.21-.611L7.327.668A.75.75 0 0 1 8 .25Z"/></svg>';
const PLAIN = '<span class="gh__count">GitHub</span>';

/** A page with the nav's GitHub button showing `stars`; unchanged without a count. */
export function withStars(page, stars) {
  if (!Number.isFinite(stars)) return page;
  const count = `<span class="gh__count gh__count--stars"><span class="visually-hidden">Tokai on GitHub, </span>${STAR}${NUM.format(stars)}<span class="visually-hidden"> stars</span></span>`;
  return page.replaceAll(PLAIN, count);
}

/** The repository's stars now, else the last snapshot's, else none. */
export async function readStars(snapshots) {
  const headers = { Accept: "application/vnd.github+json", "User-Agent": "tokai-site" };
  if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  try {
    const response = await fetch("https://api.github.com/repos/rsaz/tokai", {
      headers,
      signal: AbortSignal.timeout(20_000),
    });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    return (await response.json()).stargazers_count;
  } catch (err) {
    console.warn(`Stars not read now (${err.message}); using the last snapshot's.`);
    return snapshots.at(-1)?.repo.stars ?? null;
  }
}
