import { readFileSync, statSync, writeFileSync } from "node:fs";

const seen = new Set<string>();
const kept: string[] = [];
writeFileSync("/work/out.txt", "");
for (const path of process.argv.slice(2)) {
  let isFile = false;
  try {
    isFile = statSync(path).isFile();
  } catch {
    isFile = false;
  }
  if (!isFile) {
    console.error(`dedupe-lines: not a regular file: ${path}`);
    process.exit(2);
  }
  for (const raw of readFileSync(path, "utf8").split("\n")) {
    const line = raw.replace(/[ \t\r]+$/, "");
    if (line === "" || seen.has(line)) continue;
    seen.add(line);
    kept.push(line);
  }
}
writeFileSync("/work/out.txt", kept.map((line) => line + "\n").join(""));
console.log(kept.length);
