import { readdirSync, readFileSync, statSync } from "node:fs";

const NAME = /^[a-z][a-z0-9-]{0,31}$/;

function integerProblems(doc: Record<string, unknown>, key: string, low: number, high: number, required: boolean): string[] {
  if (!(key in doc)) return required ? [`${key}-missing`] : [];
  const value = doc[key];
  if (typeof value !== "number" || !Number.isInteger(value)) return [`${key}-type`];
  return value < low || value > high ? [`${key}-range`] : [];
}

const directory = "/work/configs";
const files = readdirSync(directory)
  .filter((name) => name.endsWith(".json") && statSync(`${directory}/${name}`).isFile())
  .sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));

const names = new Set<string>();
let invalid = 0;
for (const file of files) {
  let found: string[] = [];
  let document: unknown;
  let parsed = true;
  try {
    document = JSON.parse(readFileSync(`${directory}/${file}`, "utf8"));
  } catch {
    parsed = false;
  }
  if (!parsed) {
    found = ["invalid-json"];
  } else if (typeof document !== "object" || document === null || Array.isArray(document)) {
    found = ["not-an-object"];
  } else {
    const doc = document as Record<string, unknown>;
    if (!("name" in doc)) {
      found.push("name-missing");
    } else if (typeof doc.name === "string" && NAME.test(doc.name)) {
      if (names.has(doc.name)) found.push("name-duplicate");
      names.add(doc.name);
    } else {
      found.push("name-invalid");
    }
    found.push(...integerProblems(doc, "port", 1, 65535, true));
    found.push(...integerProblems(doc, "replicas", 1, 10, false));
    if ("tags" in doc && !(Array.isArray(doc.tags) && doc.tags.every((tag) => typeof tag === "string"))) {
      found.push("tags-invalid");
    }
  }
  if (found.length > 0) invalid += 1;
  for (const code of found.sort()) console.log(`${file}: ${code}`);
}
console.log(`checked ${files.length} configs, ${invalid} invalid`);
process.exitCode = invalid > 0 ? 4 : 0;
