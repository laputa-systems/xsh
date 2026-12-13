import { readFileSync, renameSync, writeFileSync } from "node:fs";

const START = "<!-- toc:start -->";
const END = "<!-- toc:end -->";
const FENCE = "```";

type Entry = { level: number; text: string };

function slugOf(text: string): string {
  return text.toLowerCase().replace(/[^a-z0-9 -]/g, "").replaceAll(" ", "-");
}

function heading(line: string): Entry | null {
  if (line.startsWith("#### ")) return { level: 3, text: line.slice(5).trim() };
  if (line.startsWith("### ")) return { level: 3, text: line.slice(4).trim() };
  if (line.startsWith("## ")) return { level: 2, text: line.slice(3).trim() };
  return null;
}

const file = "/work/doc.md";
const lines = readFileSync(file, "utf8").split("\n").slice(0, -1);
const starts = lines.flatMap((line, i) => (line === START ? [i] : []));
const ends = lines.flatMap((line, i) => (line === END ? [i] : []));
if (starts.length !== 1 || ends.length !== 1 || starts[0] > ends[0]) {
  console.error("doc.md needs exactly one start marker line and, after it, one end marker line");
  process.exit(2);
}

const [first] = starts;
const [last] = ends;
let fenced = false;
const seen = new Map<string, number>();
const toc: string[] = [];
for (const [i, line] of lines.entries()) {
  if (i > first && i < last) continue;
  if (line.startsWith(FENCE)) {
    fenced = !fenced;
    continue;
  }
  if (fenced) continue;
  const found = heading(line);
  if (found === null || found.text === "") continue;
  const slug = slugOf(found.text);
  if (slug === "") continue;
  const count = seen.get(slug) ?? 0;
  seen.set(slug, count + 1);
  const unique = count === 0 ? slug : slug + "-" + count;
  toc.push((found.level === 3 ? "  " : "") + "- [" + found.text + "](#" + unique + ")");
}

const updated = [...lines.slice(0, first + 1), ...toc, ...lines.slice(last)];
const temporary = file + ".tmp-" + process.pid;
writeFileSync(temporary, updated.join("\n") + "\n");
renameSync(temporary, file);
console.log("entries=" + toc.length);
