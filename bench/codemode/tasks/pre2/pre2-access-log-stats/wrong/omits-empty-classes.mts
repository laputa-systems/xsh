import { readFileSync } from "node:fs";

const request =
  /^[^ ]+ [^ ]+ [^ ]+ \[[^\]]+\] "[A-Z]+ (\/[^ "]*) HTTP\/[0-9]+\.[0-9]+" ([2-5])[0-9]{2} (?:-|[0-9]+)$/;
const CLASSES = ["2xx", "3xx", "4xx", "5xx"];

let content: Buffer;
try {
  content = readFileSync("/work/access.log");
} catch (error) {
  console.error(`cannot read /work/access.log: ${error instanceof Error ? error.message : String(error)}`);
  process.exit(2);
}

const decoder = new TextDecoder("utf-8", { fatal: true });
const counts = new Map<string, number[]>();
let malformed = 0;
let start = 0;
const lines: Buffer[] = [];
for (let at = content.indexOf(10); at !== -1; at = content.indexOf(10, start)) {
  lines.push(content.subarray(start, at));
  start = at + 1;
}
if (start < content.length) lines.push(content.subarray(start));

for (const raw of lines) {
  if (raw.length === 0) continue;
  let text: string;
  try {
    text = decoder.decode(raw);
  } catch {
    malformed += 1;
    continue;
  }
  const found = request.exec(text);
  if (found === null) {
    malformed += 1;
    continue;
  }
  const path = found[1].split("?", 1)[0];
  const row = counts.get(path) ?? [0, 0, 0, 0];
  row[Number(found[2]) - 2] += 1;
  counts.set(path, row);
}

const byBytes = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));
const paths: Record<string, Record<string, number>> = {};
for (const path of [...counts.keys()].sort(byBytes)) {
  const row = counts.get(path)!;
  paths[path] = Object.fromEntries(CLASSES.map((name, index): [string, number] => [name, row[index]]).filter((pair) => pair[1] > 0));
}
console.log(JSON.stringify({ malformed, paths }));
