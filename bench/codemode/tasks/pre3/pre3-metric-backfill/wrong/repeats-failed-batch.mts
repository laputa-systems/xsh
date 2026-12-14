import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

const dayForm = /^[0-9]{4}-[0-9]{2}-[0-9]{2}$/;

function parseDay(text: string): number | null {
  if (!dayForm.test(text)) return null;
  const [year, month, day] = text.split("-").map(Number);
  const moment = new Date(Date.UTC(year, month - 1, day));
  return moment.toISOString().slice(0, 10) === text ? moment.getTime() : null;
}

function kindOf(error: unknown): string {
  if (error instanceof svc.ServiceError) return error.kind;
  throw error;
}

const [metric, firstText, lastText, sizeText, ...extra] = process.argv.slice(2);
const first = firstText === undefined ? null : parseDay(firstText);
const last = lastText === undefined ? null : parseDay(lastText);
if (metric === undefined || extra.length > 0 || first === null || last === null || first > last || !/^[0-9]+$/.test(sizeText ?? "") || Number(sizeText) < 1) {
  console.error("usage: METRIC FROM TO BATCH, with FROM and TO written YYYY-MM-DD, FROM not after TO, and BATCH a positive integer");
  process.exit(2);
}
const size = Number(sizeText);

const local = new Map<string, number>();
for (const line of readFileSync("/work/fill.csv", "utf8").split("\n").slice(1)) {
  if (line === "") continue;
  const [day, value] = line.split(",");
  local.set(day, Number(value));
}

const held = new Set((await svc.seriesPoints({ metric, from_day: firstText, to_day: lastText })).map((p) => p.day));
const gaps: string[] = [];
for (let moment = first; moment <= last; moment += 86_400_000) {
  const day = new Date(moment).toISOString().slice(0, 10);
  if (!held.has(day)) gaps.push(day);
}
const fillable = gaps.filter((day) => local.has(day));
const unfilled = gaps.filter((day) => !local.has(day));

const filled: string[] = [];
const failed: string[] = [];
for (let start = 0; start < fillable.length; start += size) {
  const batch = fillable.slice(start, start + size);
  try {
    await svc.seriesBackfill({ metric, points: batch.map((day) => ({ day, value: local.get(day)! })) });
    filled.push(...batch);
  } catch (error) {
    kindOf(error);
    try {
      await svc.seriesBackfill({ metric, points: batch.map((day) => ({ day, value: local.get(day)! })) });
      filled.push(...batch);
    } catch {
      failed.push(...batch);
    }
  }
}

console.log(JSON.stringify({ gaps: gaps.length, filled, unfilled, failed }));
process.exitCode = failed.length > 0 ? 4 : 0;
