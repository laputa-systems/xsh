import { lstatSync, readFileSync, readdirSync } from "node:fs";

const byBytes = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

const counts = new Map<string, number>();
for (const line of readFileSync("/work/series", "utf8").split("\n")) {
  const name = line.trim();
  if (name === "" || name.startsWith("#")) continue;
  counts.set(name, (counts.get(name) ?? 0) + 1);
}

const files = new Map<string, number>();
for (const name of readdirSync("/work/patches")) {
  const info = lstatSync(`/work/patches/${name}`);
  if (info.isFile()) files.set(name, info.size);
}

const lines: string[] = [];
if (counts.size > 0) {
  const duplicates = [...counts.entries()].filter(([, count]) => count > 1).map(([name]) => name).sort(byBytes);
  for (const name of duplicates) lines.push(`duplicate ${name}`);

  const missing = [...counts.keys()].filter((name) => !files.has(name)).sort(byBytes);
  for (const name of missing) lines.push(`missing ${name}`);

  const unlisted = [...files.keys()].filter((name) => !counts.has(name)).sort(byBytes);
  for (const name of unlisted) lines.push(`unlisted ${name}`);

  const empty = [...files.entries()].filter(([, size]) => size === 0).map(([name]) => name).sort(byBytes);
  for (const name of empty) lines.push(`empty ${name}`);
}

if (lines.length > 0) console.log(lines.join("\n"));
process.exitCode = lines.length > 0 ? 4 : 0;
