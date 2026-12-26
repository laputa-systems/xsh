import fs, { type Dirent } from "node:fs";
import { join } from "node:path";

type Row = { path: string; current: number; limit: number; pids: number };

function compare(a: string, b: string): number {
  return Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8"));
}

function token(dir: string, file: string): string {
  const text = fs.readFileSync(join(dir, file), "utf8");
  return text.endsWith("\n") ? text.slice(0, -1) : text;
}

function decimal(text: string): number {
  if (text === "" || /[^0-9]/.test(text)) throw new Error("invalid counter");
  return Number(text);
}

function main(args: string[]): number {
  if (args.length !== 1) {
    console.error("usage: cgroup-report DIR");
    return 2;
  }
  const root = args[0]!;
  let entries: Dirent[];
  try {
    entries = fs.readdirSync(root, { withFileTypes: true });
  } catch {
    console.error("cannot list root directory");
    return 2;
  }

  const near: Row[] = [];
  const skipped: string[] = [];
  function visit(dir: string, path: string, children: Dirent[]): void {
    try {
      const current = decimal(token(dir, "memory.current"));
      const max = token(dir, "memory.max");
      const limit = max === "max" ? null : decimal(max);
      const pids = decimal(token(dir, "pids.current"));
      if (limit !== null && 4 * current >= 3 * limit) {
        near.push({ path, current, limit, pids });
      }
    } catch {
      skipped.push(path);
    }
    children.sort((a, b) => compare(a.name, b.name));
    for (const child of children) {
      if (!child.isDirectory()) continue;
      const nextDir = join(dir, child.name);
      const nextPath = path === "." ? child.name : `${path}/${child.name}`;
      visit(nextDir, nextPath, fs.readdirSync(nextDir, { withFileTypes: true }));
    }
  }

  visit(root, ".", entries);
  near.sort((a, b) => compare(a.path, b.path));
  skipped.sort(compare);
  if (near.length === 0 && skipped.length === 0) return 0;
  console.log(JSON.stringify({ near, skipped }));
  if (skipped.length === 0) return 0;
  console.error(`skipped ${skipped.length} invalid group(s)`);
  return 4;
}

process.exitCode = main(process.argv.slice(2));
