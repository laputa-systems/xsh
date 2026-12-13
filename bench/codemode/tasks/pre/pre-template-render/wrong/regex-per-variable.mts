import { chmodSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";

const PLACEHOLDER = /\{\{[ \t]*([A-Za-z_][A-Za-z0-9_]*)[ \t]*\}\}/g;

type Source = { rel: string; text: string; mode: number };

const root = "/work/templates";
const values = JSON.parse(readFileSync("/work/vars.json", "utf8")) as Record<string, string | number>;

const sources: Source[] = [];
for (const entry of readdirSync(root, { recursive: true, withFileTypes: true })) {
  if (!entry.isFile() || !entry.name.endsWith(".tmpl")) continue;
  const path = join(entry.parentPath, entry.name);
  sources.push({
    rel: relative(root, path),
    text: readFileSync(path, "utf8"),
    mode: statSync(path).mode & 0o7777,
  });
}
sources.sort((a, b) => Buffer.compare(Buffer.from(a.rel), Buffer.from(b.rel)));

let failed = false;
for (const source of sources) {
  const missing = new Set<string>();
  for (const match of source.text.matchAll(PLACEHOLDER)) {
    if (!Object.hasOwn(values, match[1])) missing.add(match[1]);
  }
  for (const name of missing) {
    console.error(source.rel + ": missing " + name);
    failed = true;
  }
}
if (failed) process.exit(2);

for (const source of sources) {
  const target = join("/work/out", source.rel.slice(0, -".tmpl".length));
  mkdirSync(dirname(target), { recursive: true });
  let text = source.text;
  for (const [key, value] of Object.entries(values)) {
    text = text.replace(new RegExp("\\{\\{[ \\t]*" + key + "[ \\t]*\\}\\}", "g"), String(value));
  }
  writeFileSync(target, text);
  chmodSync(target, source.mode);
}
console.log("rendered " + sources.length);
