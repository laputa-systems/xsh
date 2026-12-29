import { lstatSync, readdirSync, renameSync, rmSync } from "node:fs";
import { join } from "node:path";

const digits = /^[0-9]+$/;
const rotatedShape = /^app\.log\.([1-9][0-9]*)$/;

function usage(message: string): never {
  console.error("log-rotate: " + message);
  process.exit(2);
}

const args = process.argv.slice(2);
if (args.length !== 3) usage("usage: log-rotate DIR MAX_BYTES KEEP");
const dir = args[0];
let isDir = false;
try {
  isDir = lstatSync(dir).isDirectory();
} catch {
  isDir = false;
}
if (!isDir) usage(dir + " is not a directory");
if (!digits.test(args[1]) || !digits.test(args[2])) usage("MAX_BYTES and KEEP must be decimal integers");
const maxBytes = Number(args[1]);
const keep = Number(args[2]);
if (maxBytes <= 0 || keep <= 0) usage("MAX_BYTES and KEEP must be positive");

let liveSize: number | null = null;
const rotated: { number: number; name: string }[] = [];
for (const name of readdirSync(dir)) {
  const info = lstatSync(join(dir, name));
  if (name === "app.log") {
    if (!info.isFile()) usage("app.log is not a regular file");
    liveSize = info.size;
  } else if (info.isFile()) {
    const match = rotatedShape.exec(name);
    if (match !== null) rotated.push({ number: Number(match[1]), name });
  }
}
if (liveSize === null || liveSize <= maxBytes) process.exit(0);

rotated.sort((a, b) => a.number - b.number);
const plan: { from: string; to: number }[] = [];
rotated.forEach((item, index) => plan.push({ from: item.name, to: index + 2 }));
for (const item of [...plan].reverse()) {
  const from = join(dir, item.from);
  if (item.to > keep) rmSync(from);
  else if (item.from !== "app.log." + item.to) renameSync(from, join(dir, "app.log." + item.to));
}
renameSync(join(dir, "app.log"), join(dir, "app.log.1"));
