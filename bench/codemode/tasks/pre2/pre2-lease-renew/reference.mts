import * as svc from "./svc.mts";

const args = process.argv.slice(2);
if (args.length !== 3 || args[0] === "" || !/^(0|[1-9][0-9]*)$/.test(args[1]) || !/^[1-9][0-9]*$/.test(args[2])) {
  console.error("usage: renew POOL NOW WINDOW");
  process.exit(2);
}
const pool = args[0];
const now = Number(args[1]);
const window = Number(args[2]);
const needsRenewal = (expiresAt: number) => expiresAt >= now && expiresAt <= now + window;
const kindOf = (error: unknown) => (error instanceof svc.ServiceError ? error.kind : "Failed");

async function renew(lease: svc.Lease): Promise<string | null> {
  try {
    await svc.leasesRenew({ pool, id: lease.id, version: lease.version });
    return null;
  } catch (error) {
    if (kindOf(error) !== "Conflict") return kindOf(error);
  }
  let fresh: svc.Lease;
  try {
    fresh = await svc.leasesGet({ pool, id: lease.id });
  } catch (error) {
    return kindOf(error);
  }
  if (!needsRenewal(fresh.expires_at)) return "left";
  try {
    await svc.leasesRenew({ pool, id: fresh.id, version: fresh.version });
    return null;
  } catch (error) {
    return kindOf(error);
  }
}

const seen = new Set<string>();
const renewed: string[] = [];
let failed = 0;
for (const lease of await svc.leasesList({ pool })) {
  if (seen.has(lease.id)) continue;
  seen.add(lease.id);
  if (!needsRenewal(lease.expires_at)) continue;
  const outcome = await renew(lease);
  if (outcome === null) renewed.push(lease.id);
  else if (outcome !== "left") {
    failed += 1;
    console.error(`${lease.id}: ${outcome}`);
  }
}

renewed.sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));
for (const id of renewed) console.log(id);
process.exitCode = failed > 0 ? 4 : 0;
