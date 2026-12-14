import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Line = { sku: string; quantity: number };
const cart = JSON.parse(readFileSync("/work/cart.json", "utf8")) as { order: string; lines: Line[] };

function kindOf(error: unknown): string {
  if (error instanceof svc.ServiceError) return error.kind;
  throw error;
}

const merged = new Map<string, number>();
for (const line of cart.lines) merged.set(line.sku, (merged.get(line.sku) ?? 0) + line.quantity);

if (merged.size === 0) {
  console.log("empty " + cart.order);
  process.exit(0);
}

const held: string[] = [];
let headline = "";
for (const [sku, quantity] of merged) {
  try {
    const reservation = await svc.stockReserve({ order: cart.order, sku, quantity });
    held.push(reservation.id);
  } catch (error) {
    headline = "rejected " + sku + " " + kindOf(error);
    break;
  }
}

if (headline === "") {
  try {
    await svc.ordersConfirm({ order: cart.order, reservations: held });
    console.log("confirmed " + cart.order);
    process.exit(0);
  } catch (error) {
    console.log("unconfirmed " + kindOf(error));
    process.exit(4);
  }
}

console.log(headline);
let leaked = 0;
for (const reservation of [...held].reverse()) {
  try {
    await svc.stockRelease({ reservation });
  } catch (error) {
    leaked += 1;
    console.log("leaked " + reservation + " " + kindOf(error));
  }
}
process.exit(leaked > 0 ? 5 : 4);
