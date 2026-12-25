import { readFileSync, renameSync, writeFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Backup = { database: string; backup: string; created: number; complete: boolean };
type Row = { database: string; backup: string | null; outcome: string; kind: string | null };

function isBackup(value: unknown): value is Backup {
  if (value === null || typeof value !== "object" || Array.isArray(value)) return false;
  const r = value as Record<string, unknown>;
  return typeof r.database === "string" && typeof r.backup === "string" &&
    typeof r.created === "number" && Number.isSafeInteger(r.created) &&
    r.created >= 0 && typeof r.complete === "boolean";
}

function load(): Backup[] {
  try {
    const text = new TextDecoder("utf-8", { fatal: true }).decode(readFileSync("/work/catalog.json"));
    const value: unknown = JSON.parse(text);
    if (Array.isArray(value) && value.every(isBackup)) return value;
  } catch {
    // Unreadable or malformed catalog.
  }
  console.error("Invalid backup catalog");
  process.exit(4);
}

function compare(a: string, b: string): number {
  return Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8"));
}

async function drill(database: string, chosen: Backup): Promise<Row> {
  const backup = chosen.backup;
  let stage = "start-error";
  try {
    const { job } = await svc.restoreStart({ database, backup });
    stage = "poll-error";
    for (let attempt = 0; attempt < 3; attempt++) {
      const { state } = await svc.restorePoll({ job });
      if (state === "passed") return { database, backup, outcome: "passed", kind: null };
    }
    return { database, backup, outcome: "budget-exhausted", kind: null };
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    return { database, backup, outcome: stage, kind: error.kind };
  }
}

if (process.argv.length !== 2) {
  console.error("Usage: restore-drill (no arguments)");
  process.exit(2);
}

const choices = new Map<string, Backup | null>();
for (const candidate of load()) {
  const { database, backup, created, complete } = candidate;
  if (!choices.has(database)) choices.set(database, null);
  if (!complete) continue;
  const previous = choices.get(database);
  if (!previous || created > previous.created ||
      (created === previous.created && compare(backup, previous.backup) < 0)) {
    choices.set(database, candidate);
  }
}

const results: Row[] = [];
for (const database of [...choices.keys()].sort(compare)) {
  const chosen = choices.get(database);
  const row = chosen ? await drill(database, chosen) :
    { database, backup: null, outcome: "no-backup", kind: null };
  results.push(row);
  if (row.outcome === "start-error" || row.outcome === "poll-error") break;
}
const temp = "/work/.restore-report.tmp";
writeFileSync(temp, JSON.stringify({ results }) + "\n", { flag: "wx" });
renameSync(temp, "/work/restore-report.json");
process.exitCode = results.every(row => row.outcome === "passed") ? 0 : 5;
