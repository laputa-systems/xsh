import { spawn } from "node:child_process";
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
  const fail = (message: string): never => {
    console.error(`jobs.json: ${message}`);
    process.exit(2);
  };
  if (!Array.isArray(data)) return fail("not an array");
  const names: string[] = [];
  for (const job of data as Record<string, unknown>[]) {
    const { name, command, timeout_ms: timeout, after } = job;
    if (typeof name !== "string" || name === "" || names.includes(name)) return fail("bad name");
    if (!Array.isArray(command) || command.length === 0 || !command.every((a) => typeof a === "string")) return fail(`bad command in ${name}`);
    if (!Number.isInteger(timeout) || (timeout as number) <= 0) return fail(`bad timeout in ${name}`);
    if (!Array.isArray(after) || !after.every((a) => typeof a === "string" && names.includes(a))) return fail(`bad after in ${name}`);
    names.push(name);
  }
  return data as Job[];
}

function execute(job: Job): Promise<Row> {
  const [program, ...args] = job.command;
  return new Promise((resolve) => {
    const child = spawn(program, args, { stdio: ["ignore", "pipe", "pipe"] });
    let stopped = false;
    let failed = false;
    child.stdout.resume();
    child.stderr.resume();
    const timer = setTimeout(() => { stopped = true; child.kill("SIGKILL"); }, job.timeout_ms);
    child.on("error", () => { failed = true; clearTimeout(timer); resolve({ name: job.name, status: "failed", exit: null }); });
    child.on("close", (code) => {
      clearTimeout(timer);
      if (failed) return;
      if (stopped) return resolve({ name: job.name, status: "timeout", exit: null });
      if (code === null) return resolve({ name: job.name, status: "failed", exit: null });
      resolve({ name: job.name, status: code === 0 ? "ok" : "failed", exit: code });
    });
  });
}

const status = new Map<string, Row["status"]>();
const rows: Row[] = [];
for (const job of load()) {
  const blocked = job.after.some((dep) => status.get(dep) !== "ok");
  const row: Row = blocked ? { name: job.name, status: "skipped", exit: null } : await execute(job);
  status.set(job.name, row.status);
  rows.push(row);
  console.log(JSON.stringify(row));
}
process.exitCode = rows.every((r) => r.status === "ok") ? 0 : 4;
