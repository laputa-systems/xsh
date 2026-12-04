import { readdirSync } from "node:fs";
import { join } from "node:path";

const root = join(process.argv[2], "tree");
const entries = [];
function visit(directory, relative) {
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    const path = relative ? `${relative}/${entry.name}` : entry.name;
    const kind = entry.isSymbolicLink() ? "link" : entry.isDirectory() ? "dir" : "file";
    entries.push([path, kind]);
    if (kind === "dir") visit(join(directory, entry.name), path);
  }
}
visit(root, "");
entries.sort((left, right) => left[0] < right[0] ? -1 : left[0] > right[0] ? 1 : 0);
process.stdout.write(entries.map(([path, kind]) => `${path}\t${kind}\n`).join(""));
