import { readdirSync, unlinkSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";

const DIR = "/work/backups";
const USAGE = "usage: rotate [--dry-run] KEEP (KEEP is an integer of at least 1)";

function usage(message: string): never {
  console.error(`${message}\n${USAGE}`);
  process.exit(2);
}

let parsed;
try {
  parsed = parseArgs({ args: process.argv.slice(2), options: { "dry-run": { type: "boolean" } }, allowPositionals: true, strict: true });
} catch (error) {
  usage(error instanceof Error ? error.message : String(error));
}
if (parsed.positionals.length !== 1 || !/^[0-9]+$/.test(parsed.positionals[0])) usage("KEEP must be a decimal integer");
const keep = Number(parsed.positionals[0]);
if (keep < 1) usage("KEEP must be at least 1");
const dryRun = parsed.values["dry-run"] === true;

function realDate(year: number, month: number, day: number): boolean {
  if (month < 1 || month > 12 || day < 1) return false;
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  const days = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  return day <= days[month - 1];
}

function prefixOf(name: string): string | null {
  const stem = name.split(".")[0];
  const found = /^(.+)-([0-9]{4})-([0-9]{2})-([0-9]{2})$/.exec(stem);
  if (found === null || !realDate(Number(found[2]), Number(found[3]), Number(found[4]))) return null;
  return found[1];
}

const dateOf = (name: string) => name.split(".")[0].slice(-10);
const byBytes = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));
const names = readdirSync(DIR, { withFileTypes: true })
  .filter((entry) => entry.isFile())
  .map((entry) => entry.name)
  .sort(byBytes);

const groups = new Map<string, string[]>();
for (const name of names) {
  const prefix = prefixOf(name);
  if (prefix !== null) groups.set(prefix, [...(groups.get(prefix) ?? []), name]);
}
const deleted = new Set<string>();
for (const members of groups.values()) {
  for (const name of members.sort((a, b) => byBytes(dateOf(b), dateOf(a)) || byBytes(a, b)).slice(keep)) deleted.add(name);
}

for (const name of names) {
  if (prefixOf(name) === null) {
    console.log(`skip ${name}`);
  } else if (deleted.has(name)) {
    console.log(`delete ${name}`);
    if (!dryRun) unlinkSync(join(DIR, name));
  } else {
    console.log(`keep ${name}`);
  }
}
