import { createHash } from "node:crypto";
import { readFileSync, statSync } from "node:fs";

const WELL_FORMED = /^([0-9a-fA-F]{64}) [ *](.+)$/;

let text: string;
try {
  text = readFileSync("/work/SHA256SUMS", "utf8");
} catch (error) {
  console.error(`cannot read /work/SHA256SUMS: ${error instanceof Error ? error.message : String(error)}`);
  process.exit(2);
}

function isFile(path: string): boolean {
  try {
    return statSync(path).isFile();
  } catch {
    return false;
  }
}

let ok = 0;
let failed = 0;
let missing = 0;
const lines = text.split("\n");
if (lines[lines.length - 1] === "") lines.pop();
for (const [index, line] of lines.entries()) {
  if (line.trim() === "") continue;
  const parts = WELL_FORMED.exec(line);
  if (parts === null) {
    console.error(`SHA256SUMS line ${index + 1}: not a checksum line`);
    process.exit(2);
  }
  const name = parts[2];
  const path = `/work/${name}`;
  let state: string;
  if (!isFile(path)) {
    missing += 1;
    state = "MISSING";
  } else if (createHash("sha256").update(readFileSync(path)).digest("hex") === parts[1].toLowerCase()) {
    ok += 1;
    state = "OK";
  } else {
    failed += 1;
    state = "FAILED";
  }
  console.log(`${state} ${name}`);
}
console.log(`ok=${ok} failed=${failed} missing=${missing}`);
process.exitCode = failed > 0 || missing > 0 ? 4 : 0;
