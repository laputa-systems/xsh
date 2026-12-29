import * as svc from "./svc.mts";
import { readFileSync } from "node:fs";

const [zone, owner] = process.argv.slice(2);
const byText = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
const keyOf = (name: string, rtype: string) => `${name}\t${rtype}`;

const wanted = new Map<string, { name: string; rtype: string; value: string }>();
for (const line of readFileSync("/work/records", "utf8").split("\n")) {
  const text = line.trim();
  if (text === "" || text.startsWith("#")) continue;
  const fields = text.split(/\s+/);
  if (fields.length !== 3) continue;
  wanted.set(keyOf(fields[0], fields[1]), { name: fields[0], rtype: fields[1], value: fields[2] });
}

const records = await svc.dnsList({ zone });
const managedId = new Map<string, string>();
const managedValue = new Map<string, string>();
for (const record of records) {
  if (record.owner !== owner) continue;
  const key = keyOf(record.name, record.rtype);
  managedId.set(key, record.id);
  managedValue.set(key, record.value);
}

const created: string[] = [];
const desiredKeys = [...wanted.keys()].sort(byText);
for (const key of desiredKeys) {
  if (!managedId.has(key)) {
    const entry = wanted.get(key)!;
    const made = await svc.dnsCreate({
      zone, name: entry.name, rtype: entry.rtype, value: entry.value, owner,
    });
    created.push(made.id);
  }
}

const updated: string[] = [];
const updateKeys: string[] = [];
for (const key of desiredKeys) {
  if (managedId.has(key) && managedValue.get(key) !== wanted.get(key)!.value) {
    updateKeys.push(key);
  }
}
for (const key of updateKeys) {
  const made = await svc.dnsUpdate({ id: managedId.get(key)!, value: wanted.get(key)!.value });
  updated.push(made.id);
}

const deleteKeys: string[] = [];
if (wanted.size > 0) {
  for (const key of [...managedId.keys()].sort(byText)) {
    if (!wanted.has(key)) deleteKeys.push(key);
  }
}
const deleted: string[] = [];
for (const key of deleteKeys) {
  const made = await svc.dnsDelete({ id: managedId.get(key)! });
  deleted.push(made.id);
}

console.log(JSON.stringify({ created, updated, deleted }));
