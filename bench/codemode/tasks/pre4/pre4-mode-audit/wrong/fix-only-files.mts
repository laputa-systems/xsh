import { chmodSync, lstatSync, readFileSync, readdirSync } from "node:fs";

function usage(message: string): never {
  console.error("mode-audit: " + message);
  process.exit(2);
}

const args = process.argv.slice(2);
let fix = false;
let root: string;
if (args.length === 1) root = args[0];
else if (args.length === 2 && args[0] === "--fix") {
  fix = true;
  root = args[1];
} else usage("usage: mode-audit [--fix] ROOT");

let rootIsDir = false;
try {
  rootIsDir = lstatSync(root).isDirectory();
} catch {
  rootIsDir = false;
}
if (!rootIsDir) usage(root + " is not a directory");

interface Rule {
  path: string;
  mode: number;
}
let policyText: string;
try {
  policyText = readFileSync("/work/policy.txt", "utf8");
} catch {
  usage("cannot read /work/policy.txt");
}
const rules: Rule[] = [];
for (const raw of policyText.split("\n")) {
  const line = raw.trim();
  if (line === "" || line.startsWith("#")) continue;
  const fields = line.split(/[ \t]+/);
  if (fields.length !== 2) usage("a policy line must hold MODE and PATH");
  const [modeText, pathText] = fields;
  if (!/^[0-7]{3}$/.test(modeText)) usage("bad mode " + modeText);
  if (!pathText.startsWith("/") || (pathText !== "/" && pathText.endsWith("/"))) {
    usage("bad rule path " + pathText);
  }
  rules.push({ path: pathText, mode: parseInt(modeText, 8) });
}

function expectedMode(path: string): number | null {
  let best: Rule | null = null;
  for (const rule of rules) {
    if (rule.path !== "/" && path !== rule.path && !path.startsWith(rule.path + "/")) continue;
    if (best === null || Buffer.byteLength(rule.path) >= Buffer.byteLength(best.path)) best = rule;
  }
  return best === null ? null : best.mode;
}

interface Entry {
  path: string;
  fsPath: string;
  mode: number;
}

function modeOf(path: string): number {
  return lstatSync(path).mode & 0o777;
}

function visit(dir: string, prefix: string): Entry[] {
  const found: Entry[] = [];
  const children = readdirSync(dir, { withFileTypes: true }).sort((a, b) =>
    a.name < b.name ? -1 : a.name > b.name ? 1 : 0,
  );
  for (const child of children) {
    if (!child.isDirectory() && !child.isFile()) continue;
    const fsPath = dir + "/" + child.name;
    const path = prefix + "/" + child.name;
    found.push({ path, fsPath, mode: modeOf(fsPath) });
    if (child.isDirectory()) found.push(...visit(fsPath, path));
  }
  return found;
}

const entries: Entry[] = [{ path: root, fsPath: root, mode: modeOf(root) }, ...visit(root, root)];
const mismatches: { path: string; fsPath: string; actual: number; expected: number }[] = [];
for (const entry of entries) {
  const expected = expectedMode(entry.path);
  if (expected !== null && entry.mode !== expected) {
    mismatches.push({ path: entry.path, fsPath: entry.fsPath, actual: entry.mode, expected });
  }
}
mismatches.sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
const octal = (mode: number): string => mode.toString(8).padStart(3, "0");
for (const item of mismatches) {
  console.log(item.path + " " + octal(item.actual) + " " + octal(item.expected));
}
if (fix) {
  const order = [...mismatches].sort((a, b) => Buffer.byteLength(b.path) - Buffer.byteLength(a.path));
  for (const item of order) {
    if (lstatSync(item.fsPath).isFile()) chmodSync(item.fsPath, item.expected);
  }
  process.exit(0);
}
process.exitCode = mismatches.length > 0 ? 4 : 0;
