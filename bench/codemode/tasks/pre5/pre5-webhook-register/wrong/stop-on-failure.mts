import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Hook = { name: string; url: string };
type Row = {
  name: string;
  id: string | null;
  stage: "create" | "lookup" | null;
  kind: string | null;
};

function success(name: string, id: string): Row {
  return { name, id, stage: null, kind: null };
}

function failure(name: string, stage: "create" | "lookup", error: unknown): Row {
  if (!(error instanceof svc.ServiceError)) throw error;
  return { name, id: null, stage, kind: error.kind };
}

async function create(hook: Hook): Promise<Row> {
  try {
    return success(hook.name, (await svc.webhooksCreate(hook)).id);
  } catch (error) {
    return failure(hook.name, "create", error);
  }
}

async function register(hook: Hook): Promise<Row> {
  const first = await create(hook);
  if (first.kind !== "Timeout") return first;

  try {
    const found = await svc.webhooksLookup({ name: hook.name });
    return success(hook.name, found.id);
  } catch (error) {
    const missing = failure(hook.name, "lookup", error);
    if (missing.kind !== "NotFound") return missing;
  }

  return create(hook);
}

async function main(args: string[]): Promise<number> {
  if (args.length !== 1) {
    console.error("usage: webhook-register FILE");
    return 2;
  }

  const lines = readFileSync(args[0], "utf8").split("\n");
  if (lines[lines.length - 1] === "") lines.pop();
  const hooks: Hook[] = [];
  for (const line of lines) {
    const fields = line.split("\t");
    if (fields.length !== 2) {
      console.error("expected one tab per record");
      return 4;
    }
    hooks.push({ name: fields[0], url: fields[1] });
  }

  hooks.sort((a, b) => Buffer.compare(Buffer.from(a.name), Buffer.from(b.name)));
  const results: Row[] = [];
  for (const hook of hooks) {
    const row = await register(hook);
    results.push(row);
    if (row.id === null) break;
  }
  console.log(JSON.stringify({ results }));
  return results.some((row) => row.id === null) ? 5 : 0;
}

process.exitCode = await main(process.argv.slice(2));
