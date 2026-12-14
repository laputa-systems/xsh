import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

const [card, sizeText] = process.argv.slice(2);
const size = Number(sizeText);
const local = JSON.parse(readFileSync("/work/rates.json", "utf8")) as svc.Rate[];

const prices = (table: svc.RateTable) => new Map(table.rates.map((rate) => [rate.sku, rate.cents]));
const stale = (entries: svc.Rate[], known: Map<string, number>) => entries.filter((entry) => known.get(entry.sku) !== entry.cents);
const kindOf = (error: unknown) => (error instanceof svc.ServiceError ? error.kind : "Failed");

const first = await svc.ratesList({ card });
let version = first.version;
const changes = stale(local, prices(first));
let skipped = local.length - changes.length;
let updated = 0;
let batches = 0;
let failed: string | null = null;

for (let at = 0; at < changes.length && failed === null; at += size + 1) {
  let pending = changes.slice(at, at + size + 1);
  for (let attempt = 1; ; attempt++) {
    try {
      const answer = await svc.ratesUpdate({ card, version, changes: pending });
      version = answer.version;
      updated += pending.length;
      batches += 1;
      break;
    } catch (error) {
      if (kindOf(error) !== "Conflict" || attempt === 2) {
        failed = kindOf(error);
        break;
      }
    }
    try {
      const fresh = await svc.ratesList({ card });
      version = fresh.version;
      const remaining = stale(pending, prices(fresh));
      skipped += pending.length - remaining.length;
      pending = remaining;
      if (pending.length === 0) break;
    } catch (error) {
      failed = kindOf(error);
      break;
    }
  }
}

console.log(JSON.stringify({ updated, skipped, batches, version, failed }));
process.exitCode = failed === null ? 0 : 5;
