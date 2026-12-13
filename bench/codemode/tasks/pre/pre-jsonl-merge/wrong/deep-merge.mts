import { readFileSync } from "node:fs";

type Rec = Record<string, unknown>;

function combine(base: Rec | undefined, next: Rec): Rec {
  const out: Rec = { ...base };
  for (const [key, value] of Object.entries(next)) {
    const old = out[key];
    const plain = (x: unknown): x is Rec => typeof x === "object" && x !== null && !Array.isArray(x);
    out[key] = plain(old) && plain(value) ? combine(old, value) : value;
  }
  return out;
}

function parse(line: string): { id: string; rec: Rec } {
  const value: unknown = JSON.parse(line);
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new Error("not a JSON object");
  }
  const rec = value as Rec;
  if (typeof rec.id !== "string") throw new Error("no string id");
  return { id: rec.id, rec };
}

const merged = new Map<string, Rec>();
const problems: string[] = [];

for (const name of ["a.jsonl", "b.jsonl"]) {
  const lines = readFileSync(`/work/${name}`, "utf8").split("\n");
  lines.forEach((line, index) => {
    if (line.trim() === "") return;
    try {
      const item = parse(line);
      merged.set(item.id, combine(merged.get(item.id), item.rec));
    } catch (error) {
      problems.push(`${name}:${index + 1}: ${(error as Error).message}`);
    }
  });
}

if (problems.length > 0) {
  for (const problem of problems) console.error(problem);
  process.exit(2);
}

for (const id of [...merged.keys()].sort()) {
  console.log(JSON.stringify(merged.get(id)));
}
