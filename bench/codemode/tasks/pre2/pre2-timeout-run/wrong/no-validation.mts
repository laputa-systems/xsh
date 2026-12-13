import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";

type Job = { name: string; command: string[]; timeout_ms: number; after: string[] };
type Row = { name: string; status: "ok" | "failed" | "timeout" | "skipped"; exit: number | null };

function load(): Job[] {
  let data: unknown;
  try {
    data = JSON.parse(readFileSync("/work/jobs.json", "utf8"));
  } catch (error) {
    console.error(`jobs.json: ${String(error)}`);
    process.exit(2);
  }
  return data as Job[];
}

function execute(job: Job): Row {
  const [program, ...args] = job.command;
  const run = spawnSync(program, args, { stdio: "ignore", timeout: job.timeout_ms, killSignal: "SIGKILL" });
  if (run.error !== undefined) {
    const stopped = (run.error as NodeJS.ErrnoException).code === "ETIMEDOUT";
    return { name: job.name, status: stopped ? "timeout" : "failed", exit: null };
  }
  if (run.status === null) return { name: job.name, status: "failed", exit: null };
  return { name: job.name, status: run.status === 0 ? "ok" : "failed", exit: run.status };
}

const status = new Map<string, Row["status"]>();
const rows: Row[] = [];
for (const job of load()) {
  const blocked = job.after.some((dep) => status.get(dep) !== "ok");
  const row: Row = blocked ? { name: job.name, status: "skipped", exit: null } : execute(job);
  status.set(job.name, row.status);
  rows.push(row);
  console.log(JSON.stringify(row));
}
process.exitCode = rows.every((r) => r.status === "ok") ? 0 : 4;
