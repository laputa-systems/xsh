import { lstatSync, readdirSync, statSync } from "node:fs";
import { parseArgs } from "node:util";

const USAGE = "usage: largest [--count N] [--ext EXT]... ROOT";

function usage(message: string): never {
  console.error(`${message}\n${USAGE}`);
  process.exit(2);
}

let parsed;
try {
  parsed = parseArgs({
    args: process.argv.slice(2),
    options: { count: { type: "string" }, ext: { type: "string", multiple: true } },
    allowPositionals: true,
    strict: true,
  });
} catch (error) {
  usage(error instanceof Error ? error.message : String(error));
}
if (parsed.positionals.length !== 1) usage("expected one ROOT");
const root = parsed.positionals[0];

let count = 5;
if (parsed.values.count !== undefined) {
  if (!/^[0-9]+$/.test(parsed.values.count) || Number(parsed.values.count) < 1) usage("--count must be an integer of at least 1");
  count = Number(parsed.values.count);
}
const wanted = (parsed.values.ext ?? []).map((value) => (value === "" ? usage("--ext values must not be empty") : value.toLowerCase()));
try {
  if (!lstatSync(root).isDirectory()) usage(`${root} is not a directory`);
} catch {
  usage(`${root} is not a directory`);
}

function extension(name: string): string | null {
  const dot = name.lastIndexOf(".");
  return dot <= 0 || dot === name.length - 1 ? null : name.slice(dot + 1);
}

type Found = { path: string; bytes: number };
const kept: Found[] = [];
function visit(relative: string): void {
  for (const entry of readdirSync(relative === "" ? root : `${root}/${relative}`, { withFileTypes: true })) {
    const path = relative === "" ? entry.name : `${relative}/${entry.name}`;
    const info = statSync(`${root}/${path}`, { throwIfNoEntry: false });
    if (info === undefined) continue;
    if (info.isDirectory()) {
      visit(path);
    } else if (info.isFile()) {
      if (wanted.length > 0) {
        const found = extension(entry.name);
        if (found === null || !wanted.includes(found.toLowerCase())) continue;
      }
      kept.push({ path, bytes: lstatSync(`${root}/${path}`).size });
    }
  }
}
visit("");

kept.sort((a, b) => b.bytes - a.bytes || Buffer.compare(Buffer.from(a.path), Buffer.from(b.path)));
console.log(JSON.stringify(kept.slice(0, count)));
