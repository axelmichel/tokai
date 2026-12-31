// The Numbers page's "On the website" section (#125): the site's own visits and
// named clicks, counted without cookies by GoatCounter (site/count.js, #122)
// and kept in the weekly snapshots' `site` (scripts/goatcounter-read.mjs).
// Nothing here comes from the app.

import { bars, DATE, dayColumns, html, NUM, platformCards } from "./numbers-charts.mjs";

const SYSTEMS = [
  ["linux", "Linux"],
  ["windows", "Windows"],
  ["mac", "macOS"],
];
const DEMOS = [
  ["hero", "The panel (first launch)"],
  ["usage", "Analytics: usage"],
  ["live", "Analytics: Live"],
  ["checkup", "Checkup"],
];

/**
 * The snapshots' site weeks, oldest first. The same week read twice keeps the
 * later reading; weeks before the first counted visit or click are left out;
 * a week overlapping the one before it is skipped, so no day counts twice.
 */
export function siteWeeks(snapshots) {
  const byStart = new Map();
  for (const snap of snapshots) if (snap.site) byStart.set(snap.site.from, snap.site);
  const weeks = [...byStart.values()].sort((a, b) => a.from.localeCompare(b.from));
  const first = weeks.findIndex((w) => w.visits > 0 || w.events.length > 0);
  const kept = [];
  for (const week of first < 0 ? [] : weeks.slice(first)) {
    if (kept.length && week.from < kept.at(-1).to) continue;
    kept.push(week);
  }
  return kept;
}

/** The weeks added up: visits, visits per day, and each click and referrer. */
export function siteTotals(weeks) {
  const events = new Map();
  const referrers = new Map();
  for (const week of weeks) {
    for (const e of week.events) events.set(e.name, (events.get(e.name) ?? 0) + e.count);
    for (const r of week.referrers) referrers.set(r.name, (referrers.get(r.name) ?? 0) + r.visits);
  }
  return {
    from: weeks[0]?.from,
    to: weeks.at(-1)?.to,
    visits: weeks.reduce((sum, w) => sum + w.visits, 0),
    days: weeks.flatMap((w) => w.days),
    events,
    referrers: [...referrers].map(([name, visits]) => ({ name, visits })).sort((a, b) => b.visits - a.visits),
  };
}

/** Per system: install commands copied and download buttons clicked, most first. */
export function installActions(events) {
  const n = (name) => events.get(name) ?? 0;
  return SYSTEMS.map(([id, name]) => {
    const kinds = [
      { label: "Command copied", value: n(`install-copy-${id}`) },
      { label: "Download clicked", value: n(`download-${id}`) },
    ];
    return { name, value: kinds[0].value + kinds[1].value, kinds };
  }).sort((a, b) => b.value - a.value);
}

/** The section, or "" before the first snapshot with site figures. */
export function websiteSection(snapshots) {
  const weeks = siteWeeks(snapshots);
  if (!weeks.length) return "";
  const totals = siteTotals(weeks);
  const n = (name) => totals.events.get(name) ?? 0;
  const actions = installActions(totals.events);
  const installs = actions.reduce((sum, a) => sum + a.value, 0);
  const since = DATE.format(new Date(totals.from));
  const parts = [
    dayColumns(
      totals.days.map((d) => ({ date: d.date, count: d.visits })),
      "visits",
      "Website visits per day",
    ),
    '<h3 class="numbers__sub">From a visit to an install</h3>',
    platformCards(actions, installs, "install actions"),
  ];
  const demos = DEMOS.filter(([id]) => n(`demo-played-${id}`));
  if (demos.length) {
    const rows = demos
      .map(
        ([id, name]) =>
          `<tr><th scope="row">${html(name)}</th><td class="num">${NUM.format(n(`demo-played-${id}`))}</td><td class="num">${NUM.format(n(`demo-used-${id}`))}</td><td class="num">${NUM.format(n(`demo-replayed-${id}`))}</td></tr>`,
      )
      .join("");
    parts.push(
      '<h3 class="numbers__sub">The live demos</h3>',
      `<div class="table-wrap"><table class="numbers__table"><thead><tr><th scope="col">Demo</th><th scope="col" class="num">Played</th><th scope="col" class="num">Tried it</th><th scope="col" class="num">Replayed</th></tr></thead><tbody>${rows}</tbody></table></div>`,
    );
  }
  const refs = totals.referrers.slice(0, 8);
  if (refs.length) {
    parts.push(
      '<h3 class="numbers__sub">Where visitors came from</h3>',
      bars(
        refs.map((r) => ({ name: r.name, value: r.visits })),
        "Website visits by referring site",
      ),
    );
  }
  const intro = `${NUM.format(totals.visits)} visits to this website since ${html(since)}, and ${NUM.format(installs)} install commands copied or downloads clicked. Counted by <a href="https://www.goatcounter.com/">GoatCounter</a>, without cookies.`;
  return `<section class="block" aria-labelledby="website"><header class="block__head"><h2 id="website">On the website</h2><p>${intro}</p></header>${parts.join("")}</section>`;
}
