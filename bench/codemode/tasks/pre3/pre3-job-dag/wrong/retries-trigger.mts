import * as svc from "./svc.mts";

const pipeline = process.argv[2];
const graph = await svc.jobsGraph({ pipeline });
const ids = new Set(graph.jobs.map((job) => job.id));
if (graph.jobs.some((job) => job.needs.some((need) => !ids.has(need)))) {
  console.error("a job needs an id that no job has");
  process.exit(2);
}

let remaining = [...graph.jobs];
const taken = new Set<string>();
const order: typeof remaining = [];
while (remaining.length > 0) {
  const ready = remaining
    .filter((job) => job.needs.every((need) => taken.has(need)))
    .sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  if (ready.length === 0) {
    console.error("the jobs depend on each other in a cycle");
    process.exit(2);
  }
  const next = ready[0];
  order.push(next);
  taken.add(next.id);
  remaining = remaining.filter((job) => job.id !== next.id);
}

async function runJob(id: string): Promise<string> {
  try {
    let started;
    try {
      started = await svc.jobsTrigger({ id });
    } catch {
      started = await svc.jobsTrigger({ id });
    }
    const finished = await svc.jobsWait({ run_id: started.run_id });
    return finished.state === "succeeded" ? "succeeded" : "failed";
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    return "failed";
  }
}

const status = new Map<string, string>();
for (const job of order) {
  const blocked = job.needs.some((need) => status.get(need) !== "succeeded");
  status.set(job.id, blocked ? "skipped" : await runJob(job.id));
  console.log(job.id + " " + status.get(job.id));
}
process.exit(order.every((job) => status.get(job.id) === "succeeded") ? 0 : 4);
