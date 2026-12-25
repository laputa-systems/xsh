import { Buffer } from "node:buffer";
import * as svc from "./svc.mts";

type Status = "published" | "already-published" | "failed" | "blocked";
type Row = { name: string; version: string; status: Status; kind: string | null };

function planOrder(units: svc.ReleaseUnit[]): svc.ReleaseUnit[] {
  const pending = [...units].sort((a, b) =>
    Buffer.compare(Buffer.from(a.name, "utf8"), Buffer.from(b.name, "utf8"))
  );
  const placed = new Set<string>();
  const order: svc.ReleaseUnit[] = [];
  while (pending.length > 0) {
    const index = pending.findIndex((unit) => unit.deps.every((dep) => placed.has(dep)));
    if (index < 0) break;
    const unit = pending[index];
    pending.splice(index, 1);
    order.push(unit);
    placed.add(unit.name);
  }
  return order;
}

async function handle(unit: svc.ReleaseUnit, statuses: Map<string, Status>): Promise<Row> {
  const key = { name: unit.name, version: unit.version };
  if (unit.deps.some((dep) => statuses.get(dep) === "failed" || statuses.get(dep) === "blocked")) {
    return { ...key, status: "blocked", kind: null };
  }
  const presence = await svc.registryCheck(key);
  if (presence.published) {
    return { ...key, status: "already-published", kind: null };
  }
  try {
    await svc.registryPublish(key);
    return { ...key, status: "published", kind: null };
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    return { ...key, status: "failed", kind: error.kind };
  }
}

async function main(args: string[]): Promise<number> {
  if (args.length !== 1) {
    console.error("usage: package-publish WORKSPACE");
    return 2;
  }
  const units = await svc.workspaceManifest({ workspace: args[0] });
  const names = new Set(units.map((unit) => unit.name));
  if (units.some((unit) => unit.deps.some((dep) => !names.has(dep)))) {
    console.error("manifest contains an unknown dependency");
    return 4;
  }
  const order = planOrder(units);
  if (order.length !== units.length) {
    console.error("manifest contains a dependency cycle");
    return 4;
  }

  const statuses = new Map<string, Status>();
  const results: Row[] = [];
  for (const unit of order) {
    const row = await handle(unit, statuses);
    statuses.set(unit.name, row.status);
    results.push(row);
  }
  console.log(JSON.stringify({ results }));
  return results.some((row) => row.status === "failed") ? 5 : 0;
}

process.exitCode = await main(process.argv.slice(2));
