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
  let name: string | null = null;
  let user: string | null = null;
  let rss: string | null = null;
  let bad = false;
  for (const line of text.split("\n")) {
    if (line === "") continue;
    const at = line.indexOf(":");
    if (at < 0) continue;
    const key = line.slice(0, at);
    const value = line.slice(at + 1).trim();
    if (key === "Name") {
      if (name !== null) bad = true;
      else name = value;
    } else if (key === "User") {
      if (user !== null) bad = true;
      else user = value;
    } else if (key === "VmRSS") {
      if (rss !== null) bad = true;
      else rss = value;
    }
  }
  if (bad || name === null || user === null || rss === null) return null;
  const nameText: string = name;
  const userText: string = user;
  const rssText: string = rss;
  if (nameText === "" || userText === "") return null;
  if (!rssForm.test(rssText)) return null;
  const size = Number.parseInt(rssText.split(" ")[0], 10);
  if (!Number.isSafeInteger(size) || size < 0) return null;
  return { pid, name: nameText, user: userText, size_kb: size };
}

const args = process.argv.slice(2);
if (args.length !== 1) {
  console.error("usage: proc-summary DIR");
  process.exit(2);
}

const dir = args[0];
try {
  if (!fs.statSync(dir).isDirectory()) {
    console.error(`${dir} is not a readable directory`);
    process.exit(2);
  }
} catch {
  console.error(`${dir} is not a readable directory`);
  process.exit(2);
}

let names: string[];
try {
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
  let kind = "";
  try {
    const info = fs.lstatSync(path);
    if (info.isFile()) kind = "file";
    else if (info.isDirectory()) kind = "dir";
    else if (info.isSymbolicLink()) kind = "symlink";
    else kind = "other";
  } catch {
    skipped.push(name);
    continue;
  }
  if (kind !== "file") {
    skipped.push(name);
    continue;
  }
  let text: string;
  try {
    text = decoder.decode(fs.readFileSync(path));
  } catch {
    skipped.push(name);
    continue;
  }
  const proc = parseProc(name, text);
  if (proc === null) skipped.push(name);
  else procs.push(proc);
}

const totals = new Map<string, { count: number; size_kb: number }>();
for (const proc of procs) {
  const old = totals.get(proc.user) ?? { count: 0, size_kb: 0 };
  totals.set(proc.user, { count: old.count + 1, size_kb: old.size_kb + proc.size_kb });
}
const users: UserRow[] = [...totals.keys()]
  .sort((a, b) => totals.get(b)!.size_kb - totals.get(a)!.size_kb || byteCmp(a, b))
  .map((user) => ({ user, count: totals.get(user)!.count, size_kb: totals.get(user)!.size_kb }));

const largest: Largest[] = [...procs]
  .sort((a, b) => b.size_kb - a.size_kb || byteCmp(a.pid, b.pid))
  .slice(0, 3)
  .map((proc) => ({ pid: proc.pid, name: proc.name, size_kb: proc.size_kb }));

skipped.sort(byteCmp);
console.log(JSON.stringify({ skipped, users, largest }));
