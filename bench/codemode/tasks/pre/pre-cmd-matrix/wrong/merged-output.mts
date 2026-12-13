import { readFileSync, writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";

type Entry = { name: string; argv: string[]; timeout_ms: number };
type Row = { name: string; exit: number | null; timed_out: boolean; first_line: string };

function measure(entry: Entry): Row {
  const [program, ...args] = entry.argv;
  const run = spawnSync(program, args, { encoding: "utf8", timeout: entry.timeout_ms, stdio: ["ignore", "pipe", "pipe"] });
  if (run.error !== undefined) {
    const timedOut = (run.error as NodeJS.ErrnoException).code === "ETIMEDOUT";
    return { name: entry.name, exit: null, timed_out: timedOut, first_line: "" };
  }
  return { name: entry.name, exit: run.status, timed_out: false, first_line: (run.stdout + run.stderr).split("\n")[0] };
}

const entries = JSON.parse(readFileSync("/work/matrix.json", "utf8")) as Entry[];
const rows = entries.map(measure);
writeFileSync("/work/matrix-results.json", JSON.stringify(rows));
process.exit(rows.some((row) => row.timed_out) ? 4 : 0);
