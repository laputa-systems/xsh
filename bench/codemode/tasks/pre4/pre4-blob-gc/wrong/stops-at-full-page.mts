import * as svc from "./svc.mts";

const grace = Number(process.argv[2]);

const manifests: svc.Manifest[] = [];
for (let offset = 0; ; offset += 4) {
  const page = await svc.manifestsList({ offset, limit: 4 });
  manifests.push(...page);
  if (page.length <= 4) break;
}

const blobs: svc.Blob[] = [];
for (let offset = 0; ; offset += 5) {
  const page = await svc.blobsList({ offset, limit: 5 });
  blobs.push(...page);
  if (page.length <= 5) break;
}

const referenced = new Set(manifests.map((manifest) => manifest.blob));
const eligible: svc.Blob[] = [];
const protectedRows: { id: string; reason: string }[] = [];
for (const blob of blobs) {
  if (referenced.has(blob.id)) protectedRows.push({ id: blob.id, reason: "referenced" });
  else if (blob.age_s < grace) protectedRows.push({ id: blob.id, reason: "young" });
  else eligible.push(blob);
}

function byteCmp(a: string, b: string): number {
  return Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8"));
}

const outcomes: { id: string; kind: string | null }[] = eligible.map((blob) => ({ id: blob.id, kind: null }));
let next = 0;
async function worker(): Promise<void> {
  while (next < eligible.length) {
    const index = next++;
    try {
      await svc.blobsDelete({ id: eligible[index].id });
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      outcomes[index].kind = error.kind;
    }
  }
}
await Promise.all([worker(), worker(), worker()]);

const deleted = outcomes
  .filter((outcome) => outcome.kind === null)
  .map((outcome) => outcome.id)
  .sort(byteCmp);
const failed = outcomes
  .filter((outcome) => outcome.kind !== null)
  .map((outcome) => ({ id: outcome.id, kind: outcome.kind ?? "Failed" }))
  .sort((a, b) => byteCmp(a.id, b.id));
protectedRows.sort((a, b) => byteCmp(a.id, b.id));
console.log(JSON.stringify({ deleted, failed, protected: protectedRows }));
process.exitCode = failed.length > 0 ? 4 : 0;
