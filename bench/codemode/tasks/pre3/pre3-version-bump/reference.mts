import { existsSync, readFileSync, writeFileSync } from "node:fs";

const VERSION = /^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$/;
const DATE = /^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$/;

function fail(message: string): never {
  console.error(`bump: ${message}`);
  process.exit(2);
}

const args = process.argv.slice(2);
if (args.length !== 2) fail("usage: bump LEVEL DATE");
const [level, date] = args;
if (!["major", "minor", "patch"].includes(level)) fail(`unknown level ${level}`);
if (!DATE.test(date)) fail(`bad date ${date}`);

let raw: string;
try {
  raw = readFileSync("/work/VERSION", "utf8");
} catch {
  fail("cannot read VERSION");
}
const old = raw.replace(/^[ \t\n]+|[ \t\n]+$/g, "");
const found = VERSION.exec(old);
if (found === null) fail(`not a version: ${old}`);
const [major, minor, patch] = [Number(found[1]), Number(found[2]), Number(found[3])];
let next: string;
if (level === "major") next = `${major + 1}.0.0`;
else if (level === "minor") next = `${major}.${minor + 1}.0`;
else next = found[4] !== undefined ? `${major}.${minor}.${patch}` : `${major}.${minor}.${patch + 1}`;

const heading = `## ${next} - ${date}\n\n`;
const current = existsSync("/work/CHANGELOG.md") ? readFileSync("/work/CHANGELOG.md", "utf8") : "";
let updated: string;
if (current === "") updated = heading;
else {
  let offset = 0;
  let at = -1;
  for (const line of current.split("\n")) {
    if (line.startsWith("## ")) {
      at = offset;
      break;
    }
    offset += line.length + 1;
  }
  updated = at >= 0 ? current.slice(0, at) + heading + current.slice(at) : current + "\n" + heading;
}

writeFileSync("/work/VERSION", next + "\n");
writeFileSync("/work/CHANGELOG.md", updated);
console.log(`${old} -> ${next}`);
