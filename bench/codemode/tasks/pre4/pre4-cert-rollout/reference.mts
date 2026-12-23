import * as svc from "./svc.mts";

const args = process.argv.slice(2);
if (args.length !== 2) {
  console.error("usage: cert-rollout ROLLOUT CERT");
  process.exit(2);
}
const [rollout, cert] = args;
const kindOf = (error: unknown): string => (error instanceof svc.ServiceError ? error.kind : "Failed");

interface Stop {
  group: string | null;
  host: string | null;
  stage: string;
  kind: string | null;
}

const installed: string[] = [];
const healthy: string[] = [];
let stopped: Stop | null = null;

try {
  const groups = await svc.groupsList({ rollout });
  for (const group of groups) {
    for (const host of group.hosts) {
      try {
        await svc.certInstall({ host, cert });
        installed.push(host);
      } catch (error) {
        stopped = { group: group.name, host, stage: "install", kind: kindOf(error) };
        break;
      }
    }
    if (stopped !== null) break;
    for (const host of group.hosts) {
      try {
        const health = await svc.healthCheck({ host });
        if (health.healthy) {
          healthy.push(host);
        } else {
          stopped = { group: group.name, host, stage: "health", kind: null };
          break;
        }
      } catch (error) {
        stopped = { group: group.name, host, stage: "health", kind: kindOf(error) };
        break;
      }
    }
    if (stopped !== null) break;
  }
} catch (error) {
  stopped = { group: null, host: null, stage: "groups", kind: kindOf(error) };
}

console.log(JSON.stringify({ installed, healthy, stopped }));
if (stopped === null) {
  process.exitCode = 0;
} else if (stopped.stage === "health" && stopped.kind === null) {
  process.exitCode = 4;
} else {
  process.exitCode = 5;
}
