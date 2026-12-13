import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import * as svc from "./svc.mts";

const RETRYABLE = ["Timeout", "Unavailable", "RateLimited"];

function stop(error: unknown): never {
  if (!(error instanceof svc.ServiceError)) throw error;
  console.error(error.kind);
  process.exit(5);
}

const chunk = Number(process.argv[2]);
const bytes = readFileSync("/work/payload.txt");
const text = bytes.toString("latin1");
const size = bytes.length;

const session = await svc.uploadsOpen({ name: "payload.txt", size }).catch(stop);

let committed = 0;
let failures = 0;
while (committed < size) {
  const data = text.slice(committed, committed + chunk);
  try {
    committed = (await svc.uploadsAppend({ id: session.id, offset: committed, data })).committed;
    failures = 0;
  } catch (error) {
    failures += 1;
    if (!(error instanceof svc.ServiceError) || !RETRYABLE.includes(error.kind) || failures === 3) stop(error);
    await svc.uploadsStatus({ id: session.id }).catch(stop);
    committed += data.length;
  }
}

const done = await svc.uploadsFinish({ id: session.id }).catch(stop);
const digest = createHash("sha256").update(bytes).digest("hex");
if (done.size !== size || done.sha256 !== digest) {
  console.error("checksum mismatch");
  process.exit(4);
}
console.log("uploaded " + size + " " + digest);
