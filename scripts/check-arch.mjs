#!/usr/bin/env node
// Tokai architecture guard (PRD-001). Zero dependencies.
//
//   node scripts/check-arch.mjs            check the repository
//   node scripts/check-arch.mjs --update   lower or drop ratchet entries that shrank (never raises one)
//
// Rules:
// 1. Size ratchet: .ts/.tsx/.mjs files and Rust production code (lines before
//    `#[cfg(test)] mod`) stay at or under 350 lines, .css at or under 500. A file
//    already larger is listed in scripts/size-ratchet.json and may only shrink.
// 2. Theme tokens: no raw #hex colors in src/ outside tokens, themes, mocks,
//    theme.ts and *.check.ts self-checks (their fixtures are other tools' colors,
//    never drawn). Legacy files keep a ceiling count in the ratchet that may only fall.
// 3. Boundaries: HOME/USERPROFILE only through providers/paths.rs, no sqlite3
//    binary, src/mocks/ imported only by src/lib/{usage,history,sessions,checkup,updates}.ts,
//    no eprintln! in Rust outside tests (log! instead).
// 4. Suppressions: every Rust #[allow]/#[expect] carries `reason = "..."` (or a
//    `// JUSTIFIED:` line above it); every biome-ignore states a reason after `:`.

import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";

export const CAPS = { code: 350, css: 500 };
const RATCHET = "scripts/size-ratchet.json";
const HEX_ALLOWED = [
  /^src\/styles\/tokens\.css$/,
  /^src\/themes\//,
  /^src\/mocks\//,
  /^src\/lib\/theme\.ts$/,
  /\.check\.ts$/,
];
const MOCK_IMPORTERS = new Set([
  "src/lib/usage.ts",
  "src/lib/history.ts",
  "src/lib/sessions.ts",
  "src/lib/checkup.ts",
  "src/lib/updates.ts",
]);
const HEX = /(?<![\w&])#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})\b/g;

function walk(root, dir, out) {
  const abs = join(root, dir);
  if (!existsSync(abs)) return out;
  for (const entry of readdirSync(abs, { withFileTypes: true })) {
    const rel = `${dir}/${entry.name}`;
    if (entry.isDirectory()) walk(root, rel, out);
    else out.push(rel);
  }
  return out;
}

/** Lines that count toward the cap: Rust stops at its test module. */
export function countedLines(path, text) {
  const lines = text.split("\n");
  if (text.endsWith("\n")) lines.pop();
  if (!path.endsWith(".rs")) return lines.length;
  for (let i = 0; i < lines.length; i++) {
    if (!/^#\[cfg\(test\)\]/.test(lines[i])) continue;
    const next = lines.slice(i + 1).find((l) => l.trim() !== "");
    if (next && /^(pub(\(\w+\))? )?mod /.test(next)) return i;
  }
  return lines.length;
}

function capFor(path) {
  return path.endsWith(".css") ? CAPS.css : CAPS.code;
}

function sizeFiles(root) {
  const front = walk(root, "src", []).filter((p) => /\.(ts|tsx|css)$/.test(p));
  const scripts = walk(root, "scripts", []).filter((p) => p.endsWith(".mjs"));
  const rust = walk(root, "src-tauri/src", []).filter((p) => p.endsWith(".rs"));
  return [...front, ...scripts, ...rust];
}

function checkRatchet(kind, current, recorded, limit, errors, ratchet) {
  for (const [path, count] of Object.entries(current)) {
    const ceiling = recorded[path] ?? limit(path);
    if (count > ceiling) {
      errors.push(`${path}: ${count} ${kind}, above ${ceiling}. Split it instead of growing it.`);
    }
  }
  for (const [path, ceiling] of Object.entries(recorded)) {
    const count = current[path] ?? 0;
    if (count >= ceiling) continue;
    if (ratchet) {
      if (count > limit(path)) recorded[path] = count;
      else delete recorded[path];
    } else {
      errors.push(`${path}: ${kind} fell to ${count} (ratchet ${ceiling}). Run \`npm run check:arch -- --update\`.`);
    }
  }
}

function attributeEnd(lines, start) {
  let depth = 0;
  for (let i = start; i < lines.length; i++) {
    for (const ch of lines[i]) {
      if (ch === "[") depth++;
      if (ch === "]" && --depth === 0) return i;
    }
  }
  return lines.length - 1;
}

function checkRust(path, text, errors) {
  if (path !== "src-tauri/src/providers/paths.rs" && /env::var(_os)?\(\s*"(HOME|USERPROFILE)"/.test(text)) {
    errors.push(`${path}: read HOME/USERPROFILE through providers::paths (Windows has no HOME).`);
  }
  if (/Command::new\(\s*"sqlite3"/.test(text)) {
    errors.push(`${path}: use the bundled rusqlite, not a sqlite3 binary.`);
  }
  // eprintln! panics when stderr is gone (the terminal that started Tokai
  // closed), which aborts a release build. Tests may use it.
  const code = text.split(/^#\[cfg\(test\)\]/m)[0];
  if (/\beprintln!\(/.test(code.replace(/^\s*\/\/.*$/gm, ""))) {
    errors.push(`${path}: log with log!(...), not eprintln!, which panics when stderr is closed.`);
  }
  const lines = text.split("\n");
  lines.forEach((line, i) => {
    if (!/^\s*#!?\[(allow|expect)\(/.test(line)) return;
    const attr = lines.slice(i, attributeEnd(lines, i) + 1).join("\n");
    const justified = /reason\s*=\s*"[^"]+"/.test(attr) || /\/\/\s*JUSTIFIED:\s*\S/.test(lines[i - 1] ?? "");
    if (!justified) errors.push(`${path}:${i + 1}: add \`reason = "..."\` to this lint suppression.`);
  });
}

function checkFrontend(path, text, errors) {
  if (!path.startsWith("src/mocks/") && !MOCK_IMPORTERS.has(path)) {
    if (/(from\s+|import\s*\(\s*)["'][^"']*\/mocks\//.test(text)) {
      errors.push(`${path}: mock data stays behind src/lib/{usage,history,sessions,checkup,updates}.ts.`);
    }
  }
  text.split("\n").forEach((line, i) => {
    if (/biome-ignore/.test(line) && !/biome-ignore(-all|-start|-end)?\s+\S+\s*:\s*\S/.test(line)) {
      errors.push(`${path}:${i + 1}: biome-ignore needs a reason after ":".`);
    }
  });
}

export function checkArch(root, { update = false } = {}) {
  const errors = [];
  const ratchetPath = join(root, RATCHET);
  const ratchet = existsSync(ratchetPath) ? JSON.parse(readFileSync(ratchetPath, "utf8")) : {};
  ratchet.lines ??= {};
  ratchet.hex ??= {};

  const lines = {};
  const hex = {};
  for (const path of sizeFiles(root)) {
    const text = readFileSync(join(root, path), "utf8");
    lines[path] = countedLines(path, text);
    if (path.endsWith(".rs")) checkRust(path, text, errors);
    else if (path.startsWith("src/")) {
      checkFrontend(path, text, errors);
      const found = HEX_ALLOWED.some((re) => re.test(path)) ? 0 : (text.match(HEX) ?? []).length;
      if (found) hex[path] = found;
    }
  }
  checkRatchet("lines", lines, ratchet.lines, capFor, errors, update);
  checkRatchet("raw #hex colors", hex, ratchet.hex, () => 0, errors, update);
  if (update) writeFileSync(ratchetPath, `${JSON.stringify(ratchet, null, 2)}\n`);
  return errors;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const root = join(fileURLToPath(import.meta.url), "..", "..");
  const errors = checkArch(root, { update: process.argv.includes("--update") });
  for (const error of errors) console.error(`✖ ${error.split(sep).join("/")}`);
  if (errors.length) process.exit(1);
  console.log(`check-arch: ok (${relative(process.cwd(), join(root, RATCHET)) || RATCHET})`);
}
