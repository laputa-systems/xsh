import * as svc from "./svc.mts";

type Row = {
  target: string;
  status: "skipped" | "passed" | "failed" | "exhausted" | "canceled";
  polls: number;
};

function positiveOption(text: string | undefined): number {
  const n = Number(text);
  return Number.isInteger(n) && n >= 1 && n <= 99 && String(n) === text ? n : 0;
}

const [limitText, budgetText, mode, ...targets] = process.argv.slice(2);
const limit = positiveOption(limitText);
const budget = positiveOption(budgetText);
if (!limit || !budget || (mode !== "keep" && mode !== "stop") ||
    targets.includes("") || new Set(targets).size !== targets.length) {
  console.error("usage: build-fanout LIMIT BUDGET keep|stop [TARGET ...]");
  process.exit(2);
}

const rows: Row[] = targets.map(target => ({ target, status: "skipped", polls: 0 }));
const live = new Map<string, Row>();
let next = 0;
let stopping = false;

while (next < rows.length || live.size > 0) {
  while (next < rows.length && live.size < limit) {
    const row = rows[next++];
    const { job } = await svc.buildsStart({ target: row.target });
    live.set(job, row);
  }
  for (const [job, row] of live) {
    row.polls++;
    let state: string;
    try {
      state = (await svc.buildsPoll({ job })).state;
    } catch (error) {
      if (!(error instanceof svc.ServiceError) || error.kind !== "Failed") throw error;
      state = "failed";
    }
    if (state === "running") {
      if (row.polls <= budget) continue;
      await svc.buildsCancel({ job });
      row.status = "exhausted";
    } else {
      row.status = state === "passed" ? "passed" : "failed";
    }
    live.delete(job);
    if (mode === "stop" && row.status !== "passed") {
      stopping = true;
      break;
    }
  }
  if (stopping) break;
}

for (const [job, row] of live) {
  await svc.buildsCancel({ job });
  row.status = "canceled";
}

rows.sort((a, b) => Buffer.compare(Buffer.from(a.target), Buffer.from(b.target)));
console.log(JSON.stringify({ results: rows }));
process.exitCode = rows.every(row => row.status === "passed") ? 0 : 5;
