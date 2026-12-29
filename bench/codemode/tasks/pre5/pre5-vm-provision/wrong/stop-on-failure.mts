import { Buffer } from "node:buffer";
import * as svc from "./svc.mts";

type Stage = "network" | "disk" | "machine";
type Undo = { kind: "network" | "disk"; id: string };
type Row = { host: string; machine: string } | { host: string; stage: Stage; kind: string };

async function provision(host: string): Promise<Row> {
  const undo: Undo[] = [];
  let stage: Stage = "network";
  try {
    const network = await svc.networksCreate({ host });
    undo.push({ kind: "network", id: network.id });

    stage = "disk";
    const disk = await svc.disksCreate({ host });
    undo.push({ kind: "disk", id: disk.id });

    stage = "machine";
    const machine = await svc.machinesCreate({ host, network: network.id, disk: disk.id });
    return { host, machine: machine.id };
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    for (const item of undo.reverse()) await svc.resourcesRemove(item);
    return { host, stage, kind: error.kind };
  }
}

async function main(hosts: string[]): Promise<void> {
  if (hosts.includes("") || new Set(hosts).size !== hosts.length) {
    console.error("host labels must be nonempty and distinct");
    process.exitCode = 2;
    return;
  }

  hosts.sort((a, b) => Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8")));
  const results: Row[] = [];
  for (const host of hosts) {
    const row = await provision(host);
    results.push(row);
    if ("stage" in row) break;
  }
  console.log(JSON.stringify({ results }));
  process.exitCode = results.some((row) => "stage" in row) ? 5 : 0;
}

await main(process.argv.slice(2));
