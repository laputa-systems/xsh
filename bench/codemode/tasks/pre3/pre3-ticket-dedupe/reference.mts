import * as svc from "./svc.mts";

const project = process.argv[2];
const punctuation = /[!-\/:-@\[-`{-~]/g;

function normalize(title: string): string {
  return title.toLowerCase().replace(punctuation, "").split(/[ \t]+/).filter((part) => part !== "").join(" ");
}

const byte = (a: string, b: string): number => (a < b ? -1 : a > b ? 1 : 0);
const groups = new Map<string, svc.Ticket[]>();
for (const ticket of await svc.ticketsList({ project })) {
  const key = normalize(ticket.title);
  if (ticket.duplicate_of !== null || key === "") continue;
  groups.set(key, [...(groups.get(key) ?? []), ticket]);
}

const links: { ticket: string; of: string }[] = [];
for (const members of groups.values()) {
  const oldest = members.reduce((best, t) =>
    t.created < best.created || (t.created === best.created && t.id < best.id) ? t : best);
  for (const member of members) if (member.id !== oldest.id) links.push({ ticket: member.id, of: oldest.id });
}
links.sort((a, b) => byte(a.ticket, b.ticket));

const linked: { ticket: string; of: string }[] = [];
const skipped: string[] = [];
const failed: { ticket: string; kind: string }[] = [];
for (const link of links) {
  try {
    await svc.ticketsLink({ ticket: link.ticket, duplicate_of: link.of });
    linked.push(link);
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    if (error.kind === "Conflict") skipped.push(link.ticket);
    else failed.push({ ticket: link.ticket, kind: error.kind });
  }
}

console.log(JSON.stringify({ linked, skipped, failed }));
process.exitCode = failed.length > 0 ? 4 : 0;
