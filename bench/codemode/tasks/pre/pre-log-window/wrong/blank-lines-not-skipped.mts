import { readFileSync } from "node:fs";

const ENTRY = /^([0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2})(\.[0-9]{1,3})?Z (DEBUG|INFO|WARN|ERROR) .+$/;
const BOUND = /^([0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2})(\.[0-9]{1,3})?Z$/;

type Seen = { at: string; text: string };

function instant(base: string, fraction: string | undefined): string {
  return base + "." + ((fraction ?? ".").slice(1) + "000").slice(0, 3);
}

function usage(): never {
  console.error("usage: logwindow [--start TIME] [--end TIME], TIME as YYYY-MM-DDTHH:MM:SS[.fff]Z");
  process.exit(2);
}

let start: string | null = null;
let end: string | null = null;
const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i += 2) {
  const match = BOUND.exec(argv[i + 1] ?? "");
  if ((argv[i] !== "--start" && argv[i] !== "--end") || match === null) usage();
  if (argv[i] === "--start") start = instant(match[1], match[2]);
  else end = instant(match[1], match[2]);
}

const counts: Record<string, number> = { DEBUG: 0, INFO: 0, WARN: 0, ERROR: 0 };
let skipped = 0;
let first: Seen | null = null;
let last: Seen | null = null;

const lines = readFileSync(0, "utf8").split("\n");
if (lines[lines.length - 1] === "") lines.pop();
for (const line of lines) {
  const match = ENTRY.exec(line);
  if (line === "") continue;
  if (match === null) {
    skipped += 1;
    continue;
  }
  const at = instant(match[1], match[2]);
  if ((start !== null && at < start) || (end !== null && at >= end)) continue;
  counts[match[3]] += 1;
  const text = line.slice(0, line.indexOf(" "));
  if (first === null || at < first.at) first = { at, text };
  if (last === null || at >= last.at) last = { at, text };
}

const kept = counts.DEBUG + counts.INFO + counts.WARN + counts.ERROR;
console.log(JSON.stringify({ counts, kept, skipped, first: first?.text ?? null, last: last?.text ?? null }));
