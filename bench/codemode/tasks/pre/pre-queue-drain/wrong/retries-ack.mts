import * as svc from "./svc.mts";

function typeOf(body: string): string | null {
  let doc: unknown;
  try {
    doc = JSON.parse(body);
  } catch {
    return null;
  }
  if (typeof doc !== "object" || doc === null || Array.isArray(doc)) return null;
  const kind = (doc as Record<string, unknown>).type;
  return typeof kind === "string" ? kind : null;
}

const handled = new Set<string>();
const byType: Record<string, number> = {};
let acked = 0;
let deadLettered = 0;
let failed = 0;
let duplicates = 0;
let batches = 0;
let drained = false;
let misses = 0;

while (true) {
  let batch: svc.Batch;
  try {
    batch = await svc.queueReceive({ limit: 3 });
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    misses += 1;
    if (misses === 3) break;
    continue;
  }
  misses = 0;
  if (batch.messages.length === 0) {
    drained = true;
    break;
  }
  batches += 1;
  for (const message of batch.messages) {
    if (handled.has(message.id)) {
      duplicates += 1;
      continue;
    }
    handled.add(message.id);
    const kind = typeOf(message.body);
    try {
      if (kind !== null) {
        try {
          await svc.queueAck({ id: message.id });
        } catch {
          await svc.queueAck({ id: message.id });
        }
        acked += 1;
        byType[kind] = (byType[kind] ?? 0) + 1;
      } else {
        await svc.queueDeadLetter({ id: message.id, reason: "malformed" });
        deadLettered += 1;
      }
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      failed += 1;
    }
  }
}

console.log(JSON.stringify({ acked, dead_lettered: deadLettered, failed, duplicates, batches, drained, by_type: byType }));
process.exitCode = drained && failed === 0 ? 0 : 4;
