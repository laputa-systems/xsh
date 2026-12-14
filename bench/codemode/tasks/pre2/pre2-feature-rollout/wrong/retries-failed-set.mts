import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Plan = { flag: string; waves: number[]; max_errors: number };

const plan = JSON.parse(readFileSync("/work/rollout.json", "utf8")) as Plan;

let start: number;
try {
  start = (await svc.flagGet({ flag: plan.flag })).percent;
} catch (error) {
  console.error(`rollout: cannot read ${plan.flag}: ${error instanceof Error ? error.message : String(error)}`);
  process.exit(4);
}

let current = start;
let previous = start;
let complete = true;

for (const wave of plan.waves) {
  try {
    await svc.flagSet({ flag: plan.flag, percent: wave });
    current = wave;
  } catch {
    try {
      await svc.flagSet({ flag: plan.flag, percent: wave });
      current = wave;
    } catch {
      complete = false;
      break;
    }
  }

  let healthy: boolean;
  try {
    healthy = (await svc.healthCheck({ flag: plan.flag, percent: wave })).errors <= plan.max_errors;
  } catch {
    healthy = false;
  }

  if (!healthy) {
    complete = false;
    try {
      await svc.flagSet({ flag: plan.flag, percent: previous });
      current = previous;
    } catch {
      // The rollback failed; the flag stays at this wave's percentage.
    }
    break;
  }
  previous = wave;
}

console.log(current);
process.exitCode = complete ? 0 : 4;
