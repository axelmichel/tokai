/**
 * Self-check for Settings search. Run: `node src/features/settings/search.check.ts`.
 * Prints "settings search checks passed" or throws with every failure.
 */
import { highlightParts, matches, queryWords } from "./search.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}

// Words: lowercased, blanks dropped. No words keeps everything.
assert(JSON.stringify(queryWords("  Start   AT login ")) === '["start","at","login"]', "query words");
assert(queryWords("   ").length === 0 && matches("anything", []), "an empty query keeps every row");

// Every word must appear, anywhere and in any order, across the section title and the row's text.
const telegram = "Notifications On your phone Telegram Every alert also goes to a Telegram chat bot token chat id";
assert(matches(telegram, queryWords("notifications telegram")), "section title plus row label");
assert(matches(telegram, queryWords("BOT token")), "search words, any case");
assert(!matches(telegram, queryWords("telegram ntfy")), "a word that is missing drops the row");
assert(matches("Start at login autostart boot", queryWords("autost")), "part of a word is enough");

// Highlight: each place a word appears is marked; overlapping words merge into one mark.
const parts = highlightParts("Start at login", queryWords("log at"));
assert(
  JSON.stringify(parts) ===
    JSON.stringify([
      { text: "Start ", hit: false },
      { text: "at", hit: true },
      { text: " ", hit: false },
      { text: "log", hit: true },
      { text: "in", hit: false },
    ]),
  `highlight: ${JSON.stringify(parts)}`,
);
const merged = highlightParts("Opacity", queryWords("opa pac"));
assert(merged.length === 2 && merged[0].text === "Opac" && merged[0].hit, `overlaps merge: ${JSON.stringify(merged)}`);
const accents = highlightParts("Notificações", queryWords("notificacoes"));
assert(accents.length === 1 && accents[0].hit, `accents do not matter: ${JSON.stringify(accents)}`);
assert(matches("Notificações", queryWords("AÇÕES")), "an accent typed matches too");
assert(highlightParts("Theme", []).length === 1, "no words, no marks");

if (failures.length) throw new Error(`settings search checks failed:\n${failures.join("\n")}`);
console.log("settings search checks passed");
