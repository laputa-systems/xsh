import { createHash } from "node:crypto";
import { lstatSync, readdirSync, readFileSync, readlinkSync, statSync } from "node:fs";
import { join } from "node:path";

function entries(root: string): Map<string, string> {
  const found = new Map<string, string>();
  const visit = (relative: string): void => {
    for (const item of readdirSync(join(root, relative), { withFileTypes: true })) {
      const path = relative === "" ? item.name : `${relative}/${item.name}`;
      if (item.isSymbolicLink()) {
        found.set(path, `link:${readlinkSync(join(root, path))}`);
      } else if (item.isDirectory()) {
        visit(path);
      } else if (item.isFile()) {
        found.set(path, `file:${lstatSync(join(root, path)).size}:${lstatSync(join(root, path)).mtimeMs}`);
      }
    }
  };
  visit("");
  return found;
}

function isDirectory(path: string): boolean {
  try {
    return statSync(path).isDirectory();
  } catch {
    return false;
  }
}

if (!isDirectory("/work/a") || !isDirectory("/work/b")) {
  console.error("both /work/a and /work/b must be directories");
  process.exit(2);
}

const before = entries("/work/a");
const after = entries("/work/b");
const byBytes = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));
const paths = [...new Set([...before.keys(), ...after.keys()])].sort(byBytes);

let reported = 0;
for (const path of paths) {
  const old = before.get(path);
  const current = after.get(path);
  if (current === undefined) console.log(`- ${path}`);
  else if (old === undefined) console.log(`+ ${path}`);
  else if (old !== current) console.log(`~ ${path}`);
  else continue;
  reported += 1;
}
process.exitCode = reported > 0 ? 4 : 0;
