import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import * as svc from "./svc.mts";

type State = { last_seq: number; counts: Record<string, number>; suppressed: string[] };

const file = "/work/state.json";
const state: State = existsSync(file)
  ? (JSON.parse(readFileSync(file, "utf8")) as State)
  : { last_seq: 0, counts: {}, suppressed: [] };

const counts: Record<string, number> = { ...state.counts };
let after = state.last_seq;
let events = 0;
let more = true;
while (more) {
  let page: { events: { seq: number; address: string; kind: string }[]; more: boolean };
  try {
    page = await svc.bouncesPage({ after });
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    console.error(error.kind);
    process.exit(5);
  }
  for (const event of page.events) {
    events += 1;
    after = event.seq;
    if (event.kind === "hard") {
      const address = event.address.toLowerCase();
      counts[address] = (counts[address] ?? 0) + 1;
      if (counts[address] === 3 && !state.suppressed.includes(address)) {
        try {
          await svc.suppressionsAdd({ address });
          state.suppressed.push(address);
        } catch (error) {
          if (!(error instanceof svc.ServiceError)) throw error;
        }
      }
    }
  }
  more = page.more;
}

const suppressed = [...state.suppressed];
let added = 0;
let failed = 0;
for (const address of Object.keys(counts).sort()) {
  if (counts[address] >= 3 && !state.suppressed.includes(address)) {
    try {
      await svc.suppressionsAdd({ address });
      suppressed.push(address);
      added += 1;
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      failed += 1;
    }
  }
}

const next: State = { last_seq: after, counts, suppressed: suppressed.sort() };
const temporary = file + ".tmp-" + process.pid;
writeFileSync(temporary, JSON.stringify(next));
renameSync(temporary, file);
console.log("events=" + events + " suppressed=" + added + " failed=" + failed);
process.exit(failed === 0 ? 0 : 4);
