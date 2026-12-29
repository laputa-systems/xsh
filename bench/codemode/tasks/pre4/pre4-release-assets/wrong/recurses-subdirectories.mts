import * as svc from "./svc.mts";
import { lstatSync, readFileSync, readdirSync } from "node:fs";
import { createHash } from "node:crypto";

const release = process.argv[2];
const existing = await svc.assetsList({ release });
const byName = new Map(existing.map((asset) => [asset.name, asset]));

type Local = { name: string; size: number; sha256: string };
const locals: Local[] = [];
function gather(directory: string): void {
  for (const name of readdirSync(directory)) {
    const path = `${directory}/${name}`;
    const info = lstatSync(path);
    if (info.isDirectory()) {
      gather(path);
      continue;
    }
    if (!info.isFile()) continue;
    const data = readFileSync(path);
    locals.push({ name, size: data.length, sha256: createHash("sha256").update(data).digest("hex") });
  }
}
gather("/work/assets");
locals.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));

const uploaded: string[] = [];
const skipped: string[] = [];
const failed: { name: string; kind: string }[] = [];
for (const asset of locals) {
  const known = byName.get(asset.name);
  if (known !== undefined && known.size === asset.size && known.sha256 === asset.sha256) {
    skipped.push(asset.name);
    continue;
  }
  try {
    await svc.assetsUpload({
      release, name: asset.name, size: asset.size, sha256: asset.sha256,
    });
    uploaded.push(asset.name);
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    failed.push({ name: asset.name, kind: error.kind });
    break;
  }
}

let published = false;
if (failed.length === 0) {
  await svc.releasesPublish({ release });
  published = true;
}

console.log(JSON.stringify({ uploaded, skipped, failed, published }));
if (failed.length > 0) process.exitCode = 4;
