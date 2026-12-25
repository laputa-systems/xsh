import { Buffer } from "node:buffer";
import * as svc from "./svc.mts";

type Total = { team: string; service: string; cents: number };

const byBytes = (a: string, b: string) =>
  Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8"));

async function main(args: string[]) {
  const [month] = args;
  if (args.length !== 1 || month === undefined || month.length !== 7 ||
      !/^[0-9]{4}-(0[1-9]|1[0-2])$/.test(month) || month.startsWith("0000")) {
    console.error("usage: cost-report YYYY-MM");
    process.exitCode = 2;
    return;
  }

  const known = new Set(await svc.teamsList({ month }));
  const unknown = new Set<string>();
  const amounts = new Map<string, Total>();
  let malformed = 0;
  let cursor = "";

  do {
    let page: svc.ChargePage;
    try {
      page = await svc.billingPage({ cursor });
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      console.error(`billing page failed: ${error.kind}`);
      process.exitCode = 4;
      return;
    }
    if (page.records.length === 0) break;
    for (const record of page.records) {
      const { team, service, cents } = record;
      if (record.month !== month) continue;
      if (/^-?[0-9]+/.exec(cents)?.[0] !== cents) {
        malformed++;
        continue;
      }
      if (!known.has(team)) {
        unknown.add(team);
        continue;
      }
      const key = JSON.stringify([team, service]);
      const total = amounts.get(key) ?? { team, service, cents: 0 };
      total.cents += Number(cents);
      amounts.set(key, total);
    }
    cursor = page.next;
  } while (cursor !== "");

  const totals = [...amounts.values()].sort((a, b) =>
    byBytes(a.team, b.team) || byBytes(a.service, b.service));
  const unknownTeams = [...unknown].sort(byBytes);
  console.log(JSON.stringify({ month, totals, unknownTeams, malformed }));
}

await main(process.argv.slice(2));
