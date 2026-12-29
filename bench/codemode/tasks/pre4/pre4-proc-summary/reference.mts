import fs from "node:fs";
import { TextDecoder } from "node:util";

const digits = /^[0-9]+$/;
const rssForm = /^[0-9]+ kB$/;

type Proc = { pid: string; name: string; user: string; size_kb: number };
type UserRow = { user: string; count: number; size_kb: number };
type Largest = { pid: string; name: string; size_kb: number };

function byteCmp(a: string, b: string): number {
  return Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8"));
}

function parseProc(pid: string, text: string): Proc | null {
  const fields = new Map<string, string>();
  let bad = false;
  for (const line of text.split("\n")) {
    const at = line.indexOf(":");
    if (line === "" || at < 0) continue;
    const key = line.slice(0, at);
    if (key !== "Name" && key !== "User" && key !== "VmRSS") continue;
    if (fields.has(key)) bad = true;
    else fields.set(key, line.slice(at + 1).trim());
  }
  if (bad) return null;
  const name = fields.get("Name");
  const user = fields.get("User");
  const rss = fields.get("VmRSS");
  if (name === undefined || user === undefined || rss === undefined) return null;
  if (name === "" || user === "" || !rssForm.test(rss)) return null;
  const size = Number.parseInt(rss.split(" ")[0], 10);
  if (!Number.isSafeInteger(size) || size < 0) return null;
  return { pid, name, user, size_kb: size };
}

const args = process.argv.slice(2);
if (args.length !== 1) {
  console.error("usage: proc-summary DIR");
  process.exit(2);
}
const dir = args[0];
let names: string[];
try {
  if (!fs.statSync(dir).isDirectory()) throw new Error("not a directory");
  names = fs.readdirSync(dir);
} catch {
  console.error(`${dir} is not a readable directory`);
  process.exit(2);
}
names.sort(byteCmp);
const decoder = new TextDecoder("utf-8", { fatal: true });
const skipped: string[] = [];
const procs: Proc[] = [];
for (const name of names) {
  if (!digits.test(name)) continue;
  const path = `${dir}/${name}`;
  let text: string | null = null;
  try {
    if (fs.lstatSync(path).isFile()) text = decoder.decode(fs.readFileSync(path));
  } catch {
    text = null;
  }
  const proc = text === null ? null : parseProc(name, text);
  if (proc === null) skipped.push(name);
  else procs.push(proc);
}
const totals = new Map<string, { count: number; size_kb: number }>();
for (const proc of procs) {
  const old = totals.get(proc.user) ?? { count: 0, size_kb: 0 };
  totals.set(proc.user, { count: old.count + 1, size_kb: old.size_kb + proc.size_kb });
}
const users: UserRow[] = [...totals.keys()]
  .sort(byteCmp)
  .map((user) => ({ user, count: totals.get(user)!.count, size_kb: totals.get(user)!.size_kb }));
const largest: Largest[] = [...procs]
  .sort((a, b) => b.size_kb - a.size_kb || byteCmp(a.pid, b.pid))
  .slice(0, 3)
  .map((proc) => ({ pid: proc.pid, name: proc.name, size_kb: proc.size_kb }));
skipped.sort(byteCmp);
console.log(JSON.stringify({ skipped, users, largest }));
