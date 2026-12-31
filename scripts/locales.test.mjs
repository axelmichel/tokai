// The text files (src/locales, issue 169): every text is used, every {value} is filled in, and
// each other language only holds keys English has, with the same {values}.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(root, path), "utf8");
const files = readdirSync(join(root, "src/locales"));
const texts = Object.fromEntries(files.map((name) => [name, JSON.parse(read(`src/locales/${name}`))]));
const en = texts["en.json"];
/** Texts Rust writes in English and the page recognizes (`recognize` in src/lib/i18n.ts). */
const RUST_WORDS = /^(detail|why|check|read|place|told)\./;
const valuesOf = (text) => [...new Set([...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]))].sort();
const code = readdirSync(join(root, "src"), { recursive: true })
  .filter((path) => /\.tsx?$/.test(path) && !path.endsWith(".check.ts"))
  .map((path) => ({ path, text: read(`src/${path}`) }));
/** Rust reads the same files for the tray menus and alerts (`src-tauri/src/text.rs`). */
const rustCode = readdirSync(join(root, "src-tauri/src"), { recursive: true })
  .filter((path) => path.endsWith(".rs"))
  .map((path) => ({ path, text: read(`src-tauri/src/${path}`).split("#[cfg(test)]\nmod tests")[0] }));
const all = [...code, ...rustCode].map((file) => file.text).join("\n");

test("English is sorted by key, with no empty text", () => {
  assert.deepEqual(Object.keys(en), Object.keys(en).sort());
  for (const [key, text] of Object.entries(en)) assert.ok(text.trim(), `${key} is empty`);
});

test("every English text is used", () => {
  // `t(`panel.empty.${source}`)`: the part before the ${} names the group.
  const groups = [...all.matchAll(/`([\w.]+\.)\$\{[^`]*`/g)].map((m) => m[1]);
  const unused = Object.keys(en).filter(
    (key) =>
      !RUST_WORDS.test(key) &&
      !/^(label|cadence)\./.test(key) &&
      !all.includes(`"${key}"`) &&
      !groups.some((g) => key.startsWith(g)),
  );
  assert.deepEqual(unused, []);
});

test("two labels never share an English text, which finds their key", () => {
  const labels = Object.entries(en).flatMap(([key, text]) => (key.startsWith("label.") ? [text] : []));
  assert.equal(new Set(labels).size, labels.length);
});

test("a row value or note the panel recognizes is still what Rust writes", () => {
  const rust = readdirSync(join(root, "src-tauri/src"), { recursive: true })
    .filter((path) => path.endsWith(".rs"))
    .map((path) => read(`src-tauri/src/${path}`))
    .join("\n")
    .replaceAll('\\"', '"');
  for (const [key, text] of Object.entries(en)) {
    if (!RUST_WORDS.test(key)) continue;
    const words = text.split(/\{\w+\}/).filter((part) => /[a-z]/i.test(part));
    for (const part of words) assert.ok(rust.includes(part), `${key}: Rust no longer writes "${part}"`);
  }
});

/** What stands between the parentheses that open at `from`. */
function argumentsAt(text, from) {
  let depth = 0;
  for (let i = from; i < text.length; i++) {
    if (text[i] === "(") depth++;
    if (text[i] === ")" && --depth === 0) return text.slice(from + 1, i);
  }
  return "";
}

test("every {value} is passed where its text is used", () => {
  for (const { path, text } of code) {
    for (const call of text.matchAll(/\bt\(/g)) {
      const args = argumentsAt(text, call.index + 1);
      const outer = args.replace(/\bt\([^()]*\)/g, "");
      for (const [, key] of outer.matchAll(/"([\w.]+)"/g)) {
        for (const value of valuesOf(en[key] ?? "")) {
          assert.match(args, new RegExp(`\\b${value}\\b`), `${path}: ${key} needs {${value}}`);
        }
      }
    }
  }
});

test("every tray and alert text Rust asks for exists", () => {
  for (const { path, text } of rustCode) {
    for (const [, key] of text.matchAll(/"((?:tray|alert)\.(?!json")\w+)"/g)) assert.ok(key in en, `${path}: ${key}`);
  }
});

/** Each `t(` call in Rust with the texts it may ask for. */
const rustCalls = rustCode.flatMap(({ path, text }) =>
  [...text.matchAll(/\bt\(/g)].map((call) => {
    const args = argumentsAt(text, call.index + 1);
    return { path, args, keys: [...args.matchAll(/"([a-z]\w*\.\w+)"/g)].map((m) => m[1]) };
  }),
);

test("Rust passes every {value} its texts need", () => {
  for (const { path, args, keys } of rustCalls) {
    for (const value of keys.flatMap((key) => valuesOf(en[key] ?? ""))) {
      assert.ok(args.includes(`("${value}",`), `${path}: ${keys} needs {${value}}`);
    }
  }
});

test("other languages hold only English's keys, with the same {values}", () => {
  for (const [name, table] of Object.entries(texts)) {
    for (const [key, text] of Object.entries(table)) {
      assert.ok(key in en, `${name}: ${key} is not in en.json`);
      assert.deepEqual(valuesOf(text), valuesOf(en[key]), `${name}: ${key} has other {values}`);
    }
  }
});

test("the site's demo tours know their words in every language", () => {
  const words = read("site/demo.js").match(/const WORDS = \{([\s\S]*?)\n\};/)[1];
  const lines = [...words.matchAll(/^\s*"([^"]+)": \[(.*)\],$/gm)];
  assert.ok(lines.length >= 5);
  for (const [, english, others] of lines) {
    const keys = Object.keys(en).filter((key) => en[key] === english);
    assert.ok(keys.length, `demo.js: "${english}" is no longer a text in en.json`);
    const known = [...others.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    for (const name of ["pt-BR.json", "es.json"]) {
      assert.ok(
        keys.some((key) => known.includes(texts[name][key])),
        `demo.js: "${english}" in ${name}`,
      );
    }
  }
});
