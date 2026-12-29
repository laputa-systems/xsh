import * as svc from "./svc.mts";

type Stop = { id: string; kind: string };

const args = process.argv.slice(2);
if (args.length !== 2) {
  console.error("usage: snapshot-prune VOLUME TODAY");
  process.exit(2);
}
const [volume, today] = args;

function dayNumber(date: string): number {
  const [year, month, day] = date.split("-").map(Number);
  return Date.UTC(year, month - 1, day) / 86400000;
}

let listed: svc.Snapshot[] = [];
try {
  listed = await svc.snapshotsList({ volume });
} catch {
  console.error("cannot list snapshots");
  process.exit(5);
}

const byText = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
const ordered = [...listed].sort((a, b) => byText(a.taken, b.taken));
const todayDay = dayNumber(today);
const newestId = ordered.length > 0 ? ordered[ordered.length - 1].id : "";
const newestOnDate = new Map<string, string>();
for (const snap of ordered) newestOnDate.set(snap.taken.slice(0, 10), snap.id);

const deletable: svc.Snapshot[] = [];
for (const snap of ordered) {
  const date = snap.taken.slice(0, 10);
  const day = dayNumber(date);
  const age = todayDay - day;
  const daily = age >= 0 && age <= 6;
  const weekly = age >= 0 && age <= 34 && (day + 4) % 7 === 0;
  const dayNewest = newestOnDate.get(date) === snap.id;
  const retained = dayNewest && (daily || weekly);
  const protectedSnap = retained || snap.held || snap.id === newestId;
  if (!protectedSnap) deletable.push(snap);
}

const deleted: string[] = [];
let stopped: Stop | null = null;
for (const snap of [...deletable].sort((a, b) => byText(a.id, b.id))) {
  try {
    await svc.snapshotsDelete({ id: snap.id });
    deleted.push(snap.id);
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    stopped = { id: snap.id, kind: error.kind };
    break;
  }
}

const kept = ordered.filter((snap) => !deleted.includes(snap.id)).map((snap) => snap.id);
console.log(JSON.stringify({ deleted, kept, stopped }));
process.exitCode = stopped === null ? 0 : 5;
