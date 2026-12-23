import * as svc from "./svc.mts";

const [image, tag, from, to] = process.argv.slice(2);
const byText = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

const required = await svc.imagesArches({ image });
const source = await svc.imagesManifests({ image, channel: from });
const byArch = new Map<string, string>();
for (const manifest of source) byArch.set(manifest.arch, manifest.digest);
const missing = required.filter((arch) => !byArch.has(arch)).sort(byText);
if (missing.length > 0) {
  console.log(JSON.stringify({ status: "blocked", copied: [], missing, tag: null }));
  process.exitCode = 4;
} else {
  const sourceTag = await svc.imagesTagGet({ image, channel: from, tag });
  const wanted = sourceTag.digest ?? "";
  const target = await svc.imagesManifests({ image, channel: to });
  const present = new Map<string, string>();
  for (const manifest of target) present.set(manifest.arch, manifest.digest);
  const copied: { arch: string; digest: string }[] = [];
  for (const arch of [...required].sort(byText)) {
    const digest = byArch.get(arch)!;
    if (present.get(arch) !== digest) {
      const made = await svc.imagesCopy({ image, from, to, digest });
      copied.push({ arch, digest: made.digest });
    }
  }
  const targetTag = await svc.imagesTagGet({ image, channel: to, tag });
  const current = targetTag.digest ?? "";
  let status = "unchanged";
  if (current !== wanted) {
    await svc.imagesTagSet({ image, channel: to, tag, digest: wanted });
    status = "promoted";
  }
  console.log(JSON.stringify({ status, copied, missing: [], tag: wanted }));
}
