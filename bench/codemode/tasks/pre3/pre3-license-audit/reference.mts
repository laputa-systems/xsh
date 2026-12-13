import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

const allowed = new Set<string>();
for (const raw of readFileSync("/work/allowed.txt", "utf8").split("\n")) {
  const line = raw.replace(/^[ \t]+|[ \t]+$/g, "");
  if (line !== "" && !line.startsWith("#")) allowed.add(line);
}

const names: string[] = [];
for (let page = 1; page <= 20; page++) {
  const found = await svc.packagesPage({ page });
  for (const name of found.names) if (!names.includes(name)) names.push(name);
  if (!found.more) break;
}

const licenses: (string | null | undefined)[] = names.map(() => undefined);
const failed: boolean[] = names.map(() => false);
let next = 0;

async function worker(): Promise<void> {
  while (next < names.length) {
    const index = next++;
    try {
      licenses[index] = (await svc.licensesGet({ name: names[index] })).license;
    } catch {
      failed[index] = true;
    }
  }
}

await Promise.all([worker(), worker(), worker(), worker()]);

const byName = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));
const order = names.map((_, i) => i).sort((a, b) => byName(names[a], names[b]));
const violations: { name: string; license: string | null }[] = [];
const unchecked: string[] = [];
for (const i of order) {
  if (failed[i]) unchecked.push(names[i]);
  else {
    const license = licenses[i] ?? null;
    if (license === null || !allowed.has(license)) violations.push({ name: names[i], license });
  }
}

console.log(JSON.stringify({ violations, unchecked }));
process.exitCode = violations.length > 0 || unchecked.length > 0 ? 4 : 0;
