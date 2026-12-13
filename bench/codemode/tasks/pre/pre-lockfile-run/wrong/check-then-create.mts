import { spawnSync } from "node:child_process";
import { existsSync, rmSync, writeFileSync } from "node:fs";

const lock = "/work/run.lock";
const [program, ...rest] = process.argv.slice(2);

if (existsSync(lock)) {
  console.error("run.lock exists: another run holds the lock");
  process.exit(75);
}
writeFileSync(lock, "locked\n");

let code: number;
try {
  const run = spawnSync(program, rest, { stdio: "inherit" });
  if (run.error !== undefined) {
    console.error(`cannot start ${program}`);
    code = 127;
  } else {
    code = run.status ?? 128;
  }
} finally {
  rmSync(lock);
}
process.exit(code);
