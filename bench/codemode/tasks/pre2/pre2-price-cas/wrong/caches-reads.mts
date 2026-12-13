import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Step = { state: "applied" | "unchanged" | "mismatched" | "failed"; current: number; kind: string };

const cache = new Map<string, number>();
const kindOf = (error: unknown) => (error instanceof svc.ServiceError ? error.kind : "Failed");

async function settle(sku: string, expected: number, target: number): Promise<Step> {
  let current: number;
  const known = cache.get(sku);
  if (known !== undefined) {
    current = known;
  } else {
    try {
      current = (await svc.pricesGet({ sku })).cents;
      cache.set(sku, current);
    } catch (error) {
      return { state: "failed", current: 0, kind: kindOf(error) };
    }
  }
  if (current !== expected) return { state: "mismatched", current, kind: "" };
  if (target === current) return { state: "unchanged", current, kind: "" };
  try {
    await svc.pricesSet({ sku, expected, cents: target });
    cache.set(sku, target);
    return { state: "applied", current, kind: "" };
  } catch (error) {
    if (kindOf(error) !== "Conflict") return { state: "failed", current: 0, kind: kindOf(error) };
  }
  let fresh: number;
  try {
    fresh = (await svc.pricesGet({ sku })).cents;
  } catch (error) {
    return { state: "failed", current: 0, kind: kindOf(error) };
  }
  if (fresh !== expected) return { state: "mismatched", current: fresh, kind: "" };
  try {
    await svc.pricesSet({ sku, expected, cents: target });
    return { state: "applied", current: fresh, kind: "" };
  } catch (error) {
    return { state: "failed", current: 0, kind: kindOf(error) };
  }
}

const applied: { sku: string; old: number; new: number }[] = [];
const unchanged: string[] = [];
const mismatched: { sku: string; expected: number; current: number }[] = [];
const failed: { sku: string; kind: string }[] = [];
const lines = readFileSync("/work/prices.csv", "utf8").split("\n").slice(1);
for (const line of lines) {
  if (line.trim() === "") continue;
  const [sku, oldText, newText] = line.split(",").map((field) => field.trim());
  const expected = Number(oldText);
  const target = Number(newText);
  const step = await settle(sku, expected, target);
  if (step.state === "applied") applied.push({ sku, old: expected, new: target });
  else if (step.state === "unchanged") unchanged.push(sku);
  else if (step.state === "mismatched") mismatched.push({ sku, expected, current: step.current });
  else failed.push({ sku, kind: step.kind });
}

console.log(JSON.stringify({ applied, unchanged, mismatched, failed }));
process.exitCode = mismatched.length > 0 || failed.length > 0 ? 4 : 0;
