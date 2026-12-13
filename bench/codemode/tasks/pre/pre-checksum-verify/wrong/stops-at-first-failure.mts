import { createHash } from "node:crypto";
import { readFileSync, statSync } from "node:fs";

const WELL_FORMED = /^([0-9a-fA-F]{64}) [ *](.+)$/;

type Entry = { digest: string; name: string };

let text: string;
try {
  text = readFileSync("/work/SHA256SUMS", "utf8");
} catch (error) {
  console.error(`cannot read /work/SHA256SUMS: ${error instanceof Error ? error.message : String(error)}`);
  process.exit(2);
}

const entries: Entry[] = [];
let bad = false;
const lines = text.split("\n");
if (lines[lines.length - 1] === "") lines.pop();
lines.forEach((line, index) => {
  if (line.trim() === "") return;
  const parts = WELL_FORMED.exec(line);
  if (parts === null) {
    console.error(`SHA256SUMS line ${index + 1}: not a checksum line`);
    bad = true;
  } else {
    entries.push({ digest: parts[1].toLowerCase(), name: parts[2] });
  }
});
if (bad) process.exit(2);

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
for (const entry of entries) {
  const path = `/work/${entry.name}`;
  let state: string;
  if (!isFile(path)) {
    missing += 1;
    state = "MISSING";
  } else if (createHash("sha256").update(readFileSync(path)).digest("hex") === entry.digest) {
    ok += 1;
    state = "OK";
  } else {
    failed += 1;
    state = "FAILED";
  }
  console.log(`${state} ${entry.name}`);
  if (state !== "OK") {
    console.log(`ok=${ok} failed=${failed} missing=${missing}`);
    process.exit(4);
  }
}
console.log(`ok=${ok} failed=${failed} missing=${missing}`);
process.exitCode = failed > 0 || missing > 0 ? 4 : 0;
