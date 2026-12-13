import { readdirSync, renameSync } from "node:fs";
import { join } from "node:path";

type Rename = { old: string; next: string };

const lowerAscii = (text: string): string => text.replace(/[A-Z]/g, (c) => c.toLowerCase());

function normalize(name: string): string {
  const dot = name.lastIndexOf(".");
  const hasExtension = dot > 0 && dot < name.length - 1;
  const stem = hasExtension ? name.slice(0, dot) : name;
  const extension = hasExtension ? name.slice(dot) : "";
  const core = lowerAscii(stem).replace(/[ _-]+/g, "-").replace(/^-+|-+$/g, "");
  return core === "" ? name : core + lowerAscii(extension);
}

const inbox = "/work/inbox";
const entries = readdirSync(inbox, { withFileTypes: true });
const taken = new Set(entries.map((entry) => entry.name));
const renames: Rename[] = [];
const files = entries.filter((entry) => entry.isFile()).map((entry) => entry.name);
files.sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));
for (const old of files) {
  const next = normalize(old);
  if (next !== old) renames.push({ old, next });
}

let refused = false;
const targets = new Set<string>();
for (const rename of renames) {
  if (taken.has(rename.next) || targets.has(rename.next)) {
    console.error("cannot rename " + rename.old + ": " + rename.next + " would clash");
    refused = true;
  }
  targets.add(rename.next);
}
if (refused) process.exit(2);

renames.sort((a, b) => Buffer.compare(Buffer.from(a.next), Buffer.from(b.next)));
for (const rename of renames) {
  renameSync(join(inbox, rename.old), join(inbox, rename.next));
  console.log(rename.old + " -> " + rename.next);
}
