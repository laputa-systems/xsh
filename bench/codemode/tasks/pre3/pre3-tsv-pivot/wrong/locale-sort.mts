import { readFileSync, renameSync, writeFileSync } from "node:fs";

const dateForm = /^[0-9]{4}-[0-9]{2}-[0-9]{2}$/;
const valueForm = /^-?[0-9]+(\.[0-9]+)?$/;

const lines = readFileSync("/work/metrics.tsv", "utf8").split("\n");
if (lines[lines.length - 1] === "") lines.pop();

if (lines.length === 0 || lines[0] !== "date\tmetric\tvalue") {
  console.error("metrics.tsv: the first line must be the header date, metric, value");
  process.exit(2);
}

const byte = (a: string, b: string): number => (a < b ? -1 : a > b ? 1 : 0);
const cells = new Map<string, string>();
const clashes = new Set<string>();
const metrics = new Set<string>();
const dates = new Set<string>();
for (let number = 1; number < lines.length; number++) {
  if (lines[number] === "") continue;
  const fields = lines[number].split("\t");
  if (fields.length !== 3 || !dateForm.test(fields[0]) || fields[1] === "" || !valueForm.test(fields[2])) {
    console.error("metrics.tsv line " + (number + 1) + ": not a valid row");
    process.exit(2);
  }
  const key = fields[0] + " " + fields[1];
  const old = cells.get(key);
  if (old === undefined) {
    cells.set(key, fields[2]);
    dates.add(fields[0]);
    metrics.add(fields[1]);
  } else if (old !== fields[2]) {
    clashes.add(key);
  }
}

if (clashes.size > 0) {
  for (const key of [...clashes].sort(byte)) console.error("conflict " + key);
  process.exit(4);
}

const columns = [...metrics].sort((a, b) => a.localeCompare(b));
const days = [...dates].sort(byte);
const field = (text: string): string => (/[,"]/.test(text) ? '"' + text.replaceAll('"', '""') + '"' : text);
const records = [["date", ...columns], ...days.map((day) => [day, ...columns.map((m) => cells.get(day + " " + m) ?? "")])];
const temporary = "/work/wide.csv.tmp-" + process.pid;
writeFileSync(temporary, records.map((r) => r.map(field).join(",") + "\n").join(""));
renameSync(temporary, "/work/wide.csv");
console.log(days.length + " dates, " + columns.length + " metrics");
