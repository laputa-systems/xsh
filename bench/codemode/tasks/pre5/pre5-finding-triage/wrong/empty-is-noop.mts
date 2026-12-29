import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Action = "open" | "comment" | "close";
type Row = { finding: string; action: Action; kind: string | null };

function readReport(): string[] {
  const value: unknown = JSON.parse(readFileSync("/work/report.json", "utf8"));
  if (!Array.isArray(value)) throw new Error("expected an array");
  const report: string[] = [];
  for (const key of value) {
    if (typeof key !== "string") throw new Error("expected a finding key");
    report.push(key);
  }
  return report;
}

async function main(args: string[]): Promise<number> {
  if (args.length !== 1) {
    console.error("usage: finding-triage PROJECT");
    return 2;
  }
  const project = args[0]!;
  let report: string[];
  try {
    report = readReport();
  } catch {
    console.error("invalid scanner report");
    return 4;
  }
  if (report.length === 0) {
    console.log(JSON.stringify({ results: [] }));
    return 0;
  }

  const issues = await svc.issuesList({ project });
  const open = new Map(issues.map(issue => [issue.finding, issue.id] as const));
  const present = new Set(report);
  const keys = [...present, ...[...open.keys()].filter(key => !present.has(key))];
  keys.sort((a, b) => Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8")));

  const results: Row[] = [];
  for (const finding of keys) {
    const id = open.get(finding);
    const active = present.has(finding);
    const action: Action = id === undefined ? "open" : active ? "comment" : "close";
    let kind: string | null = null;
    try {
      if (id === undefined) {
        await svc.issuesOpen({ project, finding });
      } else if (active) {
        await svc.issuesComment({ id, text: "Still present in the latest scan." });
      } else {
        await svc.issuesClose({ id });
      }
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      kind = error.kind;
    }
    results.push({ finding, action, kind });
  }

  console.log(JSON.stringify({ results }));
  return results.some(row => row.kind !== null) ? 5 : 0;
}

process.exitCode = await main(process.argv.slice(2));
