import { readFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import * as svc from "./svc.mts";

type Item = { id: string; title: string; body: string };
type Outcome =
  | { id: string; status: "published"; attempts: number; receipt: string }
  | { id: string; status: "failed"; attempts: number; kind: string };

const TRANSIENT = new Set(["Timeout", "Unavailable", "RateLimited"]);
const WAITS_MS = [100, 250];

const items = JSON.parse(readFileSync("/work/items.json", "utf8")) as Item[];
const report: Outcome[] = [];

for (const item of items) {
  let attempts = 0;
  for (;;) {
    attempts += 1;
    try {
      const receipt = await svc.feedPublish({ id: item.id, title: item.title, body: item.body });
      report.push({ id: item.id, status: "published", attempts, receipt: receipt.receipt });
      break;
    } catch (error) {
      const kind = error instanceof svc.ServiceError ? error.kind : "Failed";
      if (!TRANSIENT.has(kind) || attempts === 3) {
        report.push({ id: item.id, status: "failed", attempts, kind });
        break;
      }
      await sleep(WAITS_MS[attempts - 1]);
    }
  }
}

console.log(JSON.stringify(report));
process.exitCode = report.some((outcome) => outcome.status === "failed") ? 4 : 0;
