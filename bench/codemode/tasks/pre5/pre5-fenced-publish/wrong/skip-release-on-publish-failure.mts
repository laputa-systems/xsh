import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Stage = "take" | "renew" | "publish";
type Failure = { stage: Stage; kind: string };
type Report = { published: string[]; failure: Failure | null };

function readRecords(): string[] {
  const parsed: unknown = JSON.parse(readFileSync("/work/records.json", "utf8"));
  if (!Array.isArray(parsed) || !parsed.every((record) => typeof record === "string")) {
    throw new Error("expected an array of strings");
  }
  return parsed;
}

async function publish(name: string, records: string[]): Promise<Report> {
  const published: string[] = [];
  if (records.length === 0) return { published, failure: null };

  let stage: Stage = "take";
  let failure: Failure | null = null;
  let held: { name: string; token: number } | undefined;
  try {
    const { token } = await svc.locksTake({ name });
    held = { name, token };
    for (const [index, record] of records.entries()) {
      if (index > 0 && index % 2 === 0) {
        stage = "renew";
        await svc.locksRenew(held);
      }
      stage = "publish";
      await svc.recordsPublish({ ...held, record });
      published.push(record);
    }
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    failure = { stage, kind: error.kind };
  } finally {
    if (held !== undefined && failure?.stage !== "publish") await svc.locksRelease(held);
  }
  return { published, failure };
}

async function main(): Promise<void> {
  const [name, ...extra] = process.argv.slice(2);
  if (name === undefined || extra.length !== 0) {
    console.error("usage: fenced-publish LOCK");
    process.exitCode = 2;
    return;
  }

  let records: string[];
  try {
    records = readRecords();
  } catch {
    console.error("records.json must be a JSON array of strings");
    process.exitCode = 2;
    return;
  }

  records.sort((a, b) => Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8")));
  const report = await publish(name, records);
  console.log(JSON.stringify(report));
  process.exitCode = report.failure === null ? 0 : 5;
}

await main();
