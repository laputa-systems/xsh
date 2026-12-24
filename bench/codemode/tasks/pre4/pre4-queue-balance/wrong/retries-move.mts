import * as svc from "./svc.mts";

type QueueRow = { id: string; pending: number; limit: number };
type Move = { from: string; to: string };
type Failed = { from: string; to: string; kind: string };

function byteCmp(a: string, b: string): number {
  return Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8"));
}

function pick(queues: QueueRow[], source: boolean): number {
  let best = -1;
  let score = 0;
  for (let index = 0; index < queues.length; index++) {
    const amount = source
      ? queues[index].pending - queues[index].limit
      : queues[index].limit - queues[index].pending;
    if (amount <= 0) continue;
    if (best < 0 || amount > score || (amount === score && byteCmp(queues[index].id, queues[best].id) < 0)) {
      best = index;
      score = amount;
    }
  }
  return best;
}

const queues: QueueRow[] = (await svc.queuesList({ pool: process.argv[2] })).map((queue) => ({
  id: queue.id,
  pending: queue.pending,
  limit: queue.limit,
}));
const moved: Move[] = [];
let failed: Failed | null = null;
while (true) {
  const sourceIndex = pick(queues, true);
  if (sourceIndex < 0) break;
  const destIndex = pick(queues, false);
  const from = queues[sourceIndex].id;
  const to = queues[destIndex].id;
  try {
    await svc.queuesMove({ from, to });
    queues[sourceIndex].pending -= 1;
    queues[destIndex].pending += 1;
    moved.push({ from, to });
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    try {
      await svc.queuesMove({ from, to });
    } catch {
      // ignore the retry failure
    }
    failed = { from, to, kind: error.kind };
    break;
  }
}
console.log(JSON.stringify({ moved, failed }));
process.exitCode = failed !== null ? 4 : 0;
