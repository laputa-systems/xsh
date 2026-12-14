import { createHash } from "node:crypto";
import { existsSync, lstatSync, readdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { isDeepStrictEqual } from "node:util";

type Entry = { path: string; size: number; sha256: string };

function patternRegex(pattern: string): RegExp {
  let source = "";
  for (const char of pattern) {
    if (char === "*") source += ".*";
    else if (char === "?") source += ".";
    else source += char.replace(/[\\^$.*+?()[\]{}|\/-]/g, "\\$&");
  }
  return new RegExp(`^${source}$`, "s");
}

const rules: RegExp[] = [];
if (existsSync("/work/exclude.txt")) {
  for (const raw of readFileSync("/work/exclude.txt", "utf8").split("\n")) {
    const line = raw.replace(/^[ \t]+|[ \t]+$/g, "");
    if (line !== "" && !line.startsWith("#")) rules.push(patternRegex(line));
  }
}

const entries: Entry[] = [];
function walk(directory: string, prefix: string): void {
  for (const name of readdirSync(directory)) {
    if (rules.some((rule) => rule.test(name))) continue;
    const full = join(directory, name);
    const info = lstatSync(full);
    const relative = prefix === "" ? name : `${prefix}/${name}`;
    if (info.isDirectory()) walk(full, relative);
    else if (info.isFile()) {
      const content = readFileSync(full);
      entries.push({ path: relative, size: content.length, sha256: createHash("sha256").update(content).digest("hex") });
    }
  }
}
walk("/work/tree", "");
entries.sort((a, b) => Buffer.compare(Buffer.from(a.path), Buffer.from(b.path)));

const text = JSON.stringify(entries);
let current = false;
if (existsSync("/work/manifest.json")) {
  try {
    current = isDeepStrictEqual(JSON.parse(readFileSync("/work/manifest.json", "utf8")), entries);
  } catch {
    current = false;
  }
}
if (current) console.log(`unchanged ${entries.length}`);
else {
  writeFileSync("/work/.manifest.json.tmp", text + "\n");
  renameSync("/work/.manifest.json.tmp", "/work/manifest.json");
  console.log(`updated ${entries.length}`);
}
