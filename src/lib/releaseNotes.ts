// Release notes as What's new shows them: the hand-written "What's new in
// X.Y.Z" part of a GitHub release body, cut into sections and items.
// Self-contained (no imports), so the site build reads it too
// (scripts/build-site.mjs renders the What's new page from it).

/** A run of text with one style. */
export type Inline =
  | { t: "text"; v: string }
  | { t: "bold"; v: string }
  | { t: "code"; v: string }
  | { t: "link"; v: string; href: string }
  | { t: "mention"; v: string; href: string }
  | { t: "issue"; v: string; href: string };

export type NoteItem = {
  /** The bold lead ("A usage ring per tool in the tray (opt-in)."), when the item has one. */
  title: Inline[] | null;
  body: Inline[];
};

export type SectionKind = "features" | "fixes" | "docs" | "other";

export type NoteSection = { kind: SectionKind; title: string; items: NoteItem[] };

export type ReleaseNotes = {
  version: string;
  /** Text under the heading before the first section. */
  intro: Inline[][];
  sections: NoteSection[];
  /** The "Thanks to …" paragraph. */
  thanks: Inline[] | null;
  /** GitHub handles thanked, in order, without the @. */
  contributors: string[];
};

/** A release as Rust's get_release_notes returns it. */
export type PublishedRelease = { version: string; body: string; publishedAt: string | null; url: string };

const REPO = "https://github.com/rsaz/tokai";
/** How the thanks paragraph starts, in each language the notes come in. */
const THANKS = /^(thanks?|thank you|obrigad[oa]s?|gracias)\b/i;
const HEADING = /^##\s+What['’]s new in v?(\d[\w.-]*)\s*$/i;

function kindOf(title: string): SectionKind {
  const t = title.toLowerCase();
  if (t.startsWith("feature") || t.startsWith("new")) return "features";
  if (t.startsWith("fix")) return "fixes";
  if (t.startsWith("doc")) return "docs";
  return "other";
}

const TOKEN =
  /\*\*(.+?)\*\*|`([^`]+)`|\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)|(?<![\w/])@([A-Za-z0-9-]+)|(?<![\w&])#(\d+)\b/g;

/** Inline markdown: **bold**, `code`, [links](https://…), @handles and issue numbers (# and digits). */
export function parseInline(text: string): Inline[] {
  const out: Inline[] = [];
  let at = 0;
  const push = (part: Inline) => {
    const last = out[out.length - 1];
    if (part.t === "text" && last?.t === "text") last.v += part.v;
    else if (part.t !== "text" || part.v) out.push(part);
  };
  for (const m of text.matchAll(TOKEN)) {
    push({ t: "text", v: text.slice(at, m.index) });
    if (m[1] !== undefined) push({ t: "bold", v: m[1] });
    else if (m[2] !== undefined) push({ t: "code", v: m[2] });
    else if (m[3] !== undefined) push({ t: "link", v: m[3], href: m[4] });
    else if (m[5] !== undefined) push({ t: "mention", v: `@${m[5]}`, href: `https://github.com/${m[5]}` });
    else push({ t: "issue", v: `#${m[6]}`, href: `${REPO}/issues/${m[6]}` });
    at = (m.index ?? 0) + m[0].length;
  }
  push({ t: "text", v: text.slice(at) });
  return out;
}

/** Splits "**Lead.** Rest" into its lead and the rest. */
function item(text: string): NoteItem {
  const lead = text.match(/^\*\*(.+?)\*\*\s*(.*)$/s);
  if (!lead) return { title: null, body: parseInline(text) };
  // "**A dot on the Checkup tab** while …": the lead runs on, so the body keeps the sentence.
  const runsOn = /^[a-z]/.test(lead[2]);
  return { title: parseInline(lead[1]), body: parseInline(runsOn ? text : lead[2]) };
}

/** Plain text of inline runs. */
export function plain(runs: Inline[]): string {
  return runs.map((r) => r.v).join("");
}

/** Reads the notes line by line: headings open sections, bullets items, the rest paragraphs. */
function noteReader(notes: ReleaseNotes) {
  let section: NoteSection | null = null;
  let current: string[] | null = null; // the list item being read
  let para: string[] = [];
  const open = (kind: SectionKind, title: string) => {
    section = { kind, title, items: [] };
    notes.sections.push(section);
    return section;
  };
  const flush = () => {
    if (current) (section ?? open("other", "")).items.push(item(current.join(" ")));
    current = null;
    const text = para.join(" ").trim();
    para = [];
    if (THANKS.test(text)) notes.thanks = parseInline(text);
    else if (text && !section) notes.intro.push(parseInline(text));
  };
  return {
    heading(title: string) {
      flush();
      open(kindOf(title), title.trim());
    },
    bullet(text: string) {
      flush();
      current = [text];
    },
    text(line: string) {
      if (!line) flush();
      else (current ?? para).push(line);
    },
    end: flush,
  };
}

const COMMENT = /<!--([\s\S]*?)-->/g;

/**
 * The part of a release body to read for `language` (issue 169). A release carries its
 * translations at the end of its body, each in a comment GitHub does not show:
 * `<!-- notes:pt-BR`, the same notes in that language under the same English headings,
 * then `-->`. A release without one is read in English.
 */
function bodyIn(body: string, language: string): string {
  const marker = `notes:${language}`;
  const translated = [...body.matchAll(COMMENT)]
    .map((m) => m[1].trim())
    .find((text) => text.split(/\s/, 1)[0] === marker);
  return translated ?? body.replace(COMMENT, "");
}

/**
 * The "What's new in X.Y.Z" part of a release body, or null while the
 * release has only its install text (notes are added after publishing).
 */
export function parseReleaseNotes(release: string, language = "en"): ReleaseNotes | null {
  const body = bodyIn(release, language);
  const lines = body.replace(/\r\n?/g, "\n").split("\n");
  const start = lines.findIndex((line) => HEADING.test(line.trim()));
  if (start < 0) return null;
  const notes: ReleaseNotes = {
    version: (lines[start].trim().match(HEADING) as RegExpMatchArray)[1],
    intro: [],
    sections: [],
    thanks: null,
    contributors: [],
  };
  const read = noteReader(notes);
  for (const raw of lines.slice(start + 1)) {
    const line = raw.trim();
    // A rule or the next level-2 heading (the install text, What's Changed) ends the notes.
    if (/^-{3,}$|^\*{3,}$|^##\s/.test(line)) break;
    const heading = line.match(/^###\s+(.+)$/);
    const bullet = line.match(/^[-*]\s+(.*)$/);
    if (heading) read.heading(heading[1]);
    else if (bullet) read.bullet(bullet[1]);
    else read.text(line);
  }
  read.end();
  notes.sections = notes.sections.filter((s) => s.items.length);
  const handles = (notes.thanks ?? []).filter((r) => r.t === "mention").map((r) => r.v.slice(1));
  notes.contributors = [...new Set(handles)];
  return notes;
}

/** Compares two versions (1.10.0 > 1.9.0; a pre-release sorts before its release). */
export function compareVersions(a: string, b: string): number {
  const split = (v: string) => {
    const [core, pre] = v.replace(/^v/, "").split("-", 2);
    return { nums: core.split(".").map((n) => Number.parseInt(n, 10) || 0), pre: pre ?? null };
  };
  const x = split(a);
  const y = split(b);
  for (let i = 0; i < Math.max(x.nums.length, y.nums.length); i++) {
    const d = (x.nums[i] ?? 0) - (y.nums[i] ?? 0);
    if (d) return Math.sign(d);
  }
  if (x.pre === y.pre) return 0;
  if (x.pre === null) return 1;
  if (y.pre === null) return -1;
  return x.pre < y.pre ? -1 : 1;
}

/**
 * Releases after `from` up to and including `to`, newest first, with their
 * notes (null where the notes are not written yet). `from` null: `to` alone.
 */
export function releasesBetween(
  releases: PublishedRelease[],
  from: string | null,
  to: string,
  max = 5,
  language = "en",
): { release: PublishedRelease; notes: ReleaseNotes | null }[] {
  return releases
    .filter(
      (r) => compareVersions(r.version, to) <= 0 && (from ? compareVersions(r.version, from) > 0 : r.version === to),
    )
    .sort((a, b) => compareVersions(b.version, a.version))
    .slice(0, max)
    .map((release) => ({ release, notes: parseReleaseNotes(release.body, language) }));
}
