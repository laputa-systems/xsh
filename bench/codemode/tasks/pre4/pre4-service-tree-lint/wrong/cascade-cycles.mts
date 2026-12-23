import { lstatSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

function usage(message: string): never {
  console.error("service-tree-lint: " + message);
  process.exit(2);
}

const args = process.argv.slice(2);
if (args.length !== 1) usage("usage: service-tree-lint ROOT");
const root = args[0];
let isDir = false;
try {
  isDir = statSync(root).isDirectory();
} catch {
  isDir = false;
}
if (!isDir) usage(root + " is not a directory");

const byte = (a: string, b: string): number => (a < b ? -1 : a > b ? 1 : 0);
const names = readdirSync(root, { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name)
  .sort(byte);
const services = new Map<string, { runOk: boolean; runExec: boolean; deps: string[] }>();

for (const name of names) {
  const dir = join(root, name);
  const run = lstatSync(join(dir, "run"), { throwIfNoEntry: false });
  const runOk = run?.isFile() ?? false;
  const runExec = runOk && ((run!.mode & 0o111) !== 0);
  const dependsPath = join(dir, "depends");
  const depends = lstatSync(dependsPath, { throwIfNoEntry: false });
  let deps: string[] = [];
  if (depends !== undefined) {
    if (!depends.isFile()) usage(name + "/depends is not a regular file");
    let text: string;
    try {
      text = readFileSync(dependsPath, "utf8");
    } catch {
      usage("cannot read " + name + "/depends");
    }
    for (const line of text.split("\n")) {
      const dep = line.trim();
      if (dep !== "" && !deps.includes(dep)) deps.push(dep);
    }
  }
  services.set(name, { runOk, runExec, deps });
}

const edges = new Map<string, string[]>();
for (const name of names) {
  edges.set(name, services.get(name)!.deps.filter((dep) => services.has(dep)));
}

function reachesCycle(start: string): boolean {
  const seen = new Set<string>();
  const queue = [start];
  while (queue.length > 0) {
    const current = queue.shift()!;
    const inner = new Set<string>();
    const innerQueue = [current];
    while (innerQueue.length > 0) {
      const here = innerQueue.shift()!;
      for (const dep of edges.get(here) ?? []) {
        if (dep === current) return true;
        if (!inner.has(dep)) {
          inner.add(dep);
          innerQueue.push(dep);
        }
      }
    }
    for (const dep of edges.get(current) ?? []) {
      if (!seen.has(dep)) {
        seen.add(dep);
        queue.push(dep);
      }
    }
  }
  return false;
}

const lines: string[] = [];
for (const name of names) {
  const service = services.get(name)!;
  if (!service.runOk) lines.push("missing-run " + name);
  else if (!service.runExec) lines.push("not-executable " + name);
  for (const dep of service.deps) {
    if (!services.has(dep)) lines.push("dangling " + name + " " + dep);
  }
  if (reachesCycle(name)) lines.push("cycle " + name);
}
for (const line of lines) console.log(line);
process.exitCode = lines.length > 0 ? 4 : 0;
