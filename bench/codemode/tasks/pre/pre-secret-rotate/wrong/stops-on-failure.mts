import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import * as svc from "./svc.mts";

const VALID = /^[a-z][a-z0-9_-]{0,31}$/;
const list = "/work/secrets.txt";
const file = "/work/versions.json";

if (!existsSync(list)) {
  console.error("/work/secrets.txt does not exist");
  process.exit(2);
}

const seen = new Set<string>();
const rotated: Record<string, number> = {};
let failures = 0;

for (const line of readFileSync(list, "utf8").split("\n")) {
  const name = line.trim();
  if (name === "" || name.startsWith("#") || seen.has(name)) continue;
  seen.add(name);
  if (!VALID.test(name)) {
    console.log(`failed ${name} InvalidName`);
    failures += 1;
    continue;
  }
  try {
    const rotation = await svc.secretsRotate({ name });
    rotated[name] = rotation.version;
    console.log(`rotated ${name} ${rotation.version}`);
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    console.log(`failed ${name} ${error.kind}`);
    failures += 1;
    break;
  }
}

if (Object.keys(rotated).length > 0) {
  const old: Record<string, number> = existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : {};
  const temporary = `${file}.tmp-${process.pid}`;
  writeFileSync(temporary, JSON.stringify({ ...old, ...rotated }));
  renameSync(temporary, file);
}

process.exitCode = failures === 0 ? 0 : 4;
