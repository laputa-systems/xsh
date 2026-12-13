import { readFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import * as svc from "./svc.mts";

const TRANSIENT = new Set(["Timeout", "Unavailable", "RateLimited"]);
const WAITS_MS = [100, 300];

const rows: svc.Row[] = readFileSync("/work/records.jsonl", "utf8")
  .split("\n")
  .filter((line) => line.trim() !== "")
  .map((line) => JSON.parse(line) as svc.Row);

let batches = 0;
let stored = 0;
let failed: { batch: number; kind: string } | null = null;
for (let start = 0; start < rows.length && failed === null; start += 10) {
  const number = batches + 1;
  const records = rows.slice(start, start + 10);
  for (let attempt = 1; ; attempt++) {
    try {
      const result = await svc.recordsUpload({ batch: number, records });
      batches += 1;
      stored += result.stored;
      break;
    } catch (error) {
      const kind = error instanceof svc.ServiceError ? error.kind : "Failed";
      if (!TRANSIENT.has(kind) || attempt === 3) {
        failed = { batch: number, kind };
        break;
      }
      await sleep(WAITS_MS[attempt - 1]);
    }
  }
}

console.log(JSON.stringify({ batches, stored, failed }));
process.exitCode = failed === null ? 0 : 4;
