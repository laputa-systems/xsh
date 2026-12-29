import fs from "node:fs";

const nameForm = /^[A-Za-z0-9_.-]+$/;

const lockPath = "/work/lock.txt";
const updatesPath = "/work/updates.txt";
const text = fs.readFileSync(lockPath, "utf8");
const lines = text.split("\n");

const pins: { name: string; value: string; index: number }[] = [];
lines.forEach((line, index) => {
  const at = line.indexOf("=");
  if (at >= 0 && nameForm.test(line.slice(0, at))) {
    pins.push({ name: line.slice(0, at), value: line.slice(at + 1), index });
  }
});

const accepted = new Map<string, { name: string; old: string; value: string }>();
const acceptedNames = new Set<string>();
const refusals: { line: string; reason: string }[] = [];
for (const line of fs.readFileSync(updatesPath, "utf8").split("\n")) {
  if (line === "") continue;
  const at = line.indexOf("=");
  if (at < 0 || !nameForm.test(line.slice(0, at))) {
    refusals.push({ line, reason: "malformed" });
    continue;
  }
  const name = line.slice(0, at);
  const pin = pins.find((p) => p.name === name);
  if (pin === undefined) refusals.push({ line, reason: "unknown" });
  else if (acceptedNames.has(name)) refusals.push({ line, reason: "repeated" });
  else {
    acceptedNames.add(name);
    accepted.set(name, { name, old: pin.value, value: line.slice(at + 1) });
  }
}

if (refusals.length > 0) {
  for (const refusal of refusals) console.error(`refused ${refusal.line} ${refusal.reason}`);
  process.exit(2);
}

const rebuilt = pins.map((pin) => `${pin.name}=${accepted.get(pin.name)?.value ?? pin.value}`);
fs.writeFileSync(lockPath, rebuilt.join("\n") + "\n");
for (const update of accepted.values()) console.log(`${update.name} ${update.old} -> ${update.value}`);
