##! The pieces of `record-implementation.xsh`: the identities and the measured resources that the
##! `implementation_proofs` records in the text of `formal/coverage.json` hold.

## The directory of the implementation proof harness.
export const HARNESS = "dev/verify/aeneas"
const SECTION = "\n  \"implementation_proofs\": [\n"
const RESOURCES = "      \"resources\": {\n"
const RESOURCES_END = "\n      },\n"

const kernel_report = rx"leanchecker --fresh XshImpl: wall=([0-9]+)[.][0-9]+s user=([0-9]+)[.][0-9]+s peak_rss=([0-9]+)kB"

type Identity = {path: Str, sha256: Str}

# The text before the implementation proofs, and the text from there on.
pure divided(coverage: Str) -> Result[List[Str]] {
  let parts = coverage.split(SECTION)
  if parts.len() != 2 { fail "coverage.json needs exactly one implementation_proofs list" }
  Ok([parts[0], SECTION + parts[1]])
}

pure identity(entry: Record) -> Result[Identity] {
  Ok(Identity(path: entry.get("path")?.require()?, sha256: entry.get("sha256")?.require()?))
}

pure proofs(coverage: Str) -> Result[List[Record]] {
  json.decode(coverage)?.require(Record)?.get("implementation_proofs")?.require()
}

pure package_revision(manifest: Str, package: Str) -> Result[Str] {
  for entry in json.decode(manifest)?.require(Record)?.get("packages")?.require(List[Record])? {
    return entry.get("rev")?.require() when entry.get("name")?.require(Str)? == package
  }
  fail f"lake-manifest.json has no package {package}"
}

## `coverage` with the digests of the files that the implementation proofs record, and their Lean, Mathlib
## and Aeneas library pins, as the files below `root` have them. The rest of the text stays as it is.
export proc refreshed(root: Path, coverage: Str) [fs, error] -> Result[Str, Error] {
  let parts = divided(coverage)?
  let project = fp"{root}/{HARNESS}/lean"
  let manifest = fp"{project}/lake-manifest.json".read_text()?
  let lean = fp"{project}/lean-toolchain".read_text()?.trim()
  if !lean.starts_with("leanprover/lean4:v") { fail f"unexpected Lean toolchain {lean}" }
  let pins = {
    lean: lean.replace("leanprover/lean4:v", with: ""),
    aeneas_library: package_revision(manifest, "aeneas")?,
    mathlib: package_revision(manifest, "mathlib")?,
  }
  var text = parts[1]
  for proof in proofs(coverage)? {
    let files = [
      proof.get("translation")?.require(Record)?,
      @proof.get("sources")?.require(List[Record])?,
      @proof.get("copies")?.require(List[Record])?,
      @proof.get("proof_sources")?.require(List[Record])?,
    ]
    for file in files {
      let recorded = identity(file)?
      let digest = hash.sha256(fp"{root}/{recorded.path}".read_bytes()?).hex()
      for indent in ["        ", "          "] {
        let entry = f"\"path\": \"{recorded.path}\",\n{indent}\"sha256\": \""
        text = text.replace(entry + recorded.sha256, with: entry + digest)
      }
    }
    let toolchain = proof.get("toolchain")?.require(Record)?
    for pin in [["lean", pins.lean], ["aeneas_library", pins.aeneas_library], ["mathlib", pins.mathlib]] {
      text = text.replace(f"\"{pin[0]}\": \"{toolchain.get(pin[0])?.require(Str)?}\"", with: f"\"{pin[0]}\": \"{pin[1]}\"")
    }
  }
  Ok(parts[0] + text)
}

## The `resources` object of one replay, from the output of `check.sh` and the wall time of each script.
export pure resources(check_output: Str, extract_seconds: Int, check_seconds: Int, mutant_seconds: Int) -> Result[Str, Error] {
  let found = kernel_report.captures(check_output)
  if found.len() != 4 { fail "check.sh did not report the fresh kernel check" }
  let fields = [
    f"\"extraction_check_wall_seconds\": {extract_seconds}",
    f"\"harness_check_wall_seconds\": {check_seconds}",
    f"\"fresh_kernel_check_wall_seconds\": {found[1]}",
    f"\"fresh_kernel_check_user_seconds\": {found[2]}",
    f"\"fresh_kernel_check_peak_rss_mib\": {found[3] as Int / 1024}",
    f"\"source_mutants_wall_seconds\": {mutant_seconds}",
    "\"shared_with\": \"one replay checks both implementation proofs; the fresh kernel check replays the whole XshImpl import closure, including the Mathlib and Aeneas modules it imports\"",
  ]
  Ok([f"        {field}" for field in fields].join(",\n"))
}

## `coverage` with `measured` as the resources of every implementation proof.
export pure with_resources(coverage: Str, measured: Str) -> Result[Str, Error] {
  let parts = divided(coverage)?
  let sections = parts[1].split(RESOURCES)
  let replaced = collect {
    yield sections[0]
    for section in sections[1..] {
      let rest = section.split(RESOURCES_END)
      if rest.len() < 2 { fail "an implementation proof has no closed resources object" }
      yield measured + RESOURCES_END + rest[1..].join(RESOURCES_END)
    }
  }
  Ok(parts[0] + replaced.join(RESOURCES))
}
