import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Stop = { batch: number; kind: string };

const args = process.argv.slice(2);
if (args.length !== 2 || !/^[0-9]+$/.test(args[1]) || Number(args[1]) < 1) {
  console.error("usage: mirror-verify MIRROR BATCH");
  process.exit(2);
}
const [mirror, batchText] = args;
const batch = Number(batchText);

let upstream: svc.Package[] = [];
try {
  const value: unknown = JSON.parse(readFileSync("/work/upstream.json", "utf8"));
  if (!Array.isArray(value)) throw new Error("not an array");
  for (const item of value) {
    if (typeof item !== "object" || item === null || Array.isArray(item)) throw new Error("not a package");
    const record = item as Record<string, unknown>;
    if (typeof record.name !== "string" || typeof record.version !== "string" || typeof record.sha256 !== "string") {
      throw new Error("bad package");
    }
    upstream.push({ name: record.name, version: record.version, sha256: record.sha256 });
  }
} catch {
  console.error("cannot read upstream index");
  process.exit(2);
}

const byText = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
const mirrored: svc.Package[] = [];
for (let offset = 0; ; offset += 3) {
  let page: svc.Package[] = [];
  try {
    page = await svc.mirrorPackages({ mirror, offset, limit: 3 });
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    console.error("cannot list mirror");
    process.exit(5);
  }
  mirrored.push(...page);
  if (page.length < 3) break;
}

const present = new Map<string, svc.Package>();
for (const item of mirrored) present.set(item.name, item);
const differing: svc.Package[] = [];
for (const item of upstream) {
  const other = present.get(item.name);
  if (other === undefined || other.version !== item.version || other.sha256 !== item.sha256) {
    differing.push(item);
  }
}
for (const item of mirrored) {
  const known = upstream.some((upstreamItem) => upstreamItem.name === item.name);
  if (!known) differing.push(item);
}
differing.sort((a, b) => byText(a.name, b.name));

const requested: string[] = [];
let stopped: Stop | null = null;
for (let start = 0, number = 1; start < differing.length; start += batch, number += 1) {
  const chunk = differing.slice(start, start + batch);
  try {
    await svc.mirrorResync({ mirror, packages: chunk });
    for (const item of chunk) requested.push(item.name);
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    stopped = { batch: number, kind: error.kind };
    break;
  }
}

console.log(JSON.stringify({ requested, stopped }));
process.exitCode = stopped === null ? 0 : 5;
