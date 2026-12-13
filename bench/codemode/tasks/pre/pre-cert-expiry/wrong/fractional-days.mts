import { readFileSync } from "node:fs";
import { parseArgs } from "node:util";
import * as svc from "./svc.mts";

const DATE_FORM = /^([0-9]{4})-([0-9]{2})-([0-9]{2})$/;
const MS_PER_DAY = 86_400_000;
const TRANSIENT = new Set(["Timeout", "Unavailable", "RateLimited"]);

type Expiring = { host: string; expires: string; days_left: number };
type Broken = { host: string; kind: string };

function usage(): never {
  console.error("usage: cert-expiry [--days N] TODAY, with TODAY as YYYY-MM-DD and N at least 0");
  process.exit(2);
}

function dayNumber(text: string): number | null {
  const match = DATE_FORM.exec(text);
  if (match === null) return null;
  const [year, month, day] = [Number(match[1]), Number(match[2]), Number(match[3])];
  const epoch = Date.UTC(year, month - 1, day);
  const real = new Date(epoch);
  if (real.getUTCFullYear() !== year || real.getUTCMonth() !== month - 1 || real.getUTCDate() !== day) return null;
  return epoch / MS_PER_DAY;
}

const byteOrder = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));

let parsed;
try {
  parsed = parseArgs({ args: process.argv.slice(2), options: { days: { type: "string" } }, allowPositionals: true, strict: true });
} catch {
  usage();
}
const daysText = parsed.values.days ?? "30";
if (parsed.positionals.length !== 1 || !/^[0-9]+$/.test(daysText)) usage();
const days = Number(daysText);
const start = dayNumber(parsed.positionals[0]);
if (start === null) usage();

const hosts: string[] = [];
for (const raw of readFileSync("/work/hosts.txt", "utf8").split("\n")) {
  const host = raw.trim();
  if (host !== "" && !host.startsWith("#") && !hosts.includes(host)) hosts.push(host);
}

const expiring: Expiring[] = [];
const unknown: string[] = [];
const errors: Broken[] = [];
for (const host of hosts) {
  for (let call = 1; ; call++) {
    try {
      const cert = await svc.certsInfo({ host });
      const left = Math.ceil((Date.parse(cert.not_after) - start * MS_PER_DAY) / MS_PER_DAY);
      if (left <= days) expiring.push({ host, expires: cert.not_after, days_left: left });
      break;
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      if (TRANSIENT.has(error.kind) && call < 3) continue;
      if (error.kind === "NotFound") unknown.push(host);
      else errors.push({ host, kind: error.kind });
      break;
    }
  }
}

expiring.sort((a, b) => byteOrder(a.expires, b.expires) || byteOrder(a.host, b.host));
unknown.sort(byteOrder);
errors.sort((a, b) => byteOrder(a.host, b.host));
console.log(JSON.stringify({ expiring, unknown, errors }));
