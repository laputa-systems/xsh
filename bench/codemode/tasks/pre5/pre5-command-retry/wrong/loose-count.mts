import { spawnSync } from "node:child_process";
import { closeSync, openSync } from "node:fs";

type Attempt = {
  attempt: number;
  log: string;
  result: "ok" | "failed" | "timeout";
  code: number | null;
};

function decimal(text: string | undefined, min: number, max: number): number | null {
  if (!text || /[^0-9]/.test(text)) return null;
  const value = Number(text);
  return value >= min && value <= max ? value : null;
}

function main(args: string[]): number {
  const [countText, secondsText, command, ...commandArgs] = args;
  const count = Number.parseInt(countText ?? "", 10);
  const seconds = decimal(secondsText?.replace(/^[ \t]+|[ \t]+$/g, "").replace(/^\+/, ""), 0, 10);
  if (command === undefined || !(count >= 0 && count <= 20) || seconds === null) {
    console.error("usage: command-retry ATTEMPTS SECONDS COMMAND [ARG ...]");
    return 2;
  }

  const attempts: Attempt[] = [];
  let succeeded = false;
  for (let attempt = 1; attempt <= count; attempt++) {
    const log = `attempt-${attempt}.log`;
    const fd = openSync(`/work/${log}`, "w");
    const child = (() => {
      try {
        return spawnSync(command, commandArgs, {
          cwd: "/work",
          env: { ...process.env, RETRY_ATTEMPT: String(attempt) },
          stdio: ["ignore", fd, fd],
          timeout: Math.max(seconds, 1) * 1000,
          killSignal: "SIGKILL",
        });
      } finally {
        closeSync(fd);
      }
    })();

    if ((child.error as NodeJS.ErrnoException | undefined)?.code === "ETIMEDOUT") {
      attempts.push({ attempt, log, result: "timeout", code: null });
      continue;
    }

    const code = child.status!;
    attempts.push({ attempt, log, result: code === 0 ? "ok" : "failed", code });
    if (code === 0) {
      succeeded = true;
      break;
    }
  }

  console.log(JSON.stringify({ attempts }));
  return succeeded ? 0 : 4;
}

process.exitCode = main(process.argv.slice(2));
