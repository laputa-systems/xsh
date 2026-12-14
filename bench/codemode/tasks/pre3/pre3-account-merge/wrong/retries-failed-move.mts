import * as svc from "./svc.mts";

const workspace = process.argv[2];
const accounts = await svc.accountsList({ workspace });
const groups = new Map<string, svc.Account[]>();
for (const account of accounts) {
  const key = account.email.trim().toLowerCase();
  groups.set(key, [...(groups.get(key) ?? []), account]);
}

const byText = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
const merged: { keep: string; removed: string; moved: number }[] = [];
let stopped: { account: string; kind: string } | null = null;

async function settle(keep: string, duplicate: string): Promise<void> {
  const items = await svc.itemsList({ account: duplicate });
  for (const item of items) {
    try {
      await svc.itemsMove({ item: item.id, to: keep });
    } catch {
      await svc.itemsMove({ item: item.id, to: keep });
    }
  }
  await svc.accountsDelete({ id: duplicate });
  merged.push({ keep, removed: duplicate, moved: items.length });
}

search: for (const key of [...groups.keys()].sort(byText)) {
  const group = [...groups.get(key)!].sort((a, b) => byText(a.created, b.created));
  for (const duplicate of group.slice(1)) {
    try {
      await settle(group[0].id, duplicate.id);
    } catch (error) {
      stopped = { account: duplicate.id, kind: error instanceof svc.ServiceError ? error.kind : "Failed" };
      break search;
    }
  }
}

console.log(JSON.stringify({ merged, stopped }));
process.exitCode = stopped === null ? 0 : 5;
