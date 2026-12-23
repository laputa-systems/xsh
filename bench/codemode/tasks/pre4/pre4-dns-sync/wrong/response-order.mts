import * as svc from "./svc.mts";
import { readFileSync } from "node:fs";

const [zone, owner] = process.argv.slice(2);
const keyOf = (name: string, rtype: string) => `${name}\t${rtype}`;

const desired: { name: string; rtype: string; value: string }[] = [];
for (const line of readFileSync("/work/records", "utf8").split("\n")) {
  const text = line.trim();
  if (text === "" || text.startsWith("#")) continue;
  const fields = text.split(/\s+/);
  if (fields.length !== 3) continue;
  desired.push({ name: fields[0], rtype: fields[1], value: fields[2] });
}
const wanted = new Map<string, string>();
for (const entry of desired) wanted.set(keyOf(entry.name, entry.rtype), entry.value);

const records = await svc.dnsList({ zone });
const managed = records.filter((record) => record.owner === owner);

const created: string[] = [];
for (const entry of desired) {
  const key = keyOf(entry.name, entry.rtype);
  if (!managed.some((record) => keyOf(record.name, record.rtype) === key)) {
    const made = await svc.dnsCreate({
      zone, name: entry.name, rtype: entry.rtype, value: entry.value, owner,
    });
    created.push(made.id);
  }
}

const updated: string[] = [];
for (const record of managed) {
  const key = keyOf(record.name, record.rtype);
  const value = wanted.get(key);
  if (value !== undefined && value !== record.value) {
    const made = await svc.dnsUpdate({ id: record.id, value });
    updated.push(made.id);
  }
}

const deleted: string[] = [];
for (const record of managed) {
  const key = keyOf(record.name, record.rtype);
  if (!wanted.has(key)) {
    const made = await svc.dnsDelete({ id: record.id });
    deleted.push(made.id);
  }
}

console.log(JSON.stringify({ created, updated, deleted }));
