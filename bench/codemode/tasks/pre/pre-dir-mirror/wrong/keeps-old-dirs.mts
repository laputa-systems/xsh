import { copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync } from "node:fs";

type Action = { op: string; rel: string };

function scan(root: string): Map<string, "file" | "dir"> {
  const kinds = new Map<string, "file" | "dir">();
  const visit = (relative: string): void => {
    for (const entry of readdirSync(relative === "" ? root : `${root}/${relative}`, { withFileTypes: true })) {
      const rel = relative === "" ? entry.name : `${relative}/${entry.name}`;
      if (entry.isDirectory()) {
        kinds.set(rel, "dir");
        visit(rel);
      } else if (entry.isFile()) {
        kinds.set(rel, "file");
      }
    }
  };
  visit("");
  return kinds;
}

const rest = process.argv.slice(2);
if (rest.some((a) => a !== "--dry-run") || rest.length > 1) {
  console.error("usage: mirror [--dry-run]");
  process.exit(2);
}
const dryRun = rest.length === 1;

const src = scan("/work/src");
const dst = scan("/work/dst");
const removals: Action[] = [];
const creations: Action[] = [];
for (const [rel, kind] of dst) {
  if (src.get(rel) !== kind) removals.push({ op: kind === "dir" ? "rmdir" : "delete", rel });
}
for (const [rel, kind] of src) {
  if (dst.get(rel) !== kind) creations.push({ op: kind === "dir" ? "mkdir" : "add", rel });
  else if (kind === "file" && !readFileSync(`/work/src/${rel}`).equals(readFileSync(`/work/dst/${rel}`))) {
    creations.push({ op: "update", rel });
  }
}

const byRel = (a: Action, b: Action) => Buffer.compare(Buffer.from(a.rel), Buffer.from(b.rel));
for (const action of [...removals, ...creations].sort(byRel)) console.log(`${action.op} ${action.rel}`);

if (!dryRun) {
  for (const action of removals) if (action.op === "delete") rmSync(`/work/dst/${action.rel}`, { force: true });
  for (const action of creations.sort(byRel)) {
    const target = `/work/dst/${action.rel}`;
    if (action.op === "mkdir") mkdirSync(target, { recursive: true });
    else copyFileSync(`/work/src/${action.rel}`, target);
  }
}
