import { statSync } from "node:fs";

function normalize(text: string): string {
  const parts: string[] = [];
  for (const part of text.split("/")) {
    if (part === "" || part === ".") continue;
    if (part === "..") parts.pop();
    else parts.push(part);
  }
  return "/" + parts.join("/");
}

function isDirectory(path: string): boolean {
  try {
    return statSync(path).isDirectory();
  } catch {
    return false;
  }
}

const args = process.argv.slice(2);
if (args.length !== 1) {
  console.error("usage: path-dedupe LIST");
  process.exit(2);
}

const kept: string[] = [];
for (const entry of args[0].split(":")) {
  let reason: string | null = null;
  let normal = "";
  if (entry === "") reason = "empty";
  else if (!entry.startsWith("/")) reason = "relative";
  else {
    normal = normalize(entry);
    if (!isDirectory(normal)) reason = "missing";
    else if (kept.includes(normal)) reason = "duplicate";
  }
  if (reason === null) kept.push(normal);
  else console.error(`dropped [${entry}] ${reason}`);
}
console.log(kept.join(":"));
