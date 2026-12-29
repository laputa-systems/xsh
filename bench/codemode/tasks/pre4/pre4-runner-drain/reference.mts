import * as svc from "./svc.mts";

const args = process.argv.slice(2);
if (args.length !== 1) {
  console.error("usage: runner-drain RUNNER");
  process.exit(2);
}
const runner = args[0];
const byteOrder = (a: string, b: string): number => (a < b ? -1 : a > b ? 1 : 0);
const kindOf = (error: unknown): string => (error instanceof svc.ServiceError ? error.kind : "Failed");

interface Stop {
  stage: string;
  job: string | null;
  kind: string;
}

let polls = 0;
const cancelled: string[] = [];
let removed = false;
let stopped: Stop | null = null;

try {
  await svc.runnerPause({ runner });
} catch (error) {
  stopped = { stage: "pause", job: null, kind: kindOf(error) };
}

if (stopped === null) {
  let last: svc.Job[] = [];
  while (polls < 4) {
    polls += 1;
    try {
      last = await svc.jobsList({ runner });
    } catch (error) {
      stopped = { stage: "list", job: null, kind: kindOf(error) };
      break;
    }
    if (!last.some((job) => job.state === "running")) break;
  }

  if (stopped === null) {
    const targets = last
      .filter((job) => job.state === "running" || job.state === "queued")
      .map((job) => job.id)
      .sort(byteOrder);
    for (const jobId of targets) {
      try {
        await svc.jobsCancel({ job: jobId });
        cancelled.push(jobId);
      } catch (error) {
        stopped = { stage: "cancel", job: jobId, kind: kindOf(error) };
        break;
      }
    }
  }

  if (stopped === null) {
    try {
      await svc.runnerRemove({ runner });
      removed = true;
    } catch (error) {
      stopped = { stage: "remove", job: null, kind: kindOf(error) };
    }
  }
}

console.log(JSON.stringify({ polls, cancelled, removed, stopped }));
process.exitCode = stopped === null ? 0 : 5;
