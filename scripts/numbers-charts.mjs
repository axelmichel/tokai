// The Numbers page's pieces (#102): plain HTML and SVG strings, one measure
// per chart in one hue (the site's accent), labels in the text inks, a
// <title> on every mark for hover. Data shaping lives in numbers-page.mjs.

export const html = (text) =>
  String(text).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
export const NUM = new Intl.NumberFormat("en");
export const DATE = new Intl.DateTimeFormat("en", { year: "numeric", month: "long", day: "numeric", timeZone: "UTC" });
const SHORT = new Intl.DateTimeFormat("en", { month: "short", day: "numeric", timeZone: "UTC" });
export const short = (iso) => SHORT.format(new Date(iso));
const pct = (part, whole) => (whole ? Math.round((part / whole) * 100) : 0);

const text = (x, y, value, anchor = "start", cls = "chart__label") =>
  `<text class="${cls}" x="${x.toFixed(1)}" y="${y.toFixed(1)}" text-anchor="${anchor}">${html(value)}</text>`;

/** One stat of the strip under the headline. */
export function stat(value, label, note = "") {
  return `<div class="stat"><dt class="stat__label">${html(label)}</dt><dd class="stat__value num">${value}</dd>${note ? `<dd class="stat__note">${note}</dd>` : ""}</div>`;
}

/**
 * The platforms' shares as one bar, each part labeled with its name and share
 * (identity is the label; one hue, stepped from strong to light by size).
 */
export function splitBar(platforms, total) {
  const steps = ["", " split__part--2", " split__part--3"];
  const parts = [...platforms]
    .sort((a, b) => b.value - a.value)
    .map(
      (p, i) =>
        `<div class="split__part${steps[i] ?? steps[2]}" style="flex-grow:${p.value}"><span class="split__fill" title="${html(p.name)}: ${NUM.format(p.value)} downloads"></span><span class="split__name">${html(p.name)}</span><span class="split__pct num">${pct(p.value, total)}%</span></div>`,
    )
    .join("");
  return `<div class="split" role="img" aria-label="Downloads by platform: ${platforms.map((p) => `${html(p.name)} ${pct(p.value, total)}%`).join(", ")}">${parts}</div>`;
}

/** A card per platform: its count, share of `unit`, and each kind as a thin bar. */
export function platformCards(platforms, total, unit = "downloads") {
  return `<div class="platforms">${platforms
    .map((p) => {
      const max = Math.max(1, ...p.kinds.map((k) => k.value));
      const kinds = p.kinds
        .map(
          (k) =>
            `<li><span class="kind__name">${html(k.label)}</span><span class="kind__track" aria-hidden="true"><span class="kind__fill" style="width:${((k.value / max) * 100).toFixed(1)}%"></span></span><span class="kind__value num">${NUM.format(k.value)}</span></li>`,
        )
        .join("");
      return `<article class="platform"><h3 class="platform__name">${html(p.name)}</h3><p class="platform__value num">${NUM.format(p.value)}</p><p class="platform__share">${pct(p.value, total)}% of ${html(unit)}</p><ul class="kinds" aria-label="${html(p.name)}: ${html(unit)} by kind">${kinds}</ul></article>`;
    })
    .join("")}</div>`;
}

/**
 * Downloads per release, oldest to newest: the latest in full accent, its
 * label and the busiest one's above them, the first and last dates below.
 */
export function releaseColumns(releases, downloadsOf) {
  if (!releases.length) return "";
  const [w, h, top, bottom] = [720, 210, 30, 30];
  const plot = h - top - bottom;
  const values = releases.map(downloadsOf);
  const max = Math.max(1, ...values);
  const slot = w / releases.length;
  const bw = Math.max(3, Math.min(28, slot * 0.62));
  const busiest = values.indexOf(Math.max(...values));
  const last = releases.length - 1;
  const cols = releases
    .map((r, i) => {
      const bh = Math.max(2, (values[i] / max) * plot);
      const x = i * slot + (slot - bw) / 2;
      const cls = i === last ? "col col--latest" : "col";
      const checks = r.counts.updateChecks === undefined ? "" : `, ${NUM.format(r.counts.updateChecks)} update checks`;
      const mark = `<rect class="${cls}" x="${x.toFixed(1)}" y="${(top + plot - bh).toFixed(1)}" width="${bw.toFixed(1)}" height="${bh.toFixed(1)}" rx="3"><title>${html(r.tag.replace(/^v/, ""))}, ${short(r.publishedAt)}: ${NUM.format(values[i])} downloads${checks}</title></rect>`;
      const labels = new Set([busiest, last]).has(i)
        ? text(
            i === last ? x + bw : x + bw / 2,
            top + plot - bh - 8,
            `${r.tag.replace(/^v/, "")} · ${NUM.format(values[i])}`,
            i === last ? "end" : "middle",
            "chart__value",
          )
        : "";
      return mark + labels;
    })
    .join("");
  const axis = [
    `<line class="chart__base" x1="0" x2="${w}" y1="${top + plot}" y2="${top + plot}"/>`,
    text(0, h - 8, short(releases[0].publishedAt)),
    text(w, h - 8, short(releases[last].publishedAt), "end"),
  ].join("");
  return `<svg class="chart" viewBox="0 0 ${w} ${h}" role="img" aria-label="Downloads per release, oldest to newest">${axis}${cols}</svg>`;
}

/** Stars per weekly reading, both ends labeled with value and date. */
export function starLine(points) {
  if (points.length < 2) return "";
  const [w, h, left, right, top, bottom] = [720, 190, 10, 44, 28, 30];
  const values = points.map((p) => p.value);
  const [lo, hi] = [Math.min(...values), Math.max(...values)];
  const x = (i) => left + (i / (points.length - 1)) * (w - left - right);
  // No change at all: a level line through the middle, not along the floor.
  const y = (v) => (hi === lo ? (top + h - bottom) / 2 : h - bottom - ((v - lo) / (hi - lo)) * (h - top - bottom));
  const path = points.map((p, i) => `${i ? "L" : "M"}${x(i).toFixed(1)},${y(p.value).toFixed(1)}`).join(" ");
  const area = `${path} L${x(points.length - 1).toFixed(1)},${h - bottom} L${x(0).toFixed(1)},${h - bottom} Z`;
  const dots = points
    .map(
      (p, i) =>
        `<circle cx="${x(i).toFixed(1)}" cy="${y(p.value).toFixed(1)}" r="4"><title>${html(short(p.at))}: ${NUM.format(p.value)} stars</title></circle>`,
    )
    .join("");
  const [first, end] = [points[0], points.at(-1)];
  const labels = [
    text(x(0), y(first.value) - 12, NUM.format(first.value), "start", "chart__value"),
    text(x(points.length - 1), y(end.value) - 12, NUM.format(end.value), "end", "chart__value"),
    text(x(0), h - 8, short(first.at)),
    text(x(points.length - 1), h - 8, short(end.at), "end"),
  ].join("");
  return `<svg class="chart chart--line" viewBox="0 0 ${w} ${h}" role="img" aria-label="GitHub stars per weekly reading"><path class="line__area" d="${area}"/><path class="line__path" d="${path}"/>${dots}${labels}</svg>`;
}

/** Views per day, with the date range and the busiest day. */
export function viewColumns(days) {
  return dayColumns(days, "views", "Repository views per day");
}

/**
 * One column per day of `days` ({ date, count, uniques? }), counted in `unit`,
 * with the date range and the busiest day.
 */
export function dayColumns(days, unit, label) {
  if (!days.length) return "";
  const [w, h, top, bottom] = [720, 180, 26, 30];
  const plot = h - top - bottom;
  const max = Math.max(1, ...days.map((d) => d.count));
  const slot = w / days.length;
  const bw = Math.max(3, Math.min(24, slot * 0.6));
  const busiest = days.reduce((a, b) => (b.count > a.count ? b : a));
  const cols = days
    .map((d, i) => {
      const bh = Math.max(2, (d.count / max) * plot);
      return `<rect class="${d === busiest ? "col col--latest" : "col"}" x="${(i * slot + (slot - bw) / 2).toFixed(1)}" y="${(top + plot - bh).toFixed(1)}" width="${bw.toFixed(1)}" height="${bh.toFixed(1)}" rx="3"><title>${html(short(d.date))}: ${NUM.format(d.count)} ${unit}${d.uniques === undefined ? "" : `, ${NUM.format(d.uniques)} visitors`}</title></rect>`;
    })
    .join("");
  const axis = [
    `<line class="chart__base" x1="0" x2="${w}" y1="${top + plot}" y2="${top + plot}"/>`,
    text(0, 14, `Busiest day: ${NUM.format(busiest.count)} ${unit} on ${short(busiest.date)}`),
    text(0, h - 8, short(days[0].date)),
    text(w, h - 8, short(days.at(-1).date), "end"),
  ].join("");
  return `<svg class="chart" viewBox="0 0 ${w} ${h}" role="img" aria-label="${html(label)}">${axis}${cols}</svg>`;
}

/** Referring sites as labeled bars. */
export function referrerBars(referrers) {
  return bars(
    referrers.map((r) => ({ name: r.site, value: r.count })),
    "Views by referring site, last 14 days",
  );
}

/** Labeled bars ({ name, value }), longest for the largest value. */
export function bars(rows, label) {
  const max = Math.max(1, ...rows.map((r) => r.value));
  return `<ul class="kinds kinds--wide" aria-label="${html(label)}">${rows
    .map(
      (r) =>
        `<li><span class="kind__name" title="${html(r.name)}">${html(r.name)}</span><span class="kind__track" aria-hidden="true"><span class="kind__fill" style="width:${((r.value / max) * 100).toFixed(1)}%"></span></span><span class="kind__value num">${NUM.format(r.value)}</span></li>`,
    )
    .join("")}</ul>`;
}
