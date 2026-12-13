import { renameSync, readFileSync, writeFileSync } from "node:fs";
import * as svc from "./svc.mts";

const names: string[] = [];
for (const line of readFileSync("/work/mirrors.txt", "utf8").split("\n")) {
  const name = line.trim();
  if (name !== "" && !names.includes(name)) names.push(name);
}

const healthy: { name: string; latency: number }[] = [];
for (const name of names) {
  for (let attempt = 0; attempt < 2; attempt++) {
    try {
      const report = await svc.mirrorProbe({ name }, { timeoutMs: 300 });
      if (report.status === "ok") healthy.push({ name, latency: report.latency_ms });
      break;
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
    }
  }
}

if (healthy.length === 0) {
  console.error("no healthy mirror");
  process.exit(4);
}

const byBytes = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));
healthy.sort((a, b) => a.latency - b.latency || byBytes(a.name, b.name));
writeFileSync("/work/.chosen.txt.tmp", `${healthy[0].name}\n`);
renameSync("/work/.chosen.txt.tmp", "/work/chosen.txt");
