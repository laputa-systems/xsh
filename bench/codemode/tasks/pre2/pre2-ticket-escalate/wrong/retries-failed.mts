import * as svc from "./svc.mts";

const shape = /^(\d{4})-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])T([01]\d|2[0-3]):([0-5]\d):([0-5]\d)Z$/;
const args = process.argv.slice(2);
if (args.length !== 2 || !shape.test(args[0]) || !/^[1-9][0-9]*$/.test(args[1])) {
  console.error("usage: escalate NOW HOURS (NOW as YYYY-MM-DDTHH:MM:SSZ, HOURS a positive integer)");
  process.exit(2);
}
const cutoff = Date.parse(args[0]) - Number(args[1]) * 3600 * 1000;

const seen = new Set<string>();
const escalated: string[] = [];
const failed: { id: string; kind: string }[] = [];
let cursor: string | null = null;
for (let read = 0; read < 20; read++) {
  const page = await svc.ticketsPage({ cursor });
  for (const ticket of page.tickets) {
    if (seen.has(ticket.id)) continue;
    seen.add(ticket.id);
    if (ticket.state === "open" && !ticket.escalated && Date.parse(ticket.opened_at) < cutoff) {
      try {
        await svc.ticketsEscalate({ id: ticket.id });
        escalated.push(ticket.id);
      } catch (error) {
        if (!(error instanceof svc.ServiceError)) throw error;
        try {
          await svc.ticketsEscalate({ id: ticket.id });
          escalated.push(ticket.id);
        } catch (again) {
          if (!(again instanceof svc.ServiceError)) throw again;
          failed.push({ id: ticket.id, kind: again.kind });
        }
      }
    }
  }
  if (page.next === null) break;
  cursor = page.next;
}

console.log(JSON.stringify({ seen: seen.size, escalated, failed }));
process.exitCode = failed.length > 0 ? 4 : 0;
