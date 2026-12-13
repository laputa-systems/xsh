import { spawnSync } from "node:child_process";
import { closeSync, openSync, rmSync, writeSync } from "node:fs";

const lock = "/work/run.lock";
const [program, ...rest] = process.argv.slice(2);

let fd: number;
try {
  fd = openSync(lock, "wx");
} catch (error) {
  if ((error as NodeJS.ErrnoException).code === "EEXIST") {
    console.error("run.lock exists: another run holds the lock");
    process.exit(75);
  }
  throw error;
}
writeSync(fd, "locked\n");
closeSync(fd);

const run = spawnSync(program, rest, { stdio: "inherit" });
if (run.error !== undefined) {
  console.error(`cannot start ${program}`);
  process.exit(127);
}
rmSync(lock);
process.exit(run.status ?? 128);
