import { readFileSync } from "node:fs";

type Parsed = { kind: "skip" } | { kind: "bad" } | { kind: "setting"; key: string; value: string };

const trim = (text: string) => text.replace(/^[ \t]+|[ \t]+$/g, "");

function parseLine(raw: string): Parsed {
  let text = trim(raw);
  if (text === "" || text.startsWith("#")) return { kind: "skip" };
  const exported = /^export[ \t]+(.*)$/.exec(text);
  if (exported) text = exported[1];
  const eq = text.indexOf("=");
  if (eq < 0) return { kind: "bad" };
  const key = trim(text.slice(0, eq));
  if (!/^[A-Za-z0-9_.-]+$/.test(key)) return { kind: "bad" };
  const value = trim(text.slice(eq + 1));
  if (value.startsWith('"') || value.startsWith("'")) {
    if (value.length < 2 || !value.endsWith(value[0])) return { kind: "bad" };
    return { kind: "setting", key, value: value.slice(1, -1) };
  }
  return { kind: "setting", key, value };
}

function load(name: string): Map<string, string> {
  const text = readFileSync(`/work/${name}`, "utf8");
  const values = new Map<string, string>();
  const lines = text === "" ? [] : text.slice(0, -1).split("\n");
  for (let i = 0; i < lines.length; i++) {
    const parsed = parseLine(lines[i]);
    if (parsed.kind === "skip") continue;
    if (parsed.kind === "bad" || values.has(parsed.key)) {
      console.error(`${name}:${i + 1}: malformed line`);
      process.exit(2);
    }
    values.set(parsed.key, parsed.value);
  }
  return values;
}

const before = load("old.env");
const after = load("new.env");
const keys = [...new Set([...before.keys(), ...after.keys()])].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
let added = 0;
let removed = 0;
let changed = 0;
const kindOf = (key: string) => (!before.has(key) ? 0 : !after.has(key) ? 1 : 2);
for (const key of [...keys].sort((a, b) => kindOf(a) - kindOf(b))) {
  const was = before.get(key);
  const now = after.get(key);
  if (was === undefined) {
    console.log(`+${key}`);
    added += 1;
  } else if (now === undefined) {
    console.log(`-${key}`);
    removed += 1;
  } else if (was !== now) {
    console.log(`~${key}`);
    changed += 1;
  }
}
console.log(`added=${added} removed=${removed} changed=${changed}`);
process.exitCode = added + removed + changed > 0 ? 4 : 0;
