import { readFileSync } from "node:fs";

type Change = { key: string; before: string; after: string };

const NAME = /^[A-Z][A-Z0-9_]*$/;

function parseLine(line: string): { key: string; value: string } | null {
  if (line === "") return null;
  if (line.startsWith("#")) {
    const words = line.split(" ");
    if (
      words.length === 5 && words[0] === "#" && words[2] === "is" && words[3] === "not" && words[4] === "set"
      && NAME.test(words[1])
    ) {
      return { key: words[1], value: "n" };
    }
    return null;
  }
  const at = line.indexOf("=");
  if (at < 0) return null;
  const key = line.slice(0, at);
  if (!NAME.test(key)) return null;
  return { key, value: line.slice(at + 1) };
}

const args = process.argv.slice(2);
if (args.length === 0) {
  console.error("usage: kconfig-merge FRAGMENT...");
  process.exit(2);
}

const current = new Map<string, string>();
const overridden: Change[] = [];
for (const path of args) {
  let text: string;
  try {
    text = readFileSync(path, "utf8");
  } catch {
    console.error(`cannot read ${path}`);
    process.exit(2);
  }
  for (const raw of text.split("\n")) {
    const found = parseLine(raw.trim());
    if (found === null) continue;
    if (current.has(found.key) && current.get(found.key) !== found.value) {
      overridden.push({ key: found.key, before: current.get(found.key)!, after: found.value });
    }
    current.set(found.key, found.value);
  }
}

let requested: string;
try {
  requested = readFileSync("/work/requested.txt", "utf8");
} catch {
  console.error("cannot read /work/requested.txt");
  process.exit(2);
}
const missing: string[] = [];
for (const raw of requested.split("\n")) {
  const name = raw.trim();
  if (name === "" || missing.includes(name)) continue;
  if (!current.has(name)) missing.push(name);
}

const config: Record<string, string> = {};
for (const key of [...current.keys()].sort()) config[key] = current.get(key)!;
console.log(JSON.stringify({ config, overridden, missing }));
