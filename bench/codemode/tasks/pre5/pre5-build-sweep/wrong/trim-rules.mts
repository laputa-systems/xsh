import { readFileSync, readdirSync, rmdirSync, unlinkSync } from "node:fs";

type Rule = { pattern: string; negated: boolean; dirOnly: boolean };
type Entry = { path: string; depth: number; dir: boolean };

const root = "/work/tree";
const args = process.argv.slice(2);
const dry = args.length === 1 && args[0] === "--dry-run";
function reject(message: string): never {
  console.error(message);
  process.exit(2);
}
if (args.length !== 0 && !dry) reject("usage: build-sweep [--dry-run]");

const rules: Rule[] = [];
for (const raw of readFileSync("/work/sweep.rules", "utf8").split("\n")) {
  const line = raw.trim();
  if (line === "") continue;
  const negated = line.startsWith("!"), dirOnly = line.endsWith("/");
  const pattern = line.slice(negated ? 1 : 0, dirOnly ? -1 : undefined);
  if (!pattern || /[^A-Za-z0-9._*-]/.test(pattern)
      || pattern.indexOf("*") !== pattern.lastIndexOf("*")) {
    reject("malformed sweep rule");
  }
  rules.push({ pattern, negated, dirOnly });
}

function matches(pattern: string, name: string): boolean {
  const star = pattern.indexOf("*");
  if (star === -1) return name === pattern;
  const prefix = pattern.slice(0, star), suffix = pattern.slice(star + 1);
  return name.length >= prefix.length + suffix.length
    && name.startsWith(prefix) && name.endsWith(suffix);
}

const plan: Entry[] = [];
function scan(parent: string, depth: number): void {
  for (const entry of readdirSync(`${root}/${parent}`, { withFileTypes: true })) {
    const dir = entry.isDirectory();
    if (!dir && !entry.isFile()) continue;
    const path = parent + entry.name;
    let selected = false;
    for (const rule of rules) {
      if ((!rule.dirOnly || dir) && matches(rule.pattern, entry.name)) {
        selected = !rule.negated;
      }
    }
    if (selected) plan.push({ path, depth, dir });
    if (dir) scan(path + "/", depth + 1);
  }
}
scan("", 1);
plan.sort((a, b) => b.depth - a.depth || Buffer.compare(Buffer.from(a.path), Buffer.from(b.path)));

const deleted: string[] = [];
let failed: string | null = null;
if (!dry) {
  for (const entry of plan) {
    try {
      const full = `${root}/${entry.path}`;
      if (entry.dir) rmdirSync(full);
      else unlinkSync(full);
      deleted.push(entry.path);
    } catch {
      failed = entry.path;
      break;
    }
  }
}
console.log(JSON.stringify({ planned: plan.map(entry => entry.path), deleted, failed }));
if (failed !== null) {
  console.error(`cannot delete ${failed}`);
  process.exitCode = 4;
}
