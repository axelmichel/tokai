// What's new as a sequence of slides: one per feature, one for the fixes and
// docs of each release, and a finale that thanks the contributors. Built from
// the releases between the version last seen and the running one.
import { type TextKey, t } from "./i18n.ts";
import {
  type Inline,
  type NoteItem,
  type PublishedRelease,
  plain,
  type ReleaseNotes,
  releasesBetween,
} from "./releaseNotes.ts";

export type Slide =
  | { kind: "feature"; version: string; item: NoteItem; n: number; of: number; seed: string }
  | { kind: "fixes"; version: string; fixes: NoteItem[]; docs: NoteItem[] }
  /** Releases whose notes are not written yet (or could not be read): a link to the site. */
  | { kind: "missing"; versions: string[] }
  | { kind: "finale"; contributors: string[]; thanks: Inline[][] };

export type Tour = {
  slides: Slide[];
  /** Releases covered, newest first. */
  versions: string[];
  features: number;
  fixes: number;
};

function featureSlides(version: string, notes: ReleaseNotes): Slide[] {
  const items = notes.sections.filter((s) => s.kind === "features" || s.kind === "other").flatMap((s) => s.items);
  return items.map((item, i) => ({
    kind: "feature",
    version,
    item,
    n: i + 1,
    of: items.length,
    seed: plain(item.title ?? item.body),
  }));
}

export function buildTour(list: PublishedRelease[], from: string | null, to: string, language = "en"): Tour {
  const found = releasesBetween(list, from, to, undefined, language);
  const slides: Slide[] = [];
  const missing: string[] = [];
  const thanks: Inline[][] = [];
  const contributors: string[] = [];
  let features = 0;
  let fixes = 0;
  for (const { release, notes } of found) {
    if (!notes) {
      missing.push(release.version);
      continue;
    }
    const feats = featureSlides(release.version, notes);
    features += feats.length;
    slides.push(...feats);
    const fixItems = notes.sections.filter((s) => s.kind === "fixes").flatMap((s) => s.items);
    const docItems = notes.sections.filter((s) => s.kind === "docs").flatMap((s) => s.items);
    fixes += fixItems.length;
    if (fixItems.length || docItems.length) {
      slides.push({ kind: "fixes", version: release.version, fixes: fixItems, docs: docItems });
    }
    if (notes.thanks) thanks.push(notes.thanks);
    for (const who of notes.contributors) if (!contributors.includes(who)) contributors.push(who);
  }
  // The running version is not on GitHub's list yet (offline, or an old cached list).
  if (!found.some(({ release }) => release.version === to)) missing.unshift(to);
  if (missing.length) slides.push({ kind: "missing", versions: missing });
  slides.push({ kind: "finale", contributors, thanks });
  const versions = [...new Set([to, ...found.map(({ release }) => release.version)])];
  return { slides, versions, features, fixes };
}

/** The intro's line under the title: what the tour holds. */
export function tourSummary(tour: Tour, from: string | null, loading: boolean): string {
  if (loading) return t("whatsNew.reading");
  if (!tour.features && !tour.fixes) return t("whatsNew.readElsewhere");
  const count = (n: number, one: TextKey, many: TextKey) => (n ? t(n === 1 ? one : many, { count: n }) : "");
  const parts = [
    count(tour.features, "whatsNew.feature", "whatsNew.features"),
    count(tour.fixes, "whatsNew.fix", "whatsNew.fixes"),
  ];
  const since =
    tour.versions.length > 1 && from ? t("whatsNew.since", { count: tour.versions.length, version: from }) : "";
  return [since, ...parts].filter(Boolean).join(" · ");
}
