import * as svc from "./svc.mts";

type Report = { name: string; result: string; step: string | null; kind: string | null };

const TRANSIENT = ["Timeout", "Unavailable", "RateLimited"];

function serviceError(error: unknown): svc.ServiceError {
  if (error instanceof svc.ServiceError) return error;
  throw error;
}

async function revoke(name: string): Promise<string | null> {
  for (let calls = 1; ; calls++) {
    try {
      await svc.tokensRevoke({ account: name });
      return null;
    } catch (error) {
      const failure = serviceError(error);
      if (!TRANSIENT.includes(failure.kind) || calls === 3) return failure.kind;
    }
  }
}

async function offboard(name: string): Promise<Report> {
  const revoked = await revoke(name);
  if (revoked !== null) return { name, result: "failed", step: "revoke", kind: revoked };
  try {
    await svc.usersDisable({ account: name });
    return { name, result: "offboarded", step: null, kind: null };
  } catch (error) {
    return { name, result: "failed", step: "disable", kind: serviceError(error).kind };
  }
}

let accounts: svc.Account[];
try {
  accounts = await svc.usersList({ status: "departed" });
} catch (error) {
  console.error(serviceError(error).kind);
  process.exit(5);
}

let failed = false;
for (const account of accounts) {
  const report: Report = account.disabled
    ? { name: account.name, result: "skipped", step: null, kind: null }
    : await offboard(account.name);
  console.log(JSON.stringify(report));
  if (report.result === "failed") {
    failed = true;
    break;
  }
}
process.exit(failed ? 4 : 0);
