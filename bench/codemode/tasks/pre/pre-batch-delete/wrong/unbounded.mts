import * as svc from "./svc.mts";

const LIMIT = 3;
const args = process.argv.slice(2);
if (args.length !== 2 || !/^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$/.test(args[1])) {
  console.error("usage: purge COLLECTION CUTOFF (YYYY-MM-DD)");
  process.exit(2);
}
const [collection, cutoff] = args;

const ids: string[] = [];
for (const row of await svc.recordsList({ collection })) {
  if (row.created < cutoff && !row.hold && !ids.includes(row.id)) ids.push(row.id);
}

type Result = { id: string; kind: string | null };
const results: Result[] = new Array(ids.length);
let next = 0;
async function worker(): Promise<void> {
  while (next < ids.length) {
    const index = next++;
    const id = ids[index];
    try {
      await svc.recordsDelete({ collection, id });
      results[index] = { id, kind: null };
    } catch (error) {
      results[index] = { id, kind: error instanceof svc.ServiceError ? error.kind : "Failed" };
    }
  }
}
await Promise.all(Array.from({ length: Math.max(ids.length, LIMIT) }, worker));

const deleted: string[] = [];
let failed = 0;
for (const result of results) {
  if (result.kind === null) deleted.push(result.id);
  else {
    failed += 1;
    console.error(`purge: ${result.id}: ${result.kind}`);
  }
}
deleted.sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));
for (const id of deleted) console.log(id);
process.exitCode = failed > 0 ? 4 : 0;
