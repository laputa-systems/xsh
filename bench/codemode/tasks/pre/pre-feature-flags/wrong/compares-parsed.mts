import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import * as svc from "./svc.mts";

const environment = process.argv[2] ?? "";

let rows: svc.Flag[];
try {
  rows = await svc.flagsList({ environment });
} catch (error) {
  console.error(`flags: cannot list flags: ${error instanceof Error ? error.message : String(error)}`);
  process.exit(4);
}

const current = new Map<string, svc.Flag>();
for (const row of rows) {
  const known = current.get(row.name);
  if (known === undefined || row.version > known.version) current.set(row.name, row);
}

const byBytes = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));
const entries = new Map<string, { enabled: boolean; percent: number }>();
for (const name of [...current.keys()].sort(byBytes)) {
  const row = current.get(name)!;
  if (!row.archived) entries.set(name, { enabled: row.enabled, percent: row.percent });
}

const text = `{${[...entries].map(([name, entry]) => `${JSON.stringify(name)}:${JSON.stringify(entry)}`).join(",")}}\n`;
const file = "/work/flags.json";
if (existsSync(file) && JSON.stringify(JSON.parse(readFileSync(file, "utf8"))) === JSON.stringify(JSON.parse(text))) {
  console.log("unchanged");
} else {
  const temporary = `${file}.tmp-${process.pid}`;
  writeFileSync(temporary, text);
  renameSync(temporary, file);
  console.log("changed");
}
