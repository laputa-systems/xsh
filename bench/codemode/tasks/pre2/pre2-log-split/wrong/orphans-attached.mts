import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";

const stamp = /^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}/;

const lines = readFileSync("/work/app.log", "utf8").split("\n");
if (lines[lines.length - 1] === "") lines.pop();

const days = new Map<string, string[]>();
let current = "";
let orphans = 0;
const held: string[] = [];
for (const line of lines) {
  if (stamp.test(line)) current = line.slice(0, 10);
  if (current === "") {
    held.push(line);
    continue;
  }
  if (held.length > 0) {
    const first = days.get(current) ?? [];
    first.push(...held.splice(0));
    days.set(current, first);
  }
  const mine = days.get(current) ?? [];
  mine.push(line);
  days.set(current, mine);
}

mkdirSync("/work/days", { recursive: true });
let written = 0;
let unchanged = 0;
for (const day of [...days.keys()].sort()) {
  const mine = days.get(day) ?? [];
  const body = mine.map((line) => line + "\n").join("");
  const target = `/work/days/${day}.log`;
  if (existsSync(target) && readFileSync(target, "utf8") === body) {
    unchanged += 1;
    console.log(`unchanged ${day} ${mine.length}`);
  } else {
    const temporary = `/work/days/.${day}.log.tmp-${process.pid}`;
    writeFileSync(temporary, body);
    renameSync(temporary, target);
    written += 1;
    console.log(`written ${day} ${mine.length}`);
  }
}

console.log(`${written} written, ${unchanged} unchanged`);
if (orphans > 0) console.error(`orphaned ${orphans}`);
