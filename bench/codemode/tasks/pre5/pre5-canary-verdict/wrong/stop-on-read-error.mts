import * as svc from "./svc.mts";

type Row = {
  window: string;
  state: "ok" | "regressed" | "invalid" | "unavailable";
  kind: string | null;
};

function classify(sample: svc.Sample): Row["state"] {
  const { baselineErrorBps, canaryErrorBps, baselineP95Ms, canaryP95Ms } = sample;
  if (baselineErrorBps < 0 || baselineErrorBps > 10000 ||
      canaryErrorBps < 0 || canaryErrorBps > 10000 ||
      baselineP95Ms < 0 || canaryP95Ms < 0) {
    return "invalid";
  }
  if (canaryErrorBps - baselineErrorBps > 20 || canaryP95Ms - baselineP95Ms > 50) {
    return "regressed";
  }
  return "ok";
}

const args = process.argv.slice(2);
if (args.length !== 1) {
  console.error("usage: canary-verdict ROLLOUT");
  process.exit(2);
}
const rollout = args[0];
const windows = await svc.windowsList({ rollout });
const ordered = [...windows].sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));
const rows: Row[] = [];

for (const window of ordered) {
  try {
    const sample = await svc.metricsRead({ rollout, window });
    rows.push({ window, state: classify(sample), kind: null });
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    rows.push({ window, state: "unavailable", kind: error.kind });
    break;
  }
}

const incomplete = rows.length === 0 ||
  rows.some(row => row.state === "invalid" || row.state === "unavailable");
const regressed = rows.some(row => row.state === "regressed");
const decision = regressed ? "rollback" : incomplete ? "hold" : "promote";

let applyError: string | null = null;
try {
  await svc.verdictApply({ rollout, decision });
} catch (error) {
  if (!(error instanceof svc.ServiceError)) throw error;
  applyError = error.kind;
}

console.log(JSON.stringify({ decision, windows: rows, apply_error: applyError }));
process.exitCode = applyError === null ? 0 : 5;
