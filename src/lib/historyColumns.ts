/** The Usage chart's columns: buckets grouped into local hours, days, weeks or months. */
import { freshTokens, middle, seriesKey } from "./history.ts";
import { type RangeKey, rangeStart } from "./historyRanges.ts";
import { t } from "./i18n.ts";
import { dateLocale } from "./language.ts";
import type { HourBucket } from "./types";

export type Column = {
  /** Local start of the slot, unix seconds. */
  start: number;
  label: string;
  /** Full label for tooltips. */
  title: string;
  /** Tokens by series: the tool, or `claude@<key>` for a further Claude account (see series.ts). */
  bySource: Record<string, number>;
  total: number;
};

const emptySources = (): Record<string, number> => ({ claude: 0, codex: 0, cursor: 0, opencode: 0, agy: 0 });

function addBucket(col: Column | undefined, b: HourBucket): void {
  if (!col) return;
  const key = seriesKey(b);
  col.bySource[key] = (col.bySource[key] ?? 0) + freshTokens(b);
  col.total += freshTokens(b);
}

/** Hourly columns for Today, then daily, weekly (90D, 12M) and monthly (24M) ones, in local time. */
export function columns(buckets: HourBucket[], range: RangeKey, now = new Date()): Column[] {
  switch (range) {
    case "today":
      return hourColumns(buckets, now);
    case "7d":
    case "30d":
      return dayColumns(buckets, range === "7d" ? 7 : 30, now);
    case "90d":
    case "12m":
      return weekColumns(buckets, range, now);
    case "24m":
      return monthColumns(buckets, now);
  }
}

function hourColumns(buckets: HourBucket[], now: Date): Column[] {
  const cols: Column[] = [];
  // Slots step through real instants, so a fall-back day has 25 and a
  // spring-forward day 23, and a repeated hour keeps its own slot.
  const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime() / 1000;
  const next = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).getTime() / 1000;
  const hh = (secs: number) => String(new Date(secs * 1000).getHours()).padStart(2, "0");
  const zone = (secs: number) =>
    new Intl.DateTimeFormat(dateLocale(), { timeZoneName: "short" })
      .formatToParts(new Date(secs * 1000))
      .find((p) => p.type === "timeZoneName")?.value ?? "";
  const oddDay = next - midnight !== 86_400;
  for (let start = midnight; start < next; start += 3600) {
    const h = new Date(start * 1000).getHours();
    cols.push({
      start,
      label: h % 6 === 0 ? `${hh(start)}:00` : "",
      title: `${hh(start)}:00–${hh(start + 3600)}:00${oddDay ? ` ${zone(start)}` : ""}`,
      bySource: emptySources(),
      total: 0,
    });
  }
  for (const b of buckets) addBucket(cols[Math.floor((middle(b) - midnight) / 3600)], b);
  return cols;
}

function dayLabel(day: Date, days: number, ago: number): string {
  if (days === 7) return day.toLocaleDateString(dateLocale(), { weekday: "short" });
  return ago % 5 === 0 ? day.toLocaleDateString(dateLocale(), { month: "short", day: "numeric" }) : "";
}

function dayColumns(buckets: HourBucket[], days: number, now: Date): Column[] {
  const cols: Column[] = [];
  const index = new Map<string, Column>();
  for (let d = days - 1; d >= 0; d--) {
    const day = new Date(now.getFullYear(), now.getMonth(), now.getDate() - d);
    const col: Column = {
      start: Math.floor(day.getTime() / 1000),
      label: dayLabel(day, days, d),
      title: day.toLocaleDateString(dateLocale(), { weekday: "short", month: "short", day: "numeric" }),
      bySource: emptySources(),
      total: 0,
    };
    index.set(day.toDateString(), col);
    cols.push(col);
  }
  for (const b of buckets) addBucket(index.get(new Date(middle(b) * 1000).toDateString()), b);
  return cols;
}

const secs = (d: Date) => Math.floor(d.getTime() / 1000);

/** Puts each bucket in the last column that starts at or before it. Columns are in order. */
function fill(cols: Column[], buckets: HourBucket[]): Column[] {
  const newestFirst = [...cols].reverse();
  const columnOf = (b: HourBucket) => newestFirst.find((c) => c.start <= middle(b));
  for (const b of buckets) addBucket(columnOf(b), b);
  return cols;
}

/** Monday to Sunday. Labels: every other week's Monday (90D), or each month where it begins (12M). */
function weekColumns(buckets: HourBucket[], range: RangeKey, now: Date): Column[] {
  const cols: Column[] = [];
  const first = new Date(rangeStart(range, now) * 1000);
  const step = (n: number) => new Date(first.getFullYear(), first.getMonth(), first.getDate() + n);
  for (let n = 0; step(n) <= now; n += 7) {
    const [monday, sunday] = [step(n), step(n + 6)];
    const label = range === "90d" ? (n % 14 === 0 ? dayMonth(monday) : "") : sunday.getDate() <= 7 ? month(sunday) : "";
    const year = sunday.getFullYear() === now.getFullYear() ? "" : `, ${sunday.getFullYear()}`;
    const period = `${dayMonth(monday)} – ${dayMonth(sunday)}${year}`;
    const title = sunday > now ? t("long.soFar", { period }) : period;
    cols.push({ start: secs(monday), label, title, bySource: emptySources(), total: 0 });
  }
  return fill(cols, buckets);
}

/** Calendar months, the first of each quarter labelled. */
function monthColumns(buckets: HourBucket[], now: Date): Column[] {
  const cols: Column[] = [];
  const first = new Date(rangeStart("24m", now) * 1000);
  const step = (n: number) => new Date(first.getFullYear(), first.getMonth() + n, 1);
  for (let n = 0; step(n) <= now; n++) {
    const day = step(n);
    const name = day.toLocaleDateString(dateLocale(), { month: "long", year: "numeric" });
    cols.push({
      start: secs(day),
      label: day.getMonth() % 3 === 0 ? month(day) : "",
      title: step(n + 1) > now ? t("long.soFar", { period: name }) : name,
      bySource: emptySources(),
      total: 0,
    });
  }
  return fill(cols, buckets);
}

const dayMonth = (d: Date) => d.toLocaleDateString(dateLocale(), { month: "short", day: "numeric" });

/** "Apr"; January shows its year, so a long axis says where one year ends. */
const month = (d: Date) =>
  d.getMonth() === 0 ? String(d.getFullYear()) : d.toLocaleDateString(dateLocale(), { month: "short" });
