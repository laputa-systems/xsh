import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";

type Check = { name: string; path: string; arg: string; min: string; timeout_ms: number };
type Row = { name: string; status: string; version: string };

const numbers = (version: string): number[] => version.split(".").map(Number);

function older(found: string, minimum: string): boolean {
  const a = numbers(found);
  const b = numbers(minimum);
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const x = a[i] ?? 0;
    const y = b[i] ?? 0;
    if (x !== y) return x < y;
  }
  return false;
}

function inspect(check: Check): Row {
  const run = spawnSync(check.path, [check.arg], {
    encoding: "utf8",
    timeout: check.timeout_ms,
    stdio: ["ignore", "pipe", "pipe"],
  });
  if (run.error !== undefined) {
    const timedOut = (run.error as NodeJS.ErrnoException).code === "ETIMEDOUT";
    const partial = String(run.stdout ?? "").match(/[0-9]+(\.[0-9]+)+/);
    if (timedOut && partial !== null) {
      return { name: check.name, status: older(partial[0], check.min) ? "old" : "ok", version: partial[0] };
    }
    return { name: check.name, status: timedOut ? "timeout" : "missing", version: "-" };
  }
  const found = (run.stdout + run.stderr).match(/[0-9]+(\.[0-9]+)+/);
  if (run.status !== 0 || found === null) return { name: check.name, status: "unknown", version: "-" };
  return { name: check.name, status: older(found[0], check.min) ? "old" : "ok", version: found[0] };
}

const checks = JSON.parse(readFileSync("/work/tools.json", "utf8")) as Check[];
const rows = checks.map(inspect);
for (const row of rows) console.log(row.name + " " + row.status + " " + row.version);
process.exit(rows.every((row) => row.status === "ok") ? 0 : 4);
