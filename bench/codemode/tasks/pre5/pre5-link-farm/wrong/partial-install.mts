import fs from "node:fs";

const packages = "/work/packages";
const target = "/work/target";
const proposals = new Map<string, string[]>();

function invalid(message: string): never {
  console.error(message);
  process.exit(2);
}

if (process.argv.length !== 2) invalid("usage: link-farm");
const available = new Set(fs.readdirSync(packages));
const text = fs.readFileSync("/work/selection.txt", "utf8");
const names = text === "" ? [] : text.split("\n");
if (text.endsWith("\n")) names.pop();
for (const name of names) {
  if (!available.has(name)) invalid(`invalid package name: ${JSON.stringify(name)}`);
}

function collect(root: string, relative = ""): void {
  for (const entry of fs.readdirSync(root + relative, { withFileTypes: true })) {
    const path = relative + entry.name;
    if (entry.isDirectory()) {
      collect(root, path + "/");
    } else {
      const sources = proposals.get(path) ?? [];
      sources.push(root + path);
      proposals.set(path, sources);
    }
  }
}

function parents(path: string): string[] {
  const parts = path.split("/");
  parts.pop();
  return parts.map((_, index) => parts.slice(0, index + 1).join("/"));
}

function inspect(path: string, source: string): "blocked" | "absent" | "matching" {
  for (const parent of parents(path)) {
    const entry = fs.lstatSync(`${target}/${parent}`, { throwIfNoEntry: false });
    if (!entry) return "absent";
    if (!entry.isDirectory()) return "blocked";
  }
  const full = `${target}/${path}`;
  const entry = fs.lstatSync(full, { throwIfNoEntry: false });
  if (!entry) return "absent";
  return entry.isSymbolicLink() && fs.readlinkSync(full) === source ? "matching" : "blocked";
}

for (const name of new Set(names)) collect(`${packages}/${name}/`);
const prefixes = new Set([...proposals.keys()].flatMap(parents));
const byteOrder = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));
const paths = [...proposals.keys()].sort(byteOrder);
const conflicts: string[] = [];
const created: string[] = [];
const unchanged: string[] = [];

for (const path of paths) {
  const sources = proposals.get(path)!;
  const state = inspect(path, sources[0]);
  if (sources.length > 1 || prefixes.has(path) || state === "blocked") conflicts.push(path);
  else if (state === "matching") unchanged.push(path);
  else created.push(path);
}

function install(paths: string[]): void {
  for (const path of paths) {
    const full = `${target}/${path}`;
    fs.mkdirSync(full.slice(0, full.lastIndexOf("/")), { recursive: true });
    fs.symlinkSync(proposals.get(path)![0], full);
  }
}

if (conflicts.length) {
  install(created.filter(path => byteOrder(path, conflicts[0]) < 0));
  console.log(JSON.stringify({ conflicts }));
  process.exitCode = 4;
} else {
  install(created);
  console.log(JSON.stringify({ created, unchanged }));
}
