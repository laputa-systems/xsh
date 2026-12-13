import { writeFileSync } from "node:fs";
import { parseArgs } from "node:util";
import * as svc from "./svc.mts";

const DAY_MS = 86_400_000;

function usage(message: string): never {
  console.error(`${message}\nusage: audit --today YYYY-MM-DD [--days D]`);
  process.exit(2);
}

function dayNumber(text: string): number | null {
  const found = /^([0-9]{4})-([0-9]{2})-([0-9]{2})$/.exec(text);
  if (found === null) return null;
  const [year, month, day] = [Number(found[1]), Number(found[2]), Number(found[3])];
  const at = new Date(Date.UTC(year, month - 1, day));
  at.setUTCFullYear(year);
  if (at.getUTCFullYear() !== year || at.getUTCMonth() !== month - 1 || at.getUTCDate() !== day) return null;
  return at.getTime() / DAY_MS;
}

function kindOf(error: unknown): string {
  return error instanceof svc.ServiceError ? error.kind : "Failed";
}

let parsed;
try {
  parsed = parseArgs({
    args: process.argv.slice(2),
    options: { today: { type: "string" }, days: { type: "string" } },
    allowPositionals: true,
    strict: true,
  });
} catch (error) {
  usage(error instanceof Error ? error.message : String(error));
}
if (parsed.positionals.length > 0) usage("unexpected operand");
const today = parsed.values.today;
const start = today === undefined ? null : dayNumber(today);
if (today === undefined || start === null) usage("--today must be a real YYYY-MM-DD date");
const daysText = parsed.values.days ?? "14";
if (!/^[0-9]+$/.test(daysText)) usage("--days must be a non-negative integer");
const days = Number(daysText);

const seen = new Set<string>();
const due: { name: string; owner: string; expires: string; day: number }[] = [];
let cursor: string | null = null;
for (let read = 0; read < 20; read++) {
  let page: svc.Page;
  try {
    page = await svc.secretsPage({ cursor });
  } catch (error) {
    console.error(kindOf(error));
    process.exit(5);
  }
  for (const secret of page.secrets) {
    if (seen.has(secret.name)) continue;
    seen.add(secret.name);
    if (secret.expires === null) continue;
    const day = dayNumber(secret.expires) ?? 0;
    if (day <= start + days) due.push({ name: secret.name, owner: secret.owner, expires: secret.expires, day });
  }
  if (page.next === null || page.secrets.length === 0) break;
  cursor = page.next;
}

const byBytes = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));
due.sort((a, b) => byBytes(a.expires, b.expires) || byBytes(a.name, b.name));

const flagged: { name: string; owner: string; expires: string; status: string; notified: boolean }[] = [];
for (const secret of due) {
  const status = secret.day < start ? "expired" : "expiring";
  let notified = true;
  try {
    await svc.notifySend({ channel: secret.owner, text: `${secret.name}: ${status} ${secret.expires}` });
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    notified = false;
  }
  flagged.push({ name: secret.name, owner: secret.owner, expires: secret.expires, status, notified });
}

writeFileSync("/work/report.json", JSON.stringify({ today, days, flagged }) + "\n");
process.exitCode = flagged.some((row) => !row.notified) ? 4 : 0;
