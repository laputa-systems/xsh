##! Validates an owned native profiling smoke workload's recorded elapsed-sample receipt.

type Member = {name: Str, bytes: Int, sha256: Str}
type NativeIdentity = {clean_checkout_revision: Str?, translator_sha256: Str, package_members: List[Member]}
type Identity = {source_bundle_kind: Str, source_bundle_sha256: Str, runtime_source_revision: Str?, runtime_binary_sha256: Str?, linux_executable_verified: Bool, native: NativeIdentity}
type Accounting = {direct_leaf_samples: Int, frame_fallback_samples: Int, unattributed_samples: Int, unresolved_frame_samples: Int}
type Site = {name: Str, file: Str, calls: Int, samples: Int, exclusive_ns: Int}
type BoundarySite = {name: Str, calls: Int}
type Boundary = {sites: List[BoundarySite]}
type Completeness = {mode: Str, dropped: Int}
type Execution = {mode: Str, sample_clock: Str, rate_hz: Int, samples: Int, dropped: Int, sample_accounting: Accounting, boundary: Boundary}
type Report = {format: Str, execution_status: Int, complete: Bool, completeness: Completeness, execution: Execution, provenance: Identity, sites: List[Site]}
type Expected = {revision: Str, mode: Str, translator_sha256: Str, binary_sha256: Str, sources_sha256: Str, sources_bytes: Int, limit: Int, rate_hz: Int}

pure matches_name(observed: Str, wanted: Str) -> Bool {
  observed == wanted or observed.ends_with("::" + wanted) or observed.ends_with("." + wanted) or observed.ends_with("/" + wanted)
}

pure dispatch(stderr: Str) -> Result[List[Str], Error] {
  guard stderr.ends_with("\n") else { fail "unterminated native dispatch receipt" }
  let lines = stderr.split("\n")
  var line_index = 0
  collect {
    for line in lines {
      let last = line_index == lines.len() - 1
      line_index += 1
      continue when last and line == ""
      let fields = line.split("\t")
      guard fields.len() == 3 and fields[0] == "xsh-native-dispatch" else { fail f"unexpected workload stderr: {line}" }
      let index = fields[1] as Int
      guard index >= 0 and !fields[2].is_empty() else { fail f"invalid dispatch: {line}" }
      yield fields[2]
    }
  }
}

pure saw(names: List[Str], wanted: Str) -> Bool {
  for name in names { return true when matches_name(name, wanted) }
  false
}

pure valid_hash(hash: Str) -> Bool {
  guard hash.byte_len() == 64 else { return false }
  var i = 0
  while i < 64 {
    let value = hash.byte_at(i) ?? -1
    return false unless (value >= 48 and value <= 57) or (value >= 97 and value <= 102)
    i += 1
  }
  true
}

pure validate(report: Report, expected: Expected, stdout: Str, stderr: Str) -> Result[Unit, Error] {
  guard expected.mode in ["native", "hybrid"] and expected.limit in [1024, 16777216] and expected.rate_hz > 0 and expected.rate_hz <= 10000 else {
    fail "invalid owned fixture invocation"
  }
  guard stdout == f"{expected.limit * 255 / 2}\n{expected.limit * 1023 / 2 + 3}\n" else { fail "incorrect fixed arithmetic checksum" }
  let calls = dispatch(stderr)?
  guard saw(calls, "kernel_a") and saw(calls, "kernel_b") else { fail "missing native kernel dispatch" }
  guard expected.mode != "hybrid" or saw(calls, "hybrid_kernel") else { fail "missing compiled hybrid caller dispatch" }
  let {execution: e, completeness: c, provenance: observed, ..} = report
  guard report.format == "xsht-profile/1" and report.execution_status == 0 and e.mode == expected.mode and c.mode == "sampling" else {
    fail "incorrect report format/status/mode"
  }
  guard e.sample_clock == "elapsed-wall-clock" and e.rate_hz == expected.rate_hz and e.samples > 0 and e.dropped == c.dropped else {
    fail "incorrect sampling clock/rate/totals"
  }
  guard observed.source_bundle_kind == "embedded-source-map" and observed.runtime_source_revision == expected.revision and
    observed.native.clean_checkout_revision == expected.revision and observed.runtime_binary_sha256 == expected.binary_sha256 and
    observed.linux_executable_verified and observed.native.translator_sha256 == expected.translator_sha256 else {
    fail "incorrect observed runtime or translator identity"
  }
  let members = observed.native.package_members
  let names = [m.name for m in members]
  guard "compiled.rs" in names and "image" in names and "sources" in names else { fail "incomplete native package inventory" }
  var previous = ""
  for member in members {
    guard previous < member.name and member.bytes > 0 and valid_hash(member.sha256) and "/" not in member.name else {
      fail "invalid native package member inventory"
    }
    previous = member.name
  }
  let source = members |> where .name == "sources" |> collect
  guard source.len() == 1 and source[0].bytes == expected.sources_bytes and source[0].sha256 == expected.sources_sha256 and
    observed.source_bundle_sha256 == expected.sources_sha256 else { fail "wrong independently observed source bundle" }
  let a = e.sample_accounting
  guard a.direct_leaf_samples >= 0 and a.frame_fallback_samples >= 0 and a.unattributed_samples >= 0 and a.unresolved_frame_samples >= 0 and
    a.unresolved_frame_samples <= e.samples and a.direct_leaf_samples + a.frame_fallback_samples + a.unattributed_samples == e.samples else {
    fail "recorded sample count does not reconcile"
  }
  let period = 1000000000 / expected.rate_hz
  var samples = 0
  for site in report.sites {
    guard site.samples >= 0 and site.exclusive_ns == site.samples * period else { fail "site sample estimate does not reconcile" }
    samples += site.samples
  }
  guard samples == a.direct_leaf_samples + a.frame_fallback_samples else { fail "site sample sum does not reconcile" }
  for name in ["kernel_a", "kernel_b"] {
    let sites = report.sites |> where matches_name(.name, name) |> collect
    guard sites.len() == 1 and sites[0].calls > 0 and sites[0].file.ends_with("kernels.xsh") and sites[0].samples > 0 else {
      fail f"missing qualified sampled kernel site: {name}"
    }
  }
  if expected.mode == "hybrid" {
    guard (e.boundary.sites |> where matches_name(.name, "countdown") and .calls > 0 |> count()) > 0 else {
      fail "missing interpreted recursive boundary"
    }
  }
  guard e.dropped == 0 and report.complete else { fail "recorded sample collection incomplete" }
  guard 10 * (a.frame_fallback_samples + a.unattributed_samples) < e.samples else { fail "non-direct sample attribution inconclusive" }
  Ok(())
}

## Checks a profile wrapper receipt against actual copied artifacts and owned output.
export proc validate_files(argv: List[Str]) -> Result[Unit, Error] {
  guard argv.len() == 10 else {
    fail "usage: report stdout stderr revision mode translator binary sources limit rate"
  }
  let report = json.read(fp"{argv[0]}")?.require(Report)?
  let source = fp"{argv[7]}"
  let expected = Expected(
    revision: argv[3],
    mode: argv[4],
    translator_sha256: hash.sha256(fp"{argv[5]}")?.hex(),
    binary_sha256: hash.sha256(fp"{argv[6]}")?.hex(),
    sources_sha256: hash.sha256(source)?.hex(),
    sources_bytes: fs.stat(source)?.size,
    limit: argv[8] as Int,
    rate_hz: argv[9] as Int,
  )
  validate(report, expected, fp"{argv[1]}".read_text()?, fp"{argv[2]}".read_text()?)
  print "source/binary/dispatch and recorded elapsed-sample receipt qualified; no CPU or performance claim"
}


