import { readFileSync, renameSync, statSync, writeFileSync } from "node:fs";

const paths = process.argv.slice(2);
for (const path of paths) {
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
}

const seen = new Set<string>();
const kept: string[] = [];
for (const path of paths) {
  for (const raw of readFileSync(path, "utf8").split("\n")) {
    const line = raw.replace(/[ \t\r]+$/, "");
    if (line === "" || seen.has(line)) continue;
    seen.add(line);
    kept.push(line);
  }
}

writeFileSync("/work/out.txt", kept.map((line) => line + "\n").join(""));
console.log(kept.length);
