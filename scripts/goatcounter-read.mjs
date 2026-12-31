// The website's visit counts (#125), read from GoatCounter's API for the
// weekly snapshot (scripts/stats-snapshot.mjs). The site counts them without
// cookies through site/count.js (#122); the app counts nothing.
//
// GOATCOUNTER_TOKEN is a GoatCounter API key with "Read statistics" only,
// stored as a repository secret. Without it the snapshot leaves `site` out.

const API = "https://tokai.goatcounter.com/api/v0";
const DAY_MS = 86_400_000;

/**
 * The last whole week, Monday to Monday (UTC), before `now`: [from, to), as ISO
 * times. Every run in the same week, by hand or on Monday's schedule, reads the
 * same week, so the Numbers page can never count a day twice.
 */
export function lastWeek(now = new Date()) {
  const today = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate());
  const to = today - ((now.getUTCDay() + 6) % 7) * DAY_MS;
  const iso = (ms) => new Date(ms).toISOString().replace(".000Z", "Z");
  return { from: iso(to - 7 * DAY_MS), to: iso(to) };
}

/**
 * The week's figures from GoatCounter's answers: page visits per day, each
 * page's and each named click's visitors, and the referring sites.
 */
export function siteFigures({ hits, refs }, week) {
  const list = hits.hits ?? [];
  const pages = list.filter((h) => !h.event);
  const perDay = new Map();
  for (const page of pages) {
    for (const day of page.stats ?? []) perDay.set(day.day, (perDay.get(day.day) ?? 0) + (day.daily ?? 0));
  }
  const days = [...perDay].map(([date, visits]) => ({ date, visits })).sort((a, b) => a.date.localeCompare(b.date));
  return {
    ...week,
    visits: pages.reduce((sum, p) => sum + (p.count ?? 0), 0),
    days,
    pages: pages.map((p) => ({ path: p.path, visits: p.count ?? 0 })),
    events: list.filter((h) => h.event).map((h) => ({ name: h.path.replace(/^\//, ""), count: h.count ?? 0 })),
    referrers: (refs.stats ?? []).map((r) => ({ name: r.name || "Direct or unknown", visits: r.count ?? 0 })),
  };
}

async function get(path, token, params) {
  const query = new URLSearchParams(params);
  const response = await fetch(`${API}${path}?${query}`, {
    headers: { Authorization: `Bearer ${token}`, Accept: "application/json", "User-Agent": "tokai-stats" },
    signal: AbortSignal.timeout(20_000),
  });
  if (!response.ok) throw new Error(`${path}: GoatCounter answered HTTP ${response.status}${await reason(response)}`);
  return response.json();
}

/** GoatCounter's own explanation of an error ({ error } or { errors }), short; never the request. */
async function reason(response) {
  try {
    const body = await response.json();
    const text = body.error ?? JSON.stringify(body.errors ?? body);
    return text ? ` (${String(text).slice(0, 200)})` : "";
  } catch {
    return "";
  }
}

/** The last week's site figures, or null without the token or when the read fails. */
export async function readSite(token, now = new Date()) {
  if (!token) return null;
  const week = lastWeek(now);
  // GoatCounter's end is the last hour counted, so the hour before `to`.
  const range = {
    start: week.from,
    end: new Date(Date.parse(week.to) - 3_600_000).toISOString().replace(".000Z", "Z"),
  };
  try {
    const hits = await get("/stats/hits", token, { ...range, limit: "100" });
    const refs = await get("/stats/toprefs", token, { ...range, limit: "20" });
    return siteFigures({ hits, refs }, week);
  } catch (err) {
    // The rest of the snapshot is still worth keeping.
    console.warn(`Site visits not read: ${err.message}`);
    return null;
  }
}
