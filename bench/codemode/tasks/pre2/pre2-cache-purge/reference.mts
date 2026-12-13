import { readFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import * as svc from "./svc.mts";

type Row = { url: string; status: "purged" | "absent" | "failed"; calls: number; kind: string | null };

const urls: string[] = [];
for (const line of readFileSync("/work/urls.txt", "utf8").split("\n")) {
  const url = line.replace(/^[ \t]+|[ \t]+$/g, "");
  if (url !== "" && !url.startsWith("#") && !urls.includes(url)) urls.push(url);
}

async function purge(url: string): Promise<Row> {
  for (let calls = 1; ; calls++) {
    try {
      await svc.cachePurge({ url });
      return { url, status: "purged", calls, kind: null };
    } catch (error) {
      const kind = error instanceof svc.ServiceError ? error.kind : "Failed";
      if (kind === "NotFound") return { url, status: "absent", calls, kind: null };
      if (kind !== "RateLimited" || calls === 3) return { url, status: "failed", calls, kind };
    }
    await sleep(100);
  }
}

const rows: Row[] = new Array(urls.length);
let next = 0;
async function worker(): Promise<void> {
  while (next < urls.length) {
    const index = next++;
    rows[index] = await purge(urls[index]);
  }
}
await Promise.all(Array.from({ length: 3 }, worker));

for (const row of rows) console.log(JSON.stringify(row));
process.exitCode = rows.some((row) => row.status === "failed") ? 4 : 0;
