use svc

type Copied = {arch: Str, digest: Str}

type Report = {status: Str, copied: List[Copied], missing: List[Str], tag: Str?}

let image = args[0]
let tag = args[1]
let from = args[2]
let to = args[3]

let required = svc.images_arches(image)?
let source = svc.images_manifests(image, from)?
var by_arch: Map[Str] = {}
for manifest in source {
  by_arch = by_arch.set(manifest.arch, manifest.digest)
}

var missing: List[Str] = []
for arch in required {
  if ! (arch in by_arch.keys()) {
    missing += [arch]
  }
}
let sorted_missing = missing |> sort-by { |name| name }
if ! sorted_missing.is_empty() {
  let report = Report(status: "blocked", copied: [], missing: sorted_missing, tag: null)
  let text = json.encode(report)?
  print $text
  exit 4
}

let source_tag = svc.images_tag_get(image, from, tag)?
let wanted = source_tag.digest ?? ""
let target = svc.images_manifests(image, to)?
var present: Map[Str] = {}
for manifest in target {
  present = present.set(manifest.arch, manifest.digest)
}

var copied: List[Copied] = []
for arch in required |> sort-by { |name| name } {
  let digest = by_arch.get(arch) ?? ""
  if (present.get(arch) ?? "") != digest {
    let made = svc.images_copy(image, from, to, digest)?
    copied += [Copied(arch: arch, digest: made.digest)]
  }
}

let target_tag = svc.images_tag_get(image, to, tag)?
let current = target_tag.digest ?? ""
var status = "unchanged"
if current != wanted {
  let _ = svc.images_tag_set(image, to, tag, wanted)?
  status = "promoted"
}

let report = Report(status: status, copied: copied, missing: [], tag: wanted)
let text = json.encode(report)?
print $text
