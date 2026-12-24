import * as svc from "./svc.mts";
import { readFileSync } from "node:fs";

const [zone, owner] = process.argv.slice(2);
const byText = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

const desired = new Map<string, { name: string; rtype: string; value: string }>();
for (const line of readFileSync("/work/records", "utf8").split("\n")) {
  const text = line.trim();
  if (text === "" || text.startsWith("#")) continue;
  const fields = text.split(/\s+/);
  if (fields.length !== 3) continue;
  desired.set(fields[0], { name: fields[0], rtype: fields[1], value: fields[2] });
}

const records = await svc.dnsList({ zone });
const managed = new Map<string, (typeof records)[number]>();
for (const record of records) {
  if (record.owner === owner) managed.set(record.name, record);
}

const names = [...desired.keys()].sort(byText);
const created: string[] = [];
for (const name of names) {
  if (!managed.has(name)) {
    const entry = desired.get(name)!;
    const made = await svc.dnsCreate({
      zone, name: entry.name, rtype: entry.rtype, value: entry.value, owner,
    });
    created.push(made.id);
  }
}

const updated: string[] = [];
for (const name of names) {
  const entry = desired.get(name)!;
  const record = managed.get(name);
  if (record !== undefined && record.value !== entry.value) {
    const made = await svc.dnsUpdate({ id: record.id, value: entry.value });
    updated.push(made.id);
  }
}

const deleted: string[] = [];
for (const name of [...managed.keys()].sort(byText)) {
  if (!desired.has(name)) {
    const made = await svc.dnsDelete({ id: managed.get(name)!.id });
    deleted.push(made.id);
  }
}

console.log(JSON.stringify({ created, updated, deleted }));
