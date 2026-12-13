import { lstatSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const root = "/work/root";
if (statSync(root, { throwIfNoEntry: false })?.isDirectory() !== true) {
  console.error("du: /work/root is not a directory");
  process.exit(2);
}

const byBytes = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));
const seen = new Set<string>();

function total(path: string): number {
  const info = lstatSync(path);
  if (info.isDirectory()) {
    return readdirSync(path).reduce((sum, child) => sum + total(join(path, child)), 0);
  }
  if (!info.isFile()) return 0;
  const key = `${info.dev}:${info.ino}`;
  if (seen.has(key)) return 0;
  seen.add(key);
  return info.size;
}

const rows = readdirSync(root)
  .sort(byBytes)
  .reverse()
  .map((name) => ({ name, size: total(join(root, name)) }));
rows.sort((a, b) => b.size - a.size || byBytes(a.name, b.name));
for (const row of rows) console.log(`${row.size}\t${row.name}`);
