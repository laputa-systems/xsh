import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import * as svc from "./svc.mts";

const GIVE_UP = 5;

type Delivery = { id: string; endpoint: string; attempts: number };

function parse(line: string): Delivery | null {
  let doc: unknown;
  try {
    doc = JSON.parse(line);
  } catch {
    return null;
  }
  if (typeof doc !== "object" || doc === null || Array.isArray(doc)) return null;
  const { id, endpoint, attempts } = doc as Record<string, unknown>;
  if (typeof id !== "string" || typeof endpoint !== "string") return null;
  if (typeof attempts !== "number" || !Number.isInteger(attempts)) return null;
  return { id, endpoint, attempts };
}

async function outcomeOf(delivery: Delivery): Promise<"replayed" | "dropped" | "failed"> {
  try {
    const receipt = await svc.webhooksReplay({ id: delivery.id, endpoint: delivery.endpoint });
    return receipt.status >= 200 && receipt.status <= 299 ? "replayed" : "failed";
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    if (error.kind === "Conflict") return "replayed";
    return error.kind === "NotFound" ? "dropped" : "failed";
  }
}

const failed = "/work/failed.jsonl";
const done = "/work/replayed.txt";
const kept: string[] = [];
const replayed: string[] = [];
let dropped = 0;
const paused = new Map<string, boolean>();

const lines = readFileSync(failed, "utf8").split("\n");
if (lines[lines.length - 1] === "") lines.pop();
for (const line of lines) {
  if (line.trim() === "") continue;
  const delivery = parse(line);
  if (delivery === null) continue;
  if (delivery.attempts >= GIVE_UP) {
    kept.push(line);
    continue;
  }
  if (!paused.has(delivery.endpoint)) {
    try {
      paused.set(delivery.endpoint, (await svc.endpointsState({ endpoint: delivery.endpoint })).paused);
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      paused.set(delivery.endpoint, true);
    }
  }
  if (paused.get(delivery.endpoint)) {
    kept.push(line);
    continue;
  }
  const outcome = await outcomeOf(delivery);
  if (outcome === "replayed") replayed.push(delivery.id);
  else if (outcome === "dropped") dropped += 1;
  else kept.push(JSON.stringify({ ...JSON.parse(line), attempts: delivery.attempts + 1 }));
}

if (replayed.length > 0) {
  const earlier = existsSync(done) ? readFileSync(done, "utf8") : "";
  writeFileSync(done, earlier + replayed.map((id) => id + "\n").join(""));
}

const staged = failed + ".tmp";
writeFileSync(staged, kept.map((line) => line + "\n").join(""));
renameSync(staged, failed);
console.log("replayed=" + replayed.length + " dropped=" + dropped + " kept=" + kept.length);
process.exitCode = kept.length === 0 ? 0 : 4;
