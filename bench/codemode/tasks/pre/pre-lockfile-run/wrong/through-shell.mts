import { spawnSync } from "node:child_process";
import { closeSync, openSync, rmSync, writeSync } from "node:fs";

const lock = "/work/run.lock";
const argv = process.argv.slice(2);

function acquire(): boolean {
  try {
    const fd = openSync(lock, "wx");
    writeSync(fd, "locked\n");
    closeSync(fd);
    return true;
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === "EEXIST") return false;
    throw error;
  }
}

function main(): number {
  if (!acquire()) {
    console.error("run.lock exists: another run holds the lock");
    return 75;
  }
  try {
    const [program, ...rest] = argv;
    const run = spawnSync([program, ...rest].join(" "), { stdio: "inherit", shell: true });
    if (run.error !== undefined) {
      console.error(`cannot start ${program}`);
      return 127;
    }
    return run.status ?? 128;
  } finally {
    rmSync(lock);
  }
}

process.exitCode = main();
