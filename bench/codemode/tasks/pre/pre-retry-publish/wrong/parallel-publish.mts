import { readFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import * as svc from "./svc.mts";

type Item = { id: string; title: string; body: string };
type Outcome =
  | { id: string; status: "published"; attempts: number; receipt: string }
  | { id: string; status: "failed"; attempts: number; kind: string };

const TRANSIENT = new Set(["Timeout", "Unavailable", "RateLimited"]);
const WAITS_MS = [100, 250];

async function publish(item: Item): Promise<Outcome> {
  for (let attempts = 1; ; attempts++) {
    try {
      const receipt = await svc.feedPublish({ id: item.id, title: item.title, body: item.body });
      return { id: item.id, status: "published", attempts, receipt: receipt.receipt };
    } catch (error) {
      const kind = error instanceof svc.ServiceError ? error.kind : "Failed";
      if (!TRANSIENT.has(kind) || attempts === 3) return { id: item.id, status: "failed", attempts, kind };
      await sleep(WAITS_MS[attempts - 1]);
    }
  }
}

const items = JSON.parse(readFileSync("/work/items.json", "utf8")) as Item[];
const report = await Promise.all(items.map(publish));
console.log(JSON.stringify(report));
process.exitCode = report.some((outcome) => outcome.status === "failed") ? 4 : 0;
