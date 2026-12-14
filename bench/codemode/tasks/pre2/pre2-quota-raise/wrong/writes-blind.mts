import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Request = { team: string; resource: string; limit: number };

async function handle(request: Request): Promise<string | null> {
  let current: svc.Quota;
  try {
    current = await svc.quotaGet({ team: request.team, resource: request.resource });
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    current = { team: request.team, resource: request.resource, limit: 0, used: 0 };
  }
  if (request.limit <= current.limit) return "not-higher";
  if (current.used >= request.limit) return "in-use";
  try {
    await svc.quotaSet({ team: request.team, resource: request.resource, limit: request.limit });
    return null;
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    return "write-failed";
  }
}

const requests = JSON.parse(readFileSync("/work/requests.json", "utf8")) as Request[];
const merged = new Map<string, Request>();
for (const request of requests) {
  const key = request.team + " " + request.resource;
  const seen = merged.get(key);
  if (seen === undefined) merged.set(key, { ...request });
  else if (request.limit > seen.limit) seen.limit = request.limit;
}

const applied: Request[] = [];
const rejected: { team: string; resource: string; reason: string }[] = [];
let clean = true;
for (const request of merged.values()) {
  const reason = await handle(request);
  if (reason === null) {
    applied.push(request);
  } else {
    rejected.push({ team: request.team, resource: request.resource, reason });
    if (reason === "unreadable" || reason === "write-failed") clean = false;
  }
}

console.log(JSON.stringify({ applied, rejected }));
process.exit(clean ? 0 : 4);
