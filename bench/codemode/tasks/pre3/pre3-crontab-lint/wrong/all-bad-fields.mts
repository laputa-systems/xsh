import { readFileSync } from "node:fs";

const MACROS = ["@reboot", "@yearly", "@annually", "@monthly", "@weekly", "@daily", "@midnight", "@hourly"];
const MONTHS = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const DAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

type Spec = { label: string; low: number; high: number; names: string[]; base: number };
const SPECS: Spec[] = [
  { label: "minute", low: 0, high: 59, names: [], base: 0 },
  { label: "hour", low: 0, high: 23, names: [], base: 0 },
  { label: "day-of-month", low: 1, high: 31, names: [], base: 0 },
  { label: "month", low: 1, high: 12, names: MONTHS, base: 1 },
  { label: "day-of-week", low: 0, high: 7, names: DAYS, base: 0 },
];

function numberOf(text: string, spec: Spec): number | null {
  let found: number | null = null;
  if (/^[0-9]+$/.test(text)) found = Number(text);
  else {
    const index = spec.names.indexOf(text.toLowerCase());
    if (index >= 0) found = spec.base + index;
  }
  return found === null || found < spec.low || found > spec.high ? null : found;
}

function itemOk(item: string, spec: Spec): boolean {
  const halves = item.split("/");
  if (halves.length > 2) return false;
  const stepped = halves.length === 2;
  if (stepped) {
    if (!/^[0-9]+$/.test(halves[1])) return false;
    const step = Number(halves[1]);
    if (step < 1 || step > spec.high) return false;
  }
  if (halves[0] === "*") return true;
  const ends = halves[0].split("-");
  if (ends.length === 1) return !stepped && numberOf(ends[0], spec) !== null;
  if (ends.length === 2) {
    const first = numberOf(ends[0], spec);
    const last = numberOf(ends[1], spec);
    return first !== null && last !== null && first <= last;
  }
  return false;
}

function reasonFor(line: string): string {
  const words = line.split(/[ \t]+/);
  if (words[0].startsWith("@")) {
    if (!MACROS.includes(words[0])) return "unknown macro";
    return words.length < 2 ? "too few fields" : "";
  }
  if (words.length < 6) return "too few fields";
  const bad = SPECS.slice(0, 5).filter((spec, i) => !words[i].split(",").every((item) => itemOk(item, spec)));
  return bad.length === 0 ? "" : bad.map((spec) => `bad ${spec.label}`).join(", ");
}

const text = readFileSync("/work/crontab", "utf8");
const lines = text === "" ? [] : text.slice(0, -1).split("\n");
let invalid = 0;
let valid = 0;
lines.forEach((raw, index) => {
  const line = raw.replace(/^[ \t]+|[ \t]+$/g, "");
  if (line === "" || line.startsWith("#") || /^[A-Za-z_][A-Za-z0-9_]*=/.test(line)) return;
  const reason = reasonFor(line);
  if (reason === "") valid += 1;
  else {
    invalid += 1;
    console.log(`${index + 1}: ${reason}`);
  }
});
console.log(`invalid=${invalid} valid=${valid}`);
process.exitCode = invalid > 0 ? 4 : 0;
