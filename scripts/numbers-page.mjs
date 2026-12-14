// The site's Numbers page (site/numbers/, #102): Tokai's public numbers from
// the weekly snapshots .github/workflows/stats.yml keeps on the `stats` branch
// (scripts/stats-snapshot.mjs). Built with the site; without snapshots the
// page says the numbers are on their way.
//
//   import { buildNumbersPage } from "./numbers-page.mjs";
//   buildNumbersPage("site/numbers/index.html", "_site/numbers/index.html", snapshots);

import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const html = (text) =>
  String(text).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const NUM = new Intl.NumberFormat("en");
const DATE = new Intl.DateTimeFormat("en", { year: "numeric", month: "long", day: "numeric", timeZone: "UTC" });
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
    "macOS",
    [
      ["macDmg", ".dmg"],
      ["macUpdate", "app update"],
    ],
  ],
  [
    "Windows",
    [
      ["windowsExe", "installer (.exe)"],
      ["windowsMsi", ".msi"],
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

function bars(rows, label) {
  const max = Math.max(1, ...rows.map((r) => r.value));
  const items = rows
    .map(
      (r) => `<li class="bars__row${r.group ? " bars__row--group" : ""}">
  <span class="bars__label">${html(r.label)}</span>
  <span class="bars__track" aria-hidden="true"><span class="bars__fill" style="width:${((r.value / max) * 100).toFixed(1)}%"></span></span>
  <span class="bars__value num">${NUM.format(r.value)}</span>
</li>`,
    )
    .join("\n");
  return `<ul class="bars" aria-label="${html(label)}">\n${items}\n</ul>`;
}

const SHORT = new Intl.DateTimeFormat("en", { month: "short", day: "numeric", timeZone: "UTC" });
const short = (iso) => SHORT.format(new Date(iso));
const label = (x, y, text, anchor = "start", cls = "chart__label") =>
  `<text class="${cls}" x="${x.toFixed(1)}" y="${y.toFixed(1)}" text-anchor="${anchor}">${html(text)}</text>`;

/** A small one-series line: stars per snapshot, its ends labeled with value and date. */
function line(points, title) {
  if (points.length < 2) return "";
  const [w, h, left, right, top, bottom] = [640, 180, 8, 40, 24, 28];
  const values = points.map((p) => p.value);
  const [lo, hi] = [Math.min(...values), Math.max(...values)];
  const x = (i) => left + (i / (points.length - 1)) * (w - left - right);
  const y = (v) => h - bottom - ((v - lo) / Math.max(1, hi - lo)) * (h - top - bottom);
  const path = points.map((p, i) => `${i ? "L" : "M"}${x(i).toFixed(1)},${y(p.value).toFixed(1)}`).join(" ");
  const dots = points
    .map(
      (p, i) =>
        `<circle cx="${x(i).toFixed(1)}" cy="${y(p.value).toFixed(1)}" r="4"><title>${html(p.date)}: ${NUM.format(p.value)} stars</title></circle>`,
    )
    .join("");
  const [first, last] = [points[0], points.at(-1)];
  const ends = [
    label(x(0), y(first.value) - 10, NUM.format(first.value), "start", "chart__value"),
    label(x(points.length - 1), y(last.value) - 10, NUM.format(last.value), "end", "chart__value"),
    label(x(0), h - 6, short(first.at)),
    label(x(points.length - 1), h - 6, short(last.at), "end"),
  ].join("");
  return `<svg class="line" viewBox="0 0 ${w} ${h}" role="img" aria-label="${html(title)}"><path d="${path}"/>${dots}${ends}</svg>`;
}

/** A small one-series column chart: views per day, with its date range and busiest day. */
function columns(days, title) {
  if (!days.length) return "";
  const [w, h, top, bottom] = [640, 170, 22, 26];
  const plot = h - top - bottom;
  const max = Math.max(1, ...days.map((d) => d.count));
  const slot = w / days.length;
  const bw = Math.max(2, slot * 0.6);
  const cols = days
    .map((d, i) => {
      const bh = Math.max(2, (d.count / max) * plot);
      return `<rect x="${(i * slot + (slot - bw) / 2).toFixed(1)}" y="${(top + plot - bh).toFixed(1)}" width="${bw.toFixed(1)}" height="${bh.toFixed(1)}" rx="2"><title>${html(d.date)}: ${NUM.format(d.count)} views, ${NUM.format(d.uniques)} visitors</title></rect>`;
    })
    .join("");
  const busiest = days.reduce((a, b) => (b.count > a.count ? b : a));
  const marks = [
    `<line class="chart__base" x1="0" x2="${w}" y1="${top + plot}" y2="${top + plot}"/>`,
    label(0, 14, `busiest day: ${NUM.format(busiest.count)} views (${short(busiest.date)})`),
    label(0, h - 6, short(days[0].date)),
    label(w, h - 6, short(days.at(-1).date), "end"),
  ].join("");
  return `<svg class="columns" viewBox="0 0 ${w} ${h}" role="img" aria-label="${html(title)}">${marks}${cols}</svg>`;
}

function tile(value, label, note = "") {
  return `<div class="tile"><p class="tile__value num">${value}</p><p class="tile__label">${html(label)}</p>${note ? `<p class="tile__note">${note}</p>` : ""}</div>`;
}

/** The page body for the snapshots, oldest first. */
export function numbersHtml(snapshots) {
  const snap = snapshots.at(-1);
  if (!snap) {
    return '<p class="numbers__pending">The first numbers are on their way: they are read from GitHub once a week. Meanwhile, every release and its downloads are on <a href="https://github.com/rsaz/tokai/releases">GitHub</a>.</p>';
  }
  const total = snap.releases.reduce((sum, r) => sum + downloads(r), 0);
  const copies = activeCopies(snap);
  const parts = [
    `<p class="numbers__asof">Read from GitHub on <time datetime="${html(snap.takenAt)}">${DATE.format(new Date(snap.takenAt))}</time>, updated weekly.</p>`,
    '<div class="tiles">',
    tile(NUM.format(snap.repo.stars), "GitHub stars"),
    tile(NUM.format(total), "Downloads, every release", "installers and the updates they fetch"),
    copies
      ? tile(
          `${NUM.format(copies.low)}–${NUM.format(copies.high)}`,
          "Copies in use, estimated",
          `from update checks while ${html(copies.release)} was the latest`,
        )
      : "",
    tile(NUM.format(snap.repo.forks), "Forks"),
    "</div>",
  ];

  const platformRows = PLATFORMS.flatMap(([name, kinds]) => {
    const sum = (kind) => snap.releases.reduce((s, r) => s + (r.counts[kind] ?? 0), 0);
    return [
      { label: name, value: kinds.reduce((s, [kind]) => s + sum(kind), 0), group: true },
      ...kinds.map(([kind, label]) => ({ label, value: sum(kind) })),
    ];
  });
  parts.push(
    '<h2 id="downloads">Downloads by platform</h2>',
    bars(platformRows, "Downloads by platform, every release"),
  );

  const stars = snapshots.map((s) => ({ date: DATE.format(new Date(s.takenAt)), at: s.takenAt, value: s.repo.stars }));
  if (stars.length > 1)
    parts.push('<h2 id="stars">Stars over time</h2>', line(stars, "GitHub stars per weekly reading"));

  const rows = [...snap.releases]
    .sort((a, b) => Date.parse(b.publishedAt) - Date.parse(a.publishedAt))
    .map(
      (r) =>
        `<tr><th scope="row"><a href="https://github.com/rsaz/tokai/releases/tag/${html(r.tag)}">${html(r.tag.replace(/^v/, ""))}</a></th><td>${DATE.format(new Date(r.publishedAt))}</td><td class="num">${NUM.format(downloads(r))}</td><td class="num">${r.counts.updateChecks === undefined ? "–" : NUM.format(r.counts.updateChecks)}</td></tr>`,
    )
    .join("\n");
  parts.push(
    '<h2 id="releases">Every release</h2>',
    `<div class="table-wrap"><table class="numbers__table"><thead><tr><th scope="col">Version</th><th scope="col">Published</th><th scope="col" class="num">Downloads</th><th scope="col" class="num">Update checks</th></tr></thead><tbody>\n${rows}\n</tbody></table></div>`,
  );

  const views = viewDays(snapshots);
  if (views.length) {
    const recent = views.slice(-14);
    const [count, uniques] = recent.reduce(([c, u], d) => [c + d.count, u + d.uniques], [0, 0]);
    parts.push(
      '<h2 id="visitors">Visitors to the repository</h2>',
      `<p>${NUM.format(count)} views by about ${NUM.format(uniques)} visitors in the last ${recent.length} days on record.</p>`,
      columns(views, "Repository views per day"),
    );
    const referrers = snap.traffic?.referrers ?? [];
    if (referrers.length) {
      parts.push(
        "<h3>Where visitors came from</h3>",
        bars(
          referrers.slice(0, 8).map((r) => ({ label: r.site, value: r.count })),
          "Views by referring site, last 14 days",
        ),
      );
    }
  }
  return parts.filter(Boolean).join("\n");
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
