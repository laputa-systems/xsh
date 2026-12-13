import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";

const NAME = /^([A-Za-z_][A-Za-z0-9_]*)=(.*)$/;
const DOUBLE_QUOTED = /^"(?:[^"\\]|\\["\\])*"$/;
const SINGLE_QUOTED = /^'[^']*'$/;

function unquote(raw: string): string | null {
  const text = raw.replace(/^[ \t]+|[ \t]+$/g, "");
  if (text.startsWith('"')) {
    return DOUBLE_QUOTED.test(text) ? text.slice(1, -1).replace(/\\(["\\])/g, "$1") : null;
  }
  if (text.startsWith("'")) {
    return SINGLE_QUOTED.test(text) ? text.slice(1, -1) : null;
  }
  return text;
}

const [program, ...rest] = process.argv.slice(2);
const environment: Record<string, string> = { PATH: process.env.PATH ?? "" };
const malformed: number[] = [];
const lines = readFileSync("/work/app.env", "utf8").split("\n");
if (lines[lines.length - 1] === "") lines.pop();
lines.forEach((line, index) => {
  if (/^[ \t]*(#.*)?$/.test(line)) return;
  const parts = NAME.exec(line);
  const value = parts === null ? null : unquote(parts[2]);
  if (parts === null || value === null) malformed.push(index + 1);
  else environment[parts[1]] = value;
});

if (malformed.length > 0) {
  for (const number of malformed) console.error(`app.env:${number}: malformed line`);
  process.exit(2);
}

const run = spawnSync([program, ...rest].join(" "), { env: environment, stdio: "inherit", shell: true });
if (run.error !== undefined) {
  console.error(`cannot start ${program}: ${run.error.message}`);
  process.exit(127);
}
process.exit(run.status ?? 1);
