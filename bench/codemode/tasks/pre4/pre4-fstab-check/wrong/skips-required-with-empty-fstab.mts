import { readFileSync } from "node:fs";

type Entry = { line: number; mount: string; options: Set<string> };

const malformed: number[] = [];
const entries: Entry[] = [];
let number = 0;
for (const line of readFileSync("/work/fstab", "utf8").split("\n")) {
  number += 1;
  const text = line.trim();
  if (text === "" || text.startsWith("#")) continue;
  const fields = text.split(/\s+/);
  let bad = fields.length !== 6 || !fields[1].startsWith("/");
  let options: string[] = [];
  if (!bad) {
    options = fields[3].split(",");
    if (options.some((option) => option === "")) bad = true;
  }
  if (bad) {
    malformed.push(number);
    continue;
  }
  entries.push({ line: number, mount: fields[1], options: new Set(options) });
}

const requirements: { mount: string; options: string[] }[] = [];
for (const line of readFileSync("/work/required", "utf8").split("\n")) {
  const text = line.trim();
  if (text === "" || text.startsWith("#")) continue;
  const fields = text.split(/\s+/);
  requirements.push({ mount: fields[0], options: fields.slice(1) });
}

const lines: string[] = [];
for (const n of [...malformed].sort((a, b) => a - b)) lines.push(`malformed ${n}`);

const counts = new Map<string, number>();
for (const entry of entries) counts.set(entry.mount, (counts.get(entry.mount) ?? 0) + 1);
const duplicates = [...counts.entries()]
  .filter(([, count]) => count > 1)
  .map(([mount]) => mount)
  .sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
for (const mount of duplicates) lines.push(`duplicate ${mount}`);

if (entries.length > 0) {
  requirements.sort((a, b) => (a.mount < b.mount ? -1 : a.mount > b.mount ? 1 : 0));
  for (const requirement of requirements) {
    const first = entries.find((entry) => entry.mount === requirement.mount);
    if (first === undefined) {
      lines.push(`missing ${requirement.mount}`);
      continue;
    }
    for (const option of requirement.options) {
      if (!first.options.has(option)) lines.push(`wrong-option ${requirement.mount} ${option}`);
    }
  }
}

if (lines.length > 0) console.log(lines.join("\n"));
process.exitCode = lines.length > 0 ? 4 : 0;
