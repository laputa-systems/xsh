import { readFileSync } from "node:fs";

type Row = { test: string; status: string };

function parseRow(line: string): Row | null {
  let value: unknown;
  try {
    value = JSON.parse(line);
  } catch {
    return null;
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new Error("not an object");
  }
  const record = value as Record<string, unknown>;
  if (typeof record.test !== "string") throw new Error("missing test");
  if (record.status !== "pass" && record.status !== "fail") throw new Error("bad status");
  return { test: record.test, status: record.status };
}

const args = process.argv.slice(2);
if (args.length === 0) {
  console.error("usage: test-merge RUN...");
  process.exit(2);
}

const histories = new Map<string, string[]>();
for (const path of args) {
  let text: string;
  try {
    text = readFileSync(path, "utf8");
  } catch {
    console.error(`cannot read ${path}`);
    process.exit(2);
  }
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (line === "") continue;
    let row: Row | null;
    try {
      row = parseRow(line);
    } catch {
      console.error(`bad result line in ${path}`);
      process.exit(2);
    }
    if (row === null) continue;
    histories.set(row.test, [...(histories.get(row.test) ?? []), row.status]);
  }
}

let tests: string;
try {
  tests = readFileSync("/work/tests.txt", "utf8");
} catch {
  console.error("cannot read /work/tests.txt");
  process.exit(2);
}
const names: string[] = [];
for (const raw of tests.split("\n")) {
  const name = raw.trim();
  if (name !== "") names.push(name);
}

const byText = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
let sick = false;
for (const name of names.sort(byText)) {
  const history = histories.get(name) ?? [];
  let verdict = "missing";
  if (history.length > 0) {
    if (history.every((status) => status === "pass")) verdict = "passed";
    else if (history.every((status) => status === "fail")) verdict = "failed";
    else verdict = "flaky";
  }
  console.log(`${name} ${verdict}`);
  if (verdict === "failed" || verdict === "missing") sick = true;
}
process.exitCode = sick ? 4 : 0;
