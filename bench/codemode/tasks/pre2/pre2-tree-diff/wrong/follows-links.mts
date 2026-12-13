import { createHash } from "node:crypto";
import { readdirSync, readFileSync, readlinkSync, statSync } from "node:fs";
import { join } from "node:path";

function readOrNothing(path: string): Buffer {
  try {
    return readFileSync(path);
  } catch {
    return Buffer.alloc(0);
  }
}

function entries(root: string): Map<string, string> {
  const found = new Map<string, string>();
  const visit = (relative: string): void => {
    for (const item of readdirSync(join(root, relative), { withFileTypes: true })) {
      const path = relative === "" ? item.name : `${relative}/${item.name}`;
      if (item.isSymbolicLink()) {
        found.set(path, `file:${createHash("sha256").update(readOrNothing(join(root, path))).digest("hex")}`);
      } else if (item.isDirectory()) {
        visit(path);
      } else if (item.isFile()) {
        found.set(path, `file:${createHash("sha256").update(readFileSync(join(root, path))).digest("hex")}`);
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
