import * as svc from "./svc.mts";

const args = process.argv.slice(2);
if (args.length === 0) {
  console.error("usage: incident-timeline SOURCE...");
  process.exit(2);
}

const byText = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
const sources = [...args].sort(byText);
const seen = new Set<string>();
const kept: svc.Event[] = [];
const unavailable: string[] = [];
let duplicates = 0;

for (const source of sources) {
  let offset = 0;
  for (;;) {
    let page: svc.Event[] = [];
    try {
      page = await svc.eventsPage({ source, offset, limit: 3 });
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      unavailable.push(source);
      break;
    }
    for (const event of page) {
      if (seen.has(event.id)) {
        duplicates += 1;
      } else {
        seen.add(event.id);
        kept.push(event);
      }
    }
    if (page.length <= 3) break;
    offset += 3;
  }
}

kept.sort((a, b) => byText(`${a.at} ${a.id}`, `${b.at} ${b.id}`));
console.log(JSON.stringify({ events: kept, unavailable, duplicates }));
process.exitCode = unavailable.length > 0 ? 4 : 0;
