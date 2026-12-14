import * as svc from "./svc.mts";

const [today, daysText] = process.argv.slice(2);
const days = Number(daysText);

function dayNumber(date: string): number {
  const [year, month, day] = date.split("-").map(Number);
  return Date.UTC(year, month - 1, day) / 86400000;
}

const alerts: { id: string; severity: string; raised: string }[] = [];
for (let offset = 0; ; offset += 4) {
  const page = await svc.alertsList({ offset, limit: 4 });
  alerts.push(...page);
  for (const alert of page) {
    if (dayNumber(today) - dayNumber(alert.raised) > days) {
      try {
        if (alert.severity === "critical") await svc.alertsEscalate({ id: alert.id });
        else await svc.alertsAck({ id: alert.id });
      } catch {}
    }
  }
  if (page.length < 4) break;
}

const stale = alerts.filter((alert) => dayNumber(today) - dayNumber(alert.raised) > days);
type Done = { id: string; action: "ack" | "escalate"; ticket: string | null; kind: string | null };
const done: Done[] = stale.map((alert) => ({
  id: alert.id,
  action: alert.severity === "critical" ? "escalate" : "ack",
  ticket: null,
  kind: null,
}));

let next = 0;
async function worker(): Promise<void> {
  while (next < stale.length) {
    const index = next++;
    const alert = stale[index];
    try {
      if (done[index].action === "escalate") done[index].ticket = (await svc.alertsEscalate({ id: alert.id })).ticket;
      else await svc.alertsAck({ id: alert.id });
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      done[index].kind = error.kind;
    }
  }
}
await Promise.all([worker(), worker(), worker()]);

const acked = done.filter((d) => d.kind === null && d.action === "ack").map((d) => d.id);
const escalated = done.filter((d) => d.kind === null && d.action === "escalate").map((d) => ({ id: d.id, ticket: d.ticket }));
const failed = done.filter((d) => d.kind !== null).map((d) => ({ id: d.id, action: d.action, kind: d.kind }));
console.log(JSON.stringify({ acked, escalated, failed }));
process.exitCode = failed.length > 0 ? 4 : 0;
