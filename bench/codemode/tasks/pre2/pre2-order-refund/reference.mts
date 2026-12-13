import * as svc from "./svc.mts";

function kindOf(error: unknown): string {
  return error instanceof svc.ServiceError ? error.kind : "Failed";
}

const store = process.argv[2];

let orders: svc.Order[];
try {
  orders = await svc.ordersList({ store });
} catch (error) {
  console.error(kindOf(error));
  process.exit(5);
}

async function issue(order: svc.Order): Promise<{ refund: string } | { failed: string }> {
  let kind = "Failed";
  for (let call = 1; call <= 3; call++) {
    try {
      const refund = await svc.refundsIssue({ order: order.id, cents: order.cents });
      return { refund: refund.id };
    } catch (error) {
      kind = kindOf(error);
      if (kind !== "Timeout") break;
    }
  }
  return { failed: kind };
}

const handled = new Set<string>();
let failed = 0;
for (const order of orders) {
  if (handled.has(order.id)) continue;
  handled.add(order.id);
  if (order.payment !== "failed" || order.refunded) continue;
  const result = await issue(order);
  if ("refund" in result) {
    console.log(`refunded ${order.id} ${result.refund}`);
  } else {
    failed += 1;
    console.log(`failed ${order.id} ${result.failed}`);
  }
}
process.exitCode = failed > 0 ? 4 : 0;
