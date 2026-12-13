import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Candidate = { volume: string; owner: string; percent: number; used: number; limit: number };
type Line = { volume: string; percent: number; alert: string | null; failed: string | null };

const TRANSIENT = new Set(["Timeout", "Unavailable", "RateLimited"]);
const byteOrder = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));

async function readRegion(region: string): Promise<svc.Quota[] | null> {
  for (let call = 0; call < 3; call++) {
    try {
      return await svc.quotasList({ region });
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      if (!TRANSIENT.has(error.kind)) return null;
    }
  }
  return null;
}

const regions = [...new Set(readFileSync("/work/regions.txt", "utf8").split("\n").map((line) => line.trim()).filter((line) => line !== ""))];
const candidates: Candidate[] = [];
const unreadable: string[] = [];
for (const region of regions) {
  const rows = await readRegion(region);
  if (rows === null) {
    unreadable.push(region);
    continue;
  }
  for (const row of rows) {
    if (row.limit_mb > 0 && row.used_mb * 100 > row.limit_mb * 90) {
      candidates.push({
        volume: row.volume,
        owner: row.owner,
        percent: Math.floor((row.used_mb * 100) / row.limit_mb),
        used: row.used_mb,
        limit: row.limit_mb,
      });
    }
  }
}

candidates.sort((a, b) => b.used * a.limit - a.used * b.limit || byteOrder(a.volume, b.volume));

const lines: Line[] = [];
for (const candidate of candidates) {
  try {
    const receipt = await svc.alertsSend({ volume: candidate.volume, owner: candidate.owner, percent: candidate.percent });
    lines.push({ volume: candidate.volume, percent: candidate.percent, alert: receipt.id, failed: null });
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    lines.push({ volume: candidate.volume, percent: candidate.percent, alert: null, failed: error.kind });
  }
}

console.log(JSON.stringify({ alerts: lines, unreadable: unreadable.sort(byteOrder) }));
process.exitCode = lines.some((line) => line.failed !== null) || unreadable.length > 0 ? 4 : 0;
