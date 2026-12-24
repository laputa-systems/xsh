import * as svc from "./svc.mts";

type Row = { account: string; outcome: string; stage: string | null; kind: string | null };

function failure(account: string, stage: string, error: unknown): Row {
  if (!(error instanceof svc.ServiceError)) throw error;
  return { account, outcome: "failed", stage, kind: error.kind };
}

async function rotate(account: svc.Account): Promise<Row> {
  let created: svc.Key;
  try {
    created = await svc.keysCreate({ account: account.name });
  } catch (error) {
    return failure(account.name, "create", error);
  }
  try {
    await svc.keysStore({ account: account.name, key: created.id, secret: created.secret });
  } catch (error) {
    return failure(account.name, "store", error);
  }
  try {
    await svc.keysVerify({ account: account.name, key: created.id });
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    await svc.keysRevoke({ account: account.name, key: account.current });
    return { account: account.name, outcome: "failed", stage: "verify", kind: error.kind };
  }
  try {
    await svc.keysRevoke({ account: account.name, key: account.current });
  } catch (error) {
    return failure(account.name, "revoke", error);
  }
  return { account: account.name, outcome: "rotated", stage: null, kind: null };
}

const accounts = await svc.accountsList({ group: process.argv[2] });
const sorted = [...accounts].sort((a, b) =>
  Buffer.compare(Buffer.from(a.name, "utf8"), Buffer.from(b.name, "utf8"))
);
const results: Row[] = [];
for (const account of sorted) results.push(await rotate(account));
console.log(JSON.stringify({ results }));
process.exitCode = results.some((row) => row.outcome === "failed") ? 5 : 0;
