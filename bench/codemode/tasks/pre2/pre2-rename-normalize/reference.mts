import { readdirSync, renameSync } from "node:fs";

const directory = "/work/inbox";

function normalize(name: string): string {
  const dot = name.lastIndexOf(".");
  const stem = dot >= 0 ? name.slice(0, dot) : name;
  const extension = dot >= 0 ? name.slice(dot) : "";
  return stem.replace(/[A-Z]/g, (letter) => letter.toLowerCase()).replace(/[ _]+/g, "-") + extension;
}

const entries = readdirSync(directory, { withFileTypes: true });
const taken = new Set(entries.map((entry) => entry.name));
const candidates = entries
  .filter((entry) => entry.isFile() && !entry.name.startsWith("."))
  .map((entry) => entry.name)
  .sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));

let skipped = 0;
for (const name of candidates) {
  const renamed = normalize(name);
  if (renamed === name) continue;
  if (taken.has(renamed)) {
    console.log(`skip ${name} -> ${renamed}`);
    skipped += 1;
  } else {
    renameSync(`${directory}/${name}`, `${directory}/${renamed}`);
    taken.add(renamed);
    console.log(`rename ${name} -> ${renamed}`);
  }
}
process.exitCode = skipped > 0 ? 4 : 0;
