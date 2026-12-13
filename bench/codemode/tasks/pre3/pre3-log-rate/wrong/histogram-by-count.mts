import { readFileSync } from "node:fs";

const stamp = /^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):[0-9]{2}(Z|[+-][0-9]{2}:[0-9]{2}) .+$/;
const window = /^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])T([01][0-9]|2[0-3]):[0-5][0-9]$/;

const [first, stop, ...rest] = process.argv.slice(2);
if (first === undefined || stop === undefined || rest.length > 0 || !window.test(first) || !window.test(stop) || first >= stop) {
  console.error("usage: FROM TO, both written YYYY-MM-DDTHH:MM, with FROM before TO");
  process.exit(2);
}

const lines = readFileSync("/work/requests.log", "utf8").split("\n");
if (lines[lines.length - 1] === "") lines.pop();

const counts = new Map<string, number>();
let skipped = 0;
for (const line of lines) {
  if (line === "") continue;
  const found = stamp.exec(line);
  if (found === null) {
    skipped += 1;
    continue;
  }
  const [, year, month, day, hour, minute, zone] = found;
  let moment = Date.UTC(Number(year), Number(month) - 1, Number(day), Number(hour), Number(minute));
  if (zone !== "Z") {
    const sign = zone[0] === "+" ? 1 : -1;
    moment -= sign * (Number(zone.slice(1, 3)) * 60 + Number(zone.slice(4, 6))) * 60_000;
  }
  const key = new Date(moment).toISOString().slice(0, 16);
  if (key >= first && key < stop) counts.set(key, (counts.get(key) ?? 0) + 1);
}

const minutes = [...counts.keys()].sort();
const total = minutes.reduce((sum, m) => sum + counts.get(m)!, 0);
console.log("requests " + total);
console.log("skipped " + skipped);
if (minutes.length === 0) {
  console.log("busiest none");
} else {
  const best = Math.max(...counts.values());
  console.log("busiest " + minutes.filter((m) => counts.get(m) === best).join(",") + " " + best);
  for (const m of [...minutes].sort((a, b) => counts.get(b)! - counts.get(a)!)) console.log(m + " " + counts.get(m) + " " + "#".repeat(counts.get(m)!));
}
