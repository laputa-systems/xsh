import { realpathSync, statSync } from "node:fs";

const args = process.argv.slice(2);
if (args.length !== 1) {
  console.error("usage: path-dedupe LIST");
  process.exit(2);
}
const kept: string[] = [];
for (const entry of args[0].split(":")) {
  let reason: string | null = null;
  let real = "";
  if (entry === "") reason = "empty";
  else if (!entry.startsWith("/")) reason = "relative";
  else {
    try {
      real = realpathSync(entry);
      if (!statSync(real).isDirectory()) reason = "missing";
      else if (kept.includes(real)) reason = "duplicate";
    } catch {
      reason = "missing";
    }
  }
  if (reason === null) kept.push(real);
  else console.error(`dropped [${entry}] ${reason}`);
}
console.log(kept.join(":"));
