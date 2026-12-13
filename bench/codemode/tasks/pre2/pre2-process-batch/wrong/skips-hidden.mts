import { spawn } from "node:child_process";
import { lstatSync, readdirSync } from "node:fs";

type Row = { file: string; exit: number | null };

const command = process.argv.slice(2);
if (command.length === 0) {
  console.error("usage: batch PROGRAM [ARGUMENT]...");
  process.exit(2);
}

const names = readdirSync("/work/in")
  .filter((name) => !name.startsWith(".") && lstatSync("/work/in/" + name).isFile())
  .sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));

function runOne(file: string): Promise<Row> {
  return new Promise((resolve) => {
    const child = spawn(command[0], [...command.slice(1), "/work/in/" + file], { stdio: "ignore" });
    child.on("error", () => resolve({ file, exit: null }));
    child.on("close", (code) => resolve({ file, exit: code }));
  });
}

const rows: Row[] = new Array(names.length);
let next = 0;
async function worker(): Promise<void> {
  while (next < names.length) {
    const index = next++;
    rows[index] = await runOne(names[index]);
  }
}
await Promise.all([worker(), worker(), worker()]);

for (const row of rows) console.log(JSON.stringify(row));
process.exit(rows.every((row) => row.exit === 0) ? 0 : 4);
