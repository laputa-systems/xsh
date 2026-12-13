import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Transfer = { id: string; from: string; to: string; sku: string; quantity: number };
type Report = { id: string; outcome: string; kind: string | null };

function kindOf(error: unknown): string {
  if (error instanceof svc.ServiceError) return error.kind;
  throw error;
}

const cache = new Map<string, { on_hand: number }>();

async function handle(t: Transfer): Promise<Report> {
  try {
    const key = t.from + "/" + t.sku;
    const level = cache.get(key) ?? (await svc.stockLevel({ warehouse: t.from, sku: t.sku }));
    cache.set(key, level);
    if (level.on_hand < t.quantity) return { id: t.id, outcome: "insufficient", kind: null };
    await svc.stockWithdraw({ warehouse: t.from, sku: t.sku, quantity: t.quantity });
  } catch (error) {
    return { id: t.id, outcome: "failed", kind: kindOf(error) };
  }
  try {
    await svc.stockDeposit({ warehouse: t.to, sku: t.sku, quantity: t.quantity });
    return { id: t.id, outcome: "done", kind: null };
  } catch (error) {
    const kind = kindOf(error);
    try {
      await svc.stockDeposit({ warehouse: t.from, sku: t.sku, quantity: t.quantity });
      return { id: t.id, outcome: "rolled-back", kind };
    } catch (undoError) {
      return { id: t.id, outcome: "stuck", kind: kindOf(undoError) };
    }
  }
}

const transfers = JSON.parse(readFileSync("/work/transfers.json", "utf8")) as Transfer[];
let clean = true;
for (const transfer of transfers) {
  const report = await handle(transfer);
  console.log(JSON.stringify(report));
  if (report.outcome !== "done") clean = false;
}
process.exit(clean ? 0 : 4);
