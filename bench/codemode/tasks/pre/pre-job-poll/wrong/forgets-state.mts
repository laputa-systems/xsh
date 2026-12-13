import { setTimeout as sleep } from "node:timers/promises";
import * as svc from "./svc.mts";

const TRANSIENT = new Set(["Timeout", "Unavailable", "RateLimited"]);

function kindOf(error: unknown): string {
  return error instanceof svc.ServiceError ? error.kind : "Failed";
}

const [name, limit] = process.argv.slice(2);
const budget = Number(limit);

let job: svc.Job;
try {
  job = await svc.jobsSubmit({ name });
} catch (error) {
  console.error(`jobs_submit failed: ${kindOf(error)}`);
  process.exit(5);
}

let state = "unknown";
let detail: string | null = null;
let polls = 0;

while (polls < budget) {
  if (polls > 0) await sleep(100);
  polls += 1;
  try {
    const status = await svc.jobsStatus({ id: job.id });
    state = status.state;
    detail = status.detail;
  } catch (error) {
    state = "unknown";
    detail = null;
    if (!TRANSIENT.has(kindOf(error))) {
      console.error(`jobs_status failed: ${kindOf(error)}`);
      process.exit(5);
    }
  }
  if (state === "done" || state === "failed") break;
}

console.log(JSON.stringify({ id: job.id, state, detail, polls }));
process.exitCode = state === "done" ? 0 : 4;
