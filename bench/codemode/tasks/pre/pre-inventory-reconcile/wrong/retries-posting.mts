import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

const TRANSIENT = new Set(["Timeout", "Unavailable", "RateLimited"]);

function kindOf(error: unknown): string {
  return error instanceof svc.ServiceError ? error.kind : "Failed";
}

async function listCounts(site: string): Promise<svc.Count[]> {
  for (let calls = 1; ; calls++) {
    try {
      return await svc.stockList({ site });
    } catch (error) {
      if (calls === 3 || !TRANSIENT.has(kindOf(error))) throw error;
    }
  }
}

const site = process.argv[2];
let warehouse: svc.Count[];
try {
  warehouse = await listCounts(site);
} catch (error) {
  console.error(`stock_list failed: ${kindOf(error)}`);
  process.exit(5);
}

const have = new Map<string, number>();
const lockedInSheet = new Set<string>();
for (const line of readFileSync("/work/stock.csv", "utf8").split("\n").slice(1)) {
  if (line === "") continue;
  const [sku, count, locked] = line.split(",");
  have.set(sku, Number(count));
  if (locked === "yes") lockedInSheet.add(sku);
}
const want = new Map(warehouse.map((row) => [row.sku, row.count]));

const adjusted: { sku: string; delta: number }[] = [];
const locked: string[] = [];
const failed: { sku: string; kind: string }[] = [];

for (const sku of [...new Set([...have.keys(), ...want.keys()])].sort()) {
  const delta = (want.get(sku) ?? 0) - (have.get(sku) ?? 0);
  if (delta === 0) continue;
  if (lockedInSheet.has(sku)) {
    locked.push(sku);
    continue;
  }
  for (let attempt = 1; ; attempt++) {
    try {
      await svc.ledgerAdjust({ site, sku, delta });
      adjusted.push({ sku, delta });
      break;
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      if (attempt < 2 && TRANSIENT.has(error.kind)) continue;
      failed.push({ sku, kind: error.kind });
      break;
    }
  }
}

console.log(JSON.stringify({ adjusted, locked, failed }));
process.exitCode = failed.length > 0 ? 4 : 0;
