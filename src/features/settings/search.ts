/**
 * Settings search: which rows a query keeps, and which words of a label to mark.
 * A row matches when every word of the query appears in its text: the section and
 * group titles above it, its label, its hint and its extra search words (synonyms
 * such as "autostart" for Start at login). So "notifications telegram" finds the
 * Telegram row, and "notifications" alone keeps the whole Notifications section.
 */

/** Lowercase and without accents, so "notificacoes" finds "Notificações". One character stays one character. */
const fold = (text: string): string =>
  Array.from({ length: text.length }, (_, i) => text[i].normalize("NFD")[0].toLowerCase()[0]).join("");

/** The query's words, lowercased. An empty query keeps every row. */
export function queryWords(query: string): string[] {
  return fold(query).split(/\s+/).filter(Boolean);
}

/** Every word appears somewhere in `text`. */
export function matches(text: string, words: readonly string[]): boolean {
  if (words.length === 0) return true;
  const hay = fold(text);
  return words.every((word) => hay.includes(word));
}

/** `text` cut into plain and marked pieces: each place a query word appears is marked. */
export function highlightParts(text: string, words: readonly string[]): { text: string; hit: boolean }[] {
  if (words.length === 0) return [{ text, hit: false }];
  const lower = fold(text);
  const hit = new Array<boolean>(text.length).fill(false);
  for (const word of words) {
    for (let at = lower.indexOf(word); at !== -1; at = lower.indexOf(word, at + 1)) {
      hit.fill(true, at, at + word.length);
    }
  }
  const parts: { text: string; hit: boolean }[] = [];
  for (let i = 0; i < text.length; i++) {
    const last = parts[parts.length - 1];
    if (last && last.hit === hit[i]) last.text += text[i];
    else parts.push({ text: text[i], hit: hit[i] });
  }
  return parts;
}
