/**
 * Self-check for releaseNotes. Run: `node src/lib/releaseNotes.check.ts` (Node 22.18+).
 */
import { compareVersions, parseInline, parseReleaseNotes, plain, releasesBetween } from "./releaseNotes.ts";

const failures: string[] = [];
const assert = (ok: unknown, msg: string) => void (ok || failures.push(msg));

const BODY = `## What's new in 1.8.0

### Features
- **A usage ring per tool in the tray (opt-in).** Turn on **A ring per tool** in
  **Settings → Tray and startup**, see \`tray.json\`.
- **"Limit reached" on the All tab.** A tool that cannot be used says so.

### Fixes
- **Tray menu actions run once.** After the tray icon had been switched off and on (#46).

### Docs
- The guide covers the rings, see [the guide](https://rsaz.github.io/tokai/docs/).

Thanks to @jonit-dev for building the tray rings (#43), and to @alexbenfica and @jonit-dev for reports.

---

Install with one command: https://rsaz.github.io/tokai/#install

## What's Changed
* Tray: rings by @rsaz in https://github.com/rsaz/tokai/pull/55`;

// The hand-written part, cut into sections.
{
  const notes = parseReleaseNotes(BODY);
  assert(notes?.version === "1.8.0", `version ${notes?.version}`);
  assert(notes?.sections.map((s) => s.kind).join() === "features,fixes,docs", "section kinds");
  const first = notes?.sections[0].items[0];
  assert(first && plain(first.title ?? []) === "A usage ring per tool in the tray (opt-in).", "bold lead is the title");
  assert(
    first && plain(first.body) === "Turn on A ring per tool in Settings → Tray and startup, see tray.json.",
    `continuation joins the item: ${first && plain(first.body)}`,
  );
  assert(
    first?.body.some((r) => r.t === "code" && r.v === "tray.json"),
    "code run",
  );
  const docs = notes?.sections[2].items[0];
  assert(docs?.title === null, "an item with no bold lead has no title");
  assert(
    docs?.body.some((r) => r.t === "link" && r.href === "https://rsaz.github.io/tokai/docs/"),
    "link run",
  );
  assert(notes?.contributors.join() === "jonit-dev,alexbenfica", `contributors ${notes?.contributors}`);
  assert(!JSON.stringify(notes).includes("Install with one command"), "stops at the rule above the install text");
  assert(!JSON.stringify(notes).includes("What's Changed"), "What's Changed is left out");
}

// Translations travel in comments at the end of the body; a language without one reads English.
{
  const body = `${BODY}

<!-- notes:pt-BR
## What's new in 1.8.0

### Features
- **Um anel por ferramenta.** Ligue em Configurações.

### Fixes
- **Menu da bandeja.** Corrigido.

Obrigado a @jonit-dev.
-->`;
  const pt = parseReleaseNotes(body, "pt-BR");
  assert(pt?.sections.map((s) => s.kind).join() === "features,fixes", "translated sections keep their kind");
  assert(plain(pt?.sections[0].items[0].title ?? []) === "Um anel por ferramenta.", "the translated title");
  assert(pt?.contributors.join() === "jonit-dev", "translated thanks still name people");
  const same = JSON.stringify(parseReleaseNotes(BODY));
  assert(JSON.stringify(parseReleaseNotes(body)) === same, "English does not see the translation");
  assert(JSON.stringify(parseReleaseNotes(body, "es")) === same, "no Spanish: English");
}

// A bold lead that runs on into its sentence keeps the sentence as the body.
{
  const notes = parseReleaseNotes(
    "## What's new in 1.8.0\n\n### Features\n- **A dot on the Checkup tab** while a setting misses.",
  );
  const it = notes?.sections[0].items[0];
  assert(
    it && plain(it.body) === "A dot on the Checkup tab while a setting misses.",
    `run-on lead: ${it && plain(it.body)}`,
  );
}

// A release that has only its install text has no notes yet.
assert(parseReleaseNotes("Install with one command: https://rsaz.github.io/tokai/#install") === null, "no notes");

// Inline references.
{
  const runs = parseInline("Fixed (#46) for @jonit-dev, not an email a@b.c or C#1");
  assert(
    runs.some((r) => r.t === "issue" && r.href.endsWith("/issues/46")),
    "issue ref",
  );
  assert(
    runs.some((r) => r.t === "mention" && r.v === "@jonit-dev"),
    "mention",
  );
  assert(runs.filter((r) => r.t === "mention").length === 1, "an email is not a mention");
  assert(runs.filter((r) => r.t === "issue").length === 1, "C#1 is not an issue");
}

// Versions.
assert(compareVersions("1.10.0", "1.9.0") > 0, "1.10 > 1.9");
assert(compareVersions("v1.9.0", "1.9.0") === 0, "v prefix");
assert(compareVersions("1.9.0-rc.1", "1.9.0") < 0, "rc before release");
assert(compareVersions("1.8.0", "1.9.0-rc.1") < 0, "older release before rc");

// Catching up across skipped releases, newest first.
{
  const rel = (version: string, body = `## What's new in ${version}\n\n- **Thing.** x`) => ({
    version,
    body,
    publishedAt: null,
    url: `https://github.com/rsaz/tokai/releases/tag/v${version}`,
  });
  const list = [rel("1.11.0"), rel("1.10.0", "Install text only"), rel("1.9.0"), rel("1.8.0")];
  const between = releasesBetween(list, "1.8.0", "1.10.0");
  assert(between.map((b) => b.release.version).join() === "1.10.0,1.9.0", "after from, up to to");
  assert(between[0].notes === null && between[1].notes !== null, "unwritten notes are null");
  assert(
    releasesBetween(list, null, "1.9.0")
      .map((b) => b.release.version)
      .join() === "1.9.0",
    "to alone",
  );
}

if (failures.length) throw new Error(`releaseNotes checks failed:\n${failures.join("\n")}`);
console.log("releaseNotes checks passed");
