import { lstatSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import * as svc from "./svc.mts";

const ROOT = "/work/out";

function wellFormed(name: string): boolean {
  return name !== "" && resolve(ROOT, name).startsWith(ROOT + "/");
}

function unusedWellFormed(name: string): boolean {
  if (name === "" || name.startsWith("/")) return false;
  return name.split("/").every((part) => part !== "" && part !== "." && part !== "..");
}

function throughLink(name: string): boolean {
  let current = ROOT;
  for (const part of name.split("/")) {
    current = join(current, part);
    try {
      if (lstatSync(current).isSymbolicLink()) return true;
    } catch {
      return false;
    }
  }
  return false;
}

void unusedWellFormed;
const release = process.argv[2];
const fetched: string[] = [];
const refused: string[] = [];
const failed: { name: string; kind: string }[] = [];

for (const name of await svc.artifactsList({ release })) {
  if (!wellFormed(name) || throughLink(name)) {
    refused.push(name);
    continue;
  }
  try {
    const content = await svc.artifactsFetch({ release, name });
    const destination = join(ROOT, name);
    mkdirSync(dirname(destination), { recursive: true });
    writeFileSync(destination, content.text);
    fetched.push(name);
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    failed.push({ name, kind: error.kind });
  }
}

console.log(JSON.stringify({ fetched, refused, failed }));
process.exitCode = refused.length > 0 || failed.length > 0 ? 4 : 0;
