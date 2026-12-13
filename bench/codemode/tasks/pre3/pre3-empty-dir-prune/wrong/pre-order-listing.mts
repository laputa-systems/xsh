import { readdirSync, rmdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";

function usage(message: string): never {
  console.error("prune: " + message + "\nusage: prune [--dry-run] ROOT");
  process.exit(2);
}

let parsed;
try {
  parsed = parseArgs({ args: process.argv.slice(2), options: { "dry-run": { type: "boolean" } }, allowPositionals: true });
} catch (error) {
  usage(error instanceof Error ? error.message : String(error));
}
if (parsed.positionals.length !== 1) usage("expected exactly one ROOT");
const root = parsed.positionals[0];
const dryRun = parsed.values["dry-run"] === true;
let isDirectory = false;
try {
  isDirectory = statSync(root).isDirectory();
} catch {
  isDirectory = false;
}
if (!isDirectory) usage(root + " is not a directory");

const lines: string[] = [];
const byte = (a: string, b: string): number => (a < b ? -1 : a > b ? 1 : 0);

// Returns true when the directory is (or would be) removed.
function visit(path: string, relative: string, shielded: boolean): boolean {
  const entries = readdirSync(path, { withFileTypes: true }).sort((a, b) => byte(a.name, b.name));
  const shield = shielded || entries.some((e) => e.name === ".keep" && e.isFile());
  let remaining = 0;
  for (const entry of entries) {
    if (entry.isDirectory() && visit(join(path, entry.name), relative + "/" + entry.name, shield)) continue;
    remaining += 1;
  }
  if (remaining > 0 || shield) return false;
  if (!dryRun) rmdirSync(path);
  lines.push((dryRun ? "would remove " : "removed ") + relative);
  return true;
}

for (const entry of readdirSync(root, { withFileTypes: true }).sort((a, b) => byte(a.name, b.name))) {
  if (entry.isDirectory()) visit(join(root, entry.name), entry.name, false);
}
for (const line of lines.sort(byte)) console.log(line);
