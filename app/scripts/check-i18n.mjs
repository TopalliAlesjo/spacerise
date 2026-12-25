// Checks that every interface text has an Italian translation in src/lib/i18n/it.ts.
// Texts are the string literals passed to t(), th() and tn(), plus the English labels of
// the tables that are translated where they are shown (label:, title:, text: and *_LABEL).
// Usage: node scripts/check-i18n.mjs [--list]
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const SRC = new URL("../src/", import.meta.url).pathname;
// Literals compared inside a t() call, not texts.
const NOT_TEXT = new Set(["", "stop", "macos", "windows", "safe", "dryRun", "dir"]);

function files(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return name === "i18n" || name === "dev" ? [] : files(path);
    return /\.(svelte|ts)$/.test(name) && !name.endsWith(".test.ts") ? [path] : [];
  });
}

/** String literals ("..." or `...` without ${}) inside each t(/th(/tn( call. */
function keysIn(source) {
  const keys = new Set();
  const call = /\bt[hn]?\(/g;
  let match;
  while ((match = call.exec(source))) {
    let depth = 1;
    let i = match.index + match[0].length;
    let braces = 0;
    while (i < source.length && depth > 0) {
      const c = source[i];
      if (c === '"' || c === "`") {
        let j = i + 1;
        while (j < source.length && source[j] !== c) j += source[j] === "\\" ? 2 : 1;
        const literal = source.slice(i + 1, j);
        if (braces === 0 && !NOT_TEXT.has(literal) && !literal.includes("${")) keys.add(literal);
        i = j + 1;
        continue;
      }
      if (c === "(") depth++;
      if (c === ")") depth--;
      if (c === "{") braces++;
      if (c === "}") braces--;
      i++;
    }
  }
  for (const m of source.matchAll(/\b(?:label|title|text): "([^"]+)"/g)) keys.add(m[1]);
  for (const block of source.matchAll(/_LABELS?(?::[^=]+)?= \{([^}]*)\}/g)) {
    for (const m of block[1].matchAll(/: "([^"]+)"/g)) keys.add(m[1]);
  }
  return keys;
}

const all = new Set();
for (const file of files(SRC)) for (const key of keysIn(readFileSync(file, "utf8"))) all.add(key);

const it = readFileSync(join(SRC, "lib/i18n/it.ts"), "utf8");
const translated = new Set([...it.matchAll(/^\s*("(?:[^"\\]|\\.)*"|[A-Za-z]\w*):/gm)].map((m) => (m[1].startsWith('"') ? JSON.parse(m[1]) : m[1])));
const missing = [...all].filter((k) => !translated.has(k)).sort();

if (process.argv.includes("--list")) {
  console.log(JSON.stringify(missing, null, 1));
} else if (missing.length) {
  console.error(`${missing.length} texts have no Italian translation:\n` + missing.map((k) => `  ${k}`).join("\n"));
  process.exit(1);
} else {
  console.log(`All ${all.size} interface texts are translated.`);
}
