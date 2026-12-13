import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Change = { op: "remove" | "add"; repo: string; label: string };
type Failure = { repo: string; op: string; label: string; kind: string };

const byBytes = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));
const kindOf = (error: unknown): string => (error instanceof svc.ServiceError ? error.kind : "Failed");

function readWanted(): Record<string, string[]> | null {
  let data: unknown;
  try {
    data = JSON.parse(readFileSync("/work/labels.json", "utf8"));
  } catch {
    return null;
  }
  if (typeof data !== "object" || data === null || Array.isArray(data)) return null;
  for (const value of Object.values(data)) {
    if (!Array.isArray(value) || value.some((label) => typeof label !== "string")) return null;
  }
  return data as Record<string, string[]>;
}

const wanted = readWanted();
if (wanted === null) {
  console.error("labels.json must be an object whose values are arrays of strings");
  process.exit(2);
}

const listed = new Map<string, svc.Repo>();
let after: string | null = null;
for (let read = 0; read < 20; read++) {
  let page: svc.Page;
  try {
    page = await svc.reposPage({ after });
  } catch (error) {
    console.error(kindOf(error));
    process.exit(5);
  }
  for (const repo of page.repos) listed.set(repo.name, repo);
  if (!page.more) break;
  after = page.repos[page.repos.length - 1].name;
}

const removes: Change[] = [];
const adds: Change[] = [];
const archived: string[] = [];
const missing: string[] = [];
for (const name of Object.keys(wanted).sort(byBytes)) {
  const repo = listed.get(name);
  if (repo === undefined) {
    missing.push(name);
  } else if (repo.archived) {
    archived.push(name);
  } else {
    const want = new Set(wanted[name]);
    const have = new Set(repo.labels);
    for (const label of [...have].sort(byBytes)) if (!want.has(label)) removes.push({ op: "remove", repo: name, label });
    for (const label of [...want].sort(byBytes)) if (!have.has(label)) adds.push({ op: "add", repo: name, label });
  }
}

let removed = 0;
let added = 0;
let retried = 0;
const failed: Failure[] = [];
for (const change of [...removes, ...adds]) {
  const write = () =>
    change.op === "remove"
      ? svc.labelsRemove({ repo: change.repo, label: change.label })
      : svc.labelsAdd({ repo: change.repo, label: change.label });
  try {
    try {
      await write();
    } catch (error) {
      if (kindOf(error) !== "RateLimited") throw error;
      retried += 1;
      try {
        await write();
      } catch (second) {
        if (kindOf(second) !== "RateLimited") throw second;
        retried += 1;
        await write();
      }
    }
    if (change.op === "remove") removed += 1;
    else added += 1;
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    failed.push({ repo: change.repo, op: change.op, label: change.label, kind: error.kind });
  }
}

console.log(JSON.stringify({ removed, added, retried, archived, missing, failed }));
process.exitCode = failed.length > 0 ? 4 : 0;
