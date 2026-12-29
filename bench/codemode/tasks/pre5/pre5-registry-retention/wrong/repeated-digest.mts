import * as svc from "./svc.mts";

type Stage = "tag" | "manifest";
type Failure = { stage: Stage; target: string; kind: string };

if (process.argv.length !== 3) {
  console.error("usage: registry-retention REPOSITORY");
  process.exit(2);
}
const repository = process.argv[2];
const bytes = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));

const tags: svc.TagRow[] = [];
let cursor = "";
do {
  const page = await svc.tagsPage({ repository, cursor });
  if (page.tags.some(row => row.digest === "")) {
    console.error("tag listing contains an empty manifest digest");
    process.exit(4);
  }
  tags.push(...page.tags);
  cursor = page.next;
} while (cursor !== "");

tags.sort((a, b) => b.pushedAt - a.pushedAt || bytes(a.name, b.name));
const retained = tags.slice(0, 2);
const blocked = new Set(retained.map(row => row.digest));
const candidates: string[] = [];
const removedTags: string[] = [];
const failures: Failure[] = [];

async function remove(stage: Stage, target: string): Promise<boolean> {
  try {
    if (stage === "tag") {
      await svc.tagsRemove({ repository, tag: target });
    } else {
      await svc.manifestsRemove({ repository, digest: target });
    }
    return true;
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    failures.push({ stage, target, kind: error.kind });
    return false;
  }
}

for (const row of tags.slice(2).sort((a, b) => bytes(a.name, b.name))) {
  if (await remove("tag", row.name)) {
    removedTags.push(row.name);
    candidates.push(row.digest);
  } else {
    blocked.add(row.digest);
  }
}

const succeeded = new Set<string>();
candidates.sort(bytes);
for (const digest of new Set(candidates)) {
  if (!blocked.has(digest) && await remove("manifest", digest)) {
    succeeded.add(digest);
  }
}
const removedDigests = candidates.filter(digest => succeeded.has(digest));
const kept = retained.map(row => row.name);
console.log(JSON.stringify({ kept, removedTags, removedDigests, failures }));
process.exitCode = failures.length === 0 ? 0 : 5;
