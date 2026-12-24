import * as svc from "./svc.mts";

const args = process.argv.slice(2);
if (args.length !== 1) {
  console.error("usage: deploy-gate COMMIT");
  process.exit(2);
}
const commit = args[0];
const kindOf = (error: unknown): string => (error instanceof svc.ServiceError ? error.kind : "Failed");

function report(allowed: boolean, reasons: string[], deployment: string | null, error: string | null): void {
  console.log(JSON.stringify({ allowed, reasons, deployment, error }));
}

let error: string | null = null;
let checks: svc.Check[] = [];
try {
  checks = await svc.checksList({ commit });
} catch (failure) {
  error = kindOf(failure);
}
let approvals: svc.Approval[] = [];
if (error === null) {
  try {
    approvals = await svc.approvalsList({ commit });
  } catch (failure) {
    error = kindOf(failure);
  }
}
if (error !== null) {
  report(false, [], null, error);
  process.exit(5);
}

const reasons: string[] = [];
if (checks.length === 0) {
  reasons.push("no-checks");
} else {
  if (checks.some((check) => check.status !== "completed")) reasons.push("checks-pending");
  if (checks.some((check) => check.status === "completed" && check.conclusion !== "success" && check.conclusion !== "skipped")) {
    reasons.push("checks-failed");
  }
}
if (approvals.some((approval) => approval.state === "changes_requested")) reasons.push("blocked-review");
if (approvals.filter((approval) => approval.state === "approved").length < 2) {
  reasons.push("not-enough-approvals");
}
if (reasons.length > 0) {
  report(false, reasons, null, null);
  process.exit(4);
}

let deployments: svc.Deployment[] = [];
try {
  deployments = await svc.deploymentsList({ commit });
} catch (failure) {
  report(false, [], null, kindOf(failure));
  process.exit(5);
}
let deployment = "";
if (deployments.length > 0) {
  deployment = deployments[0].id;
} else {
  try {
    deployment = (await svc.deploymentsCreate({ commit })).id;
  } catch (failure) {
    report(false, [], null, kindOf(failure));
    process.exit(5);
  }
}
report(true, [], deployment, null);
