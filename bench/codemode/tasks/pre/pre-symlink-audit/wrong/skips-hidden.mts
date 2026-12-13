import { readdirSync, realpathSync } from "node:fs";
import { join } from "node:path";

const root = "/work/root";
type Finding = { path: string; problem: string };
const findings: Finding[] = [];

function walk(directory: string, prefix: string): void {
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    if (entry.name.startsWith(".")) continue;
    const path = join(directory, entry.name);
    const relative = prefix === "" ? entry.name : `${prefix}/${entry.name}`;
    if (entry.isSymbolicLink()) {
      let target: string;
      try {
        target = realpathSync(path);
      } catch {
        findings.push({ path: relative, problem: "missing" });
        continue;
      }
      if (target !== root && !target.startsWith(root + "/")) findings.push({ path: relative, problem: "outside" });
    } else if (entry.isDirectory()) {
      walk(path, relative);
    }
  }
}

walk(root, "");
findings.sort((a, b) => Buffer.compare(Buffer.from(a.path), Buffer.from(b.path)));
for (const finding of findings) console.log(JSON.stringify(finding));
process.exitCode = findings.length > 0 ? 4 : 0;
