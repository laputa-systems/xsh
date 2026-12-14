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

const args = process.argv.slice(2);
if (args.length !== 1) {
  console.error("usage: path-dedupe LIST");
  process.exit(2);
}
const entries = args[0].split(":");
const normals = entries.map((e) => (e.startsWith("/") ? normalize(e) : ""));
const kept: string[] = [];
entries.forEach((entry, i) => {
  let reason: string | null = null;
  if (entry === "") reason = "empty";
  else if (!entry.startsWith("/")) reason = "relative";
  else {
    let dir = false;
    try {
      dir = statSync(normals[i]).isDirectory();
    } catch {}
    if (!dir) reason = "missing";
    else if (normals.indexOf(normals[i], i + 1) >= 0) reason = "duplicate";
  }
  if (reason === null) kept.push(normals[i]);
  else console.error(`dropped [${entry}] ${reason}`);
});
console.log(kept.join(":"));
