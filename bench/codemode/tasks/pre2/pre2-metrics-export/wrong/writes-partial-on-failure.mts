import { renameSync, writeFileSync } from "node:fs";
import * as svc from "./svc.mts";

const TRANSIENT = new Set(["Timeout", "Unavailable", "RateLimited"]);
const metric = process.argv[2];

async function readPage(page: number): Promise<svc.Page> {
  for (let attempt = 1; ; attempt++) {
    try {
      return await svc.metricsPage({ metric, page });
    } catch (error) {
      const kind = error instanceof svc.ServiceError ? error.kind : "Failed";
      if (!TRANSIENT.has(kind) || attempt === 3) {
        console.error(`metrics: cannot read page ${page} of ${metric}: ${kind}`);
        writeFileSync("/work/metrics.csv", "host,count,min,max,mean\n");
        process.exit(4);
      }
    }
  }
}

type Stats = { count: number; min: number; max: number; sum: number };
const stats = new Map<string, Stats>();
let pages = 1;
for (let page = 1; page <= pages; page++) {
  const answer = await readPage(page);
  pages = answer.pages;
  for (const sample of answer.samples) {
    if (sample.value === null) continue;
    const old = stats.get(sample.host);
    if (old === undefined) {
      stats.set(sample.host, { count: 1, min: sample.value, max: sample.value, sum: sample.value });
    } else {
      old.count += 1;
      old.min = Math.min(old.min, sample.value);
      old.max = Math.max(old.max, sample.value);
      old.sum += sample.value;
    }
  }
}

const hosts = [...stats.keys()].sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));
let text = "host,count,min,max,mean\n";
for (const host of hosts) {
  const s = stats.get(host)!;
  const mean = Math.floor((2 * s.sum + s.count) / (2 * s.count));
  text += `${host},${s.count},${s.min},${s.max},${mean}\n`;
}
const temporary = `/work/.metrics.csv.tmp-${process.pid}`;
writeFileSync(temporary, text);
renameSync(temporary, "/work/metrics.csv");
console.log(hosts.length);
