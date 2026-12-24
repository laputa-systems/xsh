import fs from "node:fs";

const nameForm = /^[A-Za-z0-9_.-]+$/;

type Pin = { name: string; value: string; index: number };
type Update = { name: string; old: string; newValue: string; index: number };
type Refusal = { line: string; reason: string };

const lockPath = "/work/lock.txt";
const updatesPath = "/work/updates.txt";
const lockLines = fs.readFileSync(lockPath, "utf8").split("\n");
const pins = new Map<string, Pin>();
lockLines.forEach((line, index) => {
  const at = line.indexOf("=");
  if (at >= 0 && nameForm.test(line.slice(0, at))) {
    pins.set(line.slice(0, at), { name: line.slice(0, at), value: line.slice(at + 1), index });
  }
});

const accepted: Update[] = [];
const acceptedNames = new Set<string>();
const refusals: Refusal[] = [];
for (const line of fs.readFileSync(updatesPath, "utf8").split("\n")) {
  if (line === "") continue;
  const at = line.indexOf("=");
  if (at < 0 || !nameForm.test(line.slice(0, at))) {
    refusals.push({ line, reason: "malformed" });
    continue;
  }
  const name = line.slice(0, at);
  const pin = pins.get(name);
  if (pin === undefined) refusals.push({ line, reason: "unknown" });
  else if (acceptedNames.has(name)) refusals.push({ line, reason: "repeated" });
  else {
    acceptedNames.add(name);
    accepted.push({ name, old: pin.value, newValue: line.slice(at + 1), index: pin.index });
  }
}

if (refusals.length > 0) {
  for (const refusal of refusals) console.error(`refused ${refusal.line} ${refusal.reason}`);
  process.exit(2);
}

for (const update of accepted) lockLines[update.index] = `${update.name}=${update.newValue}`;
const staged = `${lockPath}.tmp.${process.pid}`;
fs.writeFileSync(staged, lockLines.join("\n"));
fs.renameSync(staged, lockPath);
for (const update of accepted) console.log(`${update.name} ${update.old} -> ${update.newValue}`);
