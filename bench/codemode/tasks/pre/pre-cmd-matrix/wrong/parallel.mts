import { readFileSync, writeFileSync } from "node:fs";
import { execFile } from "node:child_process";

type Entry = { name: string; argv: string[]; timeout_ms: number };
type Row = { name: string; exit: number | null; timed_out: boolean; first_line: string };

function measure(entry: Entry): Promise<Row> {
  const [program, ...args] = entry.argv;
  return new Promise((resolve) => {
    execFile(program, args, { encoding: "utf8", timeout: entry.timeout_ms }, (error, stdout) => {
      if (error === null) {
        resolve({ name: entry.name, exit: 0, timed_out: false, first_line: stdout.split("\n")[0] });
      } else if (error.killed) {
        resolve({ name: entry.name, exit: null, timed_out: true, first_line: "" });
      } else if (typeof error.code === "number") {
        resolve({ name: entry.name, exit: error.code, timed_out: false, first_line: stdout.split("\n")[0] });
      } else {
        resolve({ name: entry.name, exit: null, timed_out: false, first_line: "" });
      }
    });
  });
}

const entries = JSON.parse(readFileSync("/work/matrix.json", "utf8")) as Entry[];
const rows = await Promise.all(entries.map(measure));
writeFileSync("/work/matrix-results.json", JSON.stringify(rows));
process.exit(rows.some((row) => row.timed_out) ? 4 : 0);
