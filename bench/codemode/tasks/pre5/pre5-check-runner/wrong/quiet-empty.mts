import { readFileSync } from "node:fs";
import { spawn } from "node:child_process";

type Check = { id: string; command: string; timeout_ms: number; needs: string[] };
type Plan = { parallel: number; checks: Check[] };
type Status = "passed" | "failed" | "timed_out" | "skipped";
type Result = { id: string; status: Status };

function readPlan(args: string[]): Plan {
  if (args.length !== 1) throw new Error("expected one plan path");
  const plan: Plan = JSON.parse(readFileSync(args[0], "utf8"));
  const ids = new Set(plan.checks.map(check => check.id));
  for (const check of plan.checks) {
    for (const dep of check.needs) {
      if (!ids.has(dep)) throw new Error(`unknown dependency: ${dep}`);
    }
  }
  return plan;
}

function run(check: Check): Promise<Result> {
  return new Promise(resolve => {
    const child = spawn("/bin/sh", ["-c", check.command], {
      cwd: "/work", stdio: "ignore",
    });
    let expired = false;
    const timer = setTimeout(() => {
      expired = child.kill("SIGKILL");
    }, check.timeout_ms);
    function finish(status: Status) {
      clearTimeout(timer);
      resolve({ id: check.id, status });
    }
    child.once("error", () => finish("failed"));
    child.once("exit", code => {
      finish(expired ? "timed_out" : code === 0 ? "passed" : "failed");
    });
  });
}

async function execute(plan: Plan): Promise<Result[]> {
  const pending = new Set(plan.checks);
  const running = new Map<string, Promise<Result>>();
  const results = new Map<string, Status>();
  while (pending.size > 0 || running.size > 0) {
    for (const check of pending) {
      const needs = check.needs.map(dep => results.get(dep));
      if (needs.some(status => status !== undefined && status !== "passed")) {
        pending.delete(check);
        results.set(check.id, "skipped");
      } else if (running.size < plan.parallel && needs.every(status => status === "passed")) {
        pending.delete(check);
        running.set(check.id, run(check));
      }
    }
    if (running.size > 0) {
      const { id, status } = await Promise.race(running.values());
      running.delete(id);
      results.set(id, status);
    }
  }
  return plan.checks.map(({ id }) => ({ id, status: results.get(id)! }));
}

let plan: Plan;
try {
  plan = readPlan(process.argv.slice(2));
} catch {
  console.error("invalid invocation or plan");
  process.exit(2);
}
const rows = await execute(plan);
if (rows.length > 0) console.log(JSON.stringify(rows));
process.exitCode = rows.every(row => row.status === "passed") ? 0 : 4;
