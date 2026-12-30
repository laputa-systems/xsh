##! Measures what XSH's native compiler covers of xnet's reachable closure
##! (`dev/n6/native-compile/closure.json`, schema_version 1) entrypoint by
##! entrypoint through `native-lex package [--hybrid]`.
##!
##! Usage:
##!   xsh dev/xnet_closure_compile_report.xsh --repo XNET_ROOT --native-lex PATH \
##!     [--manifest PATH] [--hybrid] [--work DIR] [--top N]
##!
##! `--repo` is the read-only xnet checkout and `--native-lex` the built
##! translator binary. `--manifest` defaults to
##! `<repo>/dev/n6/native-compile/closure.json`. `--work` is the scratch
##! directory for package outputs (default
##! `.work/tmp/xnet-closure-compile-report`), removed for each run's own files
##! before packaging. `--hybrid` also runs the verified-boundary translation
##! (strict is always measured). `--top N` sets how many refused constructs are
##! listed (default 20).
##!
##! Each entrypoint package run receives `XSH_MODULE_PATH=<repo>/src:<repo>` and
##! `XSH_PREPARED_CACHE=off`. The report parses the `interpreted:`, `compiled:`
##! and `boundaries:` lines of `native-lex package` and the `Native` and
##! `BOUNDARIES_<index>` entries of the generated `compiled.rs`. Function names
##! are canonicalized to `<repo-relative path>.<function>` (entrypoint-local
##! functions take the entrypoint's path). Counts are aggregated by qualified
##! function name across entrypoints: per entrypoint, union over the closure,
##! per-module table for the manifest's reachable modules, per-construct
##! counts and the top refused constructs, and the `--hybrid` boundary site
##! totals. A function's classification or boundary count that differs between
##! entrypoints is reported as a conflict.
##!
##! Exit status: 0 every entrypoint packaged; 1 usage/input error or a package
##! run failed.

use fs
use hash

## A report run whose tool output or input could not be understood.
export error ReportError = Invalid(detail: Str)

type ManifestRow = {path: Str, lines: Int, bytes: Int}
type ReportManifest = {schema_version: Int, entrypoints: List[Str], reachable_modules: List[ManifestRow]}
## One function that `native-lex package` refused, with its construct.
export type Refusal = {name: Str, construct: Str}
## The counts and refused functions parsed from `native-lex package` output.
export type PackageOutput = {
  functions: Int,
  compiled: Int,
  interpreted: Int,
  boundary_sites: Int,
  boundary_functions: Int,
  has_compiled: Bool,
  has_boundaries: Bool,
  refusals: List[Refusal],
}
## The covered function names and boundary sites read from `compiled.rs`.
export type CompiledImage = {names: List[Str], boundaries: Map[Int], sites: Int}
type NativeEntry = {name: Str, boundary_ref: Str}
# The translation modes `native-lex package` offers.
enum Mode { Strict, Hybrid }
type Outcome = {
  entry: Str,
  ok: Bool,
  code: Int,
  error: Str,
  functions: Int,
  compiled: Int,
  interpreted: Int,
  boundary_sites: Int,
  boundary_functions: Int,
  compiled_names: List[Str],
  boundary_counts: Map[Int],
  refusals: List[Refusal],
}
type FunctionState = {compiled: Bool, interpreted: Bool, constructs: List[Str], entries: List[Str], boundaries: Int?}
type ConstructCount = {construct: Str, count: Int}
type ModuleSummary = {path: Str, lines: Int, bytes: Int, functions: Int, compiled: Int, interpreted: Int, boundaries: Int}
type RefusalRow = {name: Str, construct: Str, entries: Int}
type ModeReport = {
  mode: Mode,
  outcomes: List[Outcome],
  functions: Int,
  compiled: Int,
  interpreted: Int,
  outside: Int,
  shared: Int,
  classification_conflicts: List[Str],
  boundary_sites: Int,
  boundary_functions: Int,
  boundary_conflicts: List[Str],
  constructs: List[ConstructCount],
  refused: List[RefusalRow],
  modules: List[ModuleSummary],
  failed: Int,
}

pure canonical_name(raw: Str, prefix: Str, entry: Str) -> Str {
  if raw.starts_with(prefix) {
    raw[prefix.byte_len()..]
  } else if raw.starts_with("/") or raw.starts_with("<") {
    raw
  } else {
    f"{entry}.{raw}"
  }
}

pure slash_slug(path: Str) -> Str {
  path.replace("/", with: "_")
}

pure mode_name(mode: Mode) -> Str {
  match mode {
    Strict => "strict"
    Hybrid => "hybrid"
  }
}

pure count_field(text: Str, line: Str) -> Result[Int, Error] {
  if let Ok(value) = text.parse_int() {
    Ok(value)
  } else {
    Err(ReportError.Invalid(detail: f"native-lex package printed a non-numeric count: {line}"))
  }
}

## Parses the lines `native-lex package [--hybrid]` prints on stdout into typed
## counts and refusals. An unrecognized or malformed line is an error.
export pure parse_package_stdout(stdout: Str, prefix: Str, entry: Str) -> Result[PackageOutput, Error] {
  let interpret_marker = "interpreted: "
  let compiled_marker = "compiled: "
  let boundary_marker = "boundaries: "
  var functions = 0
  var compiled = 0
  var boundary_sites = 0
  var boundary_functions = 0
  var has_compiled = false
  var has_boundaries = false
  for line in stdout.split("\n") {
    continue when line == ""
    if line.starts_with(interpret_marker) {
      let rest = line[interpret_marker.byte_len()..]
      if rest.find(": ") == null {
        return Err(ReportError.Invalid(detail: f"interpreted line has no construct separator: {line}"))
      }
    } else if line.starts_with(compiled_marker) {
      if has_compiled { return Err(ReportError.Invalid(detail: f"duplicate compiled line: {line}")) }
      let fields = line[compiled_marker.byte_len()..].split(" ")
      if fields.len() != 4 or fields[1] != "of" or fields[3] != "functions" {
        return Err(ReportError.Invalid(detail: f"malformed compiled line: {line}"))
      }
      compiled = count_field(fields[0], line)?
      functions = count_field(fields[2], line)?
      has_compiled = true
    } else if line.starts_with(boundary_marker) {
      if has_boundaries { return Err(ReportError.Invalid(detail: f"duplicate boundaries line: {line}")) }
      let fields = line[boundary_marker.byte_len()..].split(" ")
      if fields.len() != 5 or fields[1] != "sites" or fields[2] != "in" or fields[4] != "functions" {
        return Err(ReportError.Invalid(detail: f"malformed boundaries line: {line}"))
      }
      boundary_sites = count_field(fields[0], line)?
      boundary_functions = count_field(fields[3], line)?
      has_boundaries = true
    } else {
      return Err(ReportError.Invalid(detail: f"native-lex package printed an unrecognized line: {line}"))
    }
  }
  let refusals: List[Refusal] = collect {
    for line in stdout.split("\n") {
      if line.starts_with(interpret_marker) {
        let rest = line[interpret_marker.byte_len()..]
        let cut = rest.find(": ") ?? 0
        let name = rest[..cut]
        let construct = rest[cut + 2..]
        yield Refusal(name: canonical_name(name, prefix, entry), construct: construct.replace(prefix, with: ""))
      }
    }
  }
  Ok(PackageOutput(
    functions:,
    compiled:,
    interpreted: refusals.len(),
    boundary_sites:,
    boundary_functions:,
    has_compiled:,
    has_boundaries:,
    refusals:,
  ))
}

## Reads the covered function names and per-function boundary counts from the
## `compiled.rs` that `native-lex package` wrote beside the image and sources.
## An unrecognized native entry or boundary table is an error.
export pure parse_compiled(text: Str, prefix: Str, entry: Str) -> Result[CompiledImage, Error] {
  let const_marker = "const BOUNDARIES_"
  let native_marker = "Native { index: "
  let name_marker = "name: \""
  let boundary_marker = "boundaries: "
  var const_counts: Map[Int] = {}
  var open = -1
  var open_count = 0
  for raw in text.split("\n") {
    let line = raw.trim()
    if line.starts_with(const_marker) {
      if open >= 0 { return Err(ReportError.Invalid(detail: f"unterminated boundary table before BOUNDARIES_{open}")) }
      let cut = line.find(":") ?? -1
      if cut < 0 { return Err(ReportError.Invalid(detail: f"malformed boundary table line: {line}")) }
      let parsed = line[const_marker.byte_len()..cut].parse_int()
      let index = if let Ok(index) = parsed {
        index
      } else {
        return Err(ReportError.Invalid(detail: f"malformed boundary table line: {line}"))
      }
      open = index
      open_count = 0
    } else if open >= 0 and line.starts_with("Boundary {") {
      open_count += 1
    } else if open >= 0 and line.starts_with("];") {
      if f"{open}" in const_counts { return Err(ReportError.Invalid(detail: f"duplicate boundary table BOUNDARIES_{open}")) }
      const_counts[f"{open}"] = open_count
      open = -1
    }
    if line.starts_with(native_marker) {
      guard (line.find(name_marker) ?? -1) >= 0 else {
        return Err(ReportError.Invalid(detail: f"native entry has no name: {line}"))
      }
      let boundary_cut = line.find(boundary_marker) ?? -1
      if boundary_cut < 0 { return Err(ReportError.Invalid(detail: f"native entry has no boundaries field: {line}")) }
      let boundary_ref = line[boundary_cut + boundary_marker.byte_len()..].split(" ")[0]
      continue when boundary_ref == "&[]"
      if !boundary_ref.starts_with("BOUNDARIES_") {
        return Err(ReportError.Invalid(detail: f"native entry has an unknown boundary reference: {boundary_ref}"))
      }
      let parsed = boundary_ref[11..].parse_int()
      let table = if let Ok(index) = parsed {
        f"{index}"
      } else {
        return Err(ReportError.Invalid(detail: f"native entry has an unknown boundary reference: {boundary_ref}"))
      }
      if !(table in const_counts) {
        return Err(ReportError.Invalid(detail: f"native entry refers to a missing boundary table: {boundary_ref}"))
      }
    }
  }
  if open >= 0 { return Err(ReportError.Invalid(detail: f"unterminated boundary table BOUNDARIES_{open}")) }
  let entries: List[NativeEntry] = collect {
    for raw in text.split("\n") {
      let line = raw.trim()
      if line.starts_with(native_marker) {
        let cut = line.find(name_marker) ?? 0
        let after = line[cut + name_marker.byte_len()..]
        let end = after.find("\"") ?? after.byte_len()
        let name = canonical_name(after[..end], prefix, entry)
        let boundary_cut = line.find(boundary_marker) ?? 0
        let boundary_ref = line[boundary_cut + boundary_marker.byte_len()..].split(" ")[0]
        yield NativeEntry(name:, boundary_ref:)
      }
    }
  }
  let names = [item.name for item in entries]
  var boundary_counts: Map[Int] = {}
  for item in entries {
    if item.boundary_ref.starts_with("BOUNDARIES_") {
      let index = item.boundary_ref[11..].parse_int() ?? -1
      let sites = const_counts.get(f"{index}") ?? 0
      if sites > 0 { boundary_counts[item.name] = sites }
    }
  }
  var sites = 0
  for count in boundary_counts.values() { sites += count }
  Ok(CompiledImage(names, boundary_counts, sites))
}

proc run_package(
  native_lex: Path,
  repo: Path,
  prefix: Str,
  entry: Str,
  mode: Mode,
  work: Path,
) [fs, process, env, error] -> Result[Outcome, Error] {
  let outdir = work / mode_name(mode) / slash_slug(entry)
  if !outdir.exists() { outdir.mkdir() }
  for name in ["image", "sources", "compiled.rs"] {
    let file = outdir / name
    if file.exists() { file.remove() }
  }
  let entry_path = repo / entry
  let module_path = f"{repo}/src:{repo}"
  let arguments = match mode {
    Strict => ["package", entry_path.display(), outdir.display()]
    Hybrid => ["package", "--hybrid", entry_path.display(), outdir.display()]
  }
  let result = env ({XSH_MODULE_PATH: module_path, XSH_PREPARED_CACHE: "off"}) {
    run.capture --text $native_lex @arguments
  }?
  let code = result.status.shell_code()?
  let ok = result.status.ok
  let output = parse_package_stdout(result.stdout, prefix, entry)?
  let compiled_path = outdir / "compiled.rs"
  let image = if compiled_path.exists() {
    parse_compiled(compiled_path.read_text()?, prefix, entry)?
  } else {
    CompiledImage([], {}, 0)
  }
  if ok {
    let name = mode_name(mode)
    guard output.has_compiled else {
      return Err(ReportError.Invalid(detail: f"{entry} ({name}): package succeeded without a compiled line"))
    }
    if image.names.len() != output.compiled {
      return Err(ReportError.Invalid(detail: f"{entry} ({name}): compiled.rs has {image.names.len()} native entries, package printed {output.compiled}"))
    }
    match mode {
      Hybrid => {
        guard output.has_boundaries else {
          return Err(ReportError.Invalid(detail: f"{entry} ({name}): package succeeded without a boundaries line"))
        }
        if image.sites != output.boundary_sites or image.boundaries.len() != output.boundary_functions {
          return Err(ReportError.Invalid(detail: f"{entry} ({name}): compiled.rs has {image.sites} boundary sites in {image.boundaries.len()} functions, package printed {output.boundary_sites} in {output.boundary_functions}"))
        }
      }
      Strict => {}
    }
  }
  Ok(Outcome(
    entry:,
    ok:,
    code:,
    error: result.stderr.trim(),
    functions: output.functions,
    compiled: output.compiled,
    interpreted: output.interpreted,
    boundary_sites: output.boundary_sites,
    boundary_functions: output.boundary_functions,
    compiled_names: image.names,
    boundary_counts: image.boundaries,
    refusals: output.refusals,
  ))
}

pure construct_counts(states: Map[FunctionState], names: List[Str]) -> List[ConstructCount] {
  var counts: Map[Int] = {}
  for name in names {
    let state = states.get(name) ?? FunctionState(compiled: false, interpreted: false, constructs: [], entries: [], boundaries: null)
    for construct in state.constructs { counts[construct] = (counts.get(construct) ?? 0) + 1 }
  }
  let rows = [ConstructCount(construct, counts[construct]) for construct in counts.keys()]
  rows |> sort-by { .construct } |> sort-by(desc: true) { .count }
}

pure module_of(name: Str, rows: List[ManifestRow]) -> Str {
  var best = ""
  for row in rows {
    if name.starts_with(row.path + ".") and row.path.byte_len() > best.byte_len() { best = row.path }
  }
  if best == "" { "(outside reachable_modules)" } else { best }
}

proc aggregate(mode: Mode, outcomes: List[Outcome], manifest: ReportManifest) -> Result[ModeReport, Error] {
  var states: Map[FunctionState] = {}
  var classification_conflicts = []
  var failed = 0
  let boundary_conflicts: List[Str] = collect {
    for outcome in outcomes {
      if ! outcome.ok { failed += 1 }
      for name in outcome.compiled_names {
        let state = states.get(name) ?? FunctionState(
          compiled: false,
          interpreted: false,
          constructs: [],
          entries: [],
          boundaries: null,
        )
        let entries = if name in state.entries { state.entries } else { [@state.entries, outcome.entry] }
        states[name] = {...state, compiled: true, entries: entries}
      }

      for refusal in outcome.refusals {
        let state = states.get(refusal.name) ?? FunctionState(
          compiled: false,
          interpreted: false,
          constructs: [],
          entries: [],
          boundaries: null,
        )
        let constructs = if refusal.construct in state.constructs {
          state.constructs
        } else {
          [@state.constructs, refusal.construct]
        }
        let entries = if refusal.name in state.entries { state.entries } else { [@state.entries, outcome.entry] }
        states[refusal.name] = {...state, interpreted: true, constructs: constructs, entries: entries}
      }

      for {key: name, value: sites} in outcome.boundary_counts {
        let state = states.get(name) ?? FunctionState(
          compiled: false,
          interpreted: false,
          constructs: [],
          entries: [],
          boundaries: null,
        )
        let entries = if name in state.entries { state.entries } else { [@state.entries, outcome.entry] }
        var boundaries = sites
        if state.boundaries != null {
          let current = state.boundaries
          yield f"{name}: boundary sites {current} and {sites}" when current != sites
          boundaries = if sites > current { sites } else { current }
        }

        states[name] = {...state, entries: entries, boundaries: boundaries}
      }
    }
  }
  let names = states.keys() |> sort()
  var compiled = 0
  var interpreted = 0
  var outside = 0
  var shared = 0
  var boundary_functions = 0
  var boundary_sites = 0
  var refused: List[RefusalRow] = []
  var module_functions: Map[Int] = {}
  var module_compiled: Map[Int] = {}
  var module_interpreted: Map[Int] = {}
  var module_boundaries: Map[Int] = {}
  for name in names {
    let state = states.get(name) ?? FunctionState(compiled: false, interpreted: false, constructs: [], entries: [], boundaries: null)
    if state.compiled and state.interpreted { classification_conflicts += [f"{name}: compiled in some entrypoints and interpreted in others"] }
    if state.compiled { compiled += 1 }
    if state.interpreted { interpreted += 1 }
    if state.entries.len() > 1 { shared += 1 }
    let sites = state.boundaries ?? 0
    if state.boundaries != null {
      boundary_functions += 1
      boundary_sites += sites
    }
    if state.interpreted {
      refused += [RefusalRow(name:, construct: state.constructs.join(" | "), entries: state.entries.len())]
    }
    let owner = module_of(name, manifest.reachable_modules)
    if owner == "(outside reachable_modules)" {
      outside += 1
    } else {
      module_functions[owner] = (module_functions.get(owner) ?? 0) + 1
      if state.compiled { module_compiled[owner] = (module_compiled.get(owner) ?? 0) + 1 }
      if state.interpreted { module_interpreted[owner] = (module_interpreted.get(owner) ?? 0) + 1 }
      module_boundaries[owner] = (module_boundaries.get(owner) ?? 0) + sites
    }
  }
  let constructs = construct_counts(states, names)
  let modules = [ModuleSummary(
    ...row,
    functions: module_functions.get(row.path) ?? 0,
    compiled: module_compiled.get(row.path) ?? 0,
    interpreted: module_interpreted.get(row.path) ?? 0,
    boundaries: module_boundaries.get(row.path) ?? 0,
  ) for row in manifest.reachable_modules]
  Ok(ModeReport(
    mode:,
    outcomes:,
    functions: names.len(),
    compiled:,
    interpreted:,
    outside:,
    shared:,
    classification_conflicts:,
    boundary_sites:,
    boundary_functions:,
    boundary_conflicts:,
    constructs:,
    refused:,
    modules:,
    failed:,
  ))
}

type Options = {repo: Str, native_lex: Str, manifest: Str, hybrid: Bool, work: Str, top: Int}

proc main(...argv: List[Str]) [fs, process, env, error, io] {
  let options: Options = cli.parse(argv, {
    repo: {form: "--repo DIR", default: ""},
    native_lex: {form: "--native-lex PATH", default: ""},
    manifest: {form: "--manifest PATH", default: ""},
    hybrid: {form: "--hybrid", default: false},
    work: {form: "--work DIR", default: ".work/tmp/xnet-closure-compile-report"},
    top: {form: "--top N", default: 20},
  })?
  guard options.repo != "" else { eprint "xnet-compile-report: --repo DIR is required"; exit 2 }
  guard options.native_lex != "" else { eprint "xnet-compile-report: --native-lex PATH is required"; exit 2 }
  let repo = fp"{options.repo}".resolve() ?? { |error| eprint f"xnet-compile-report: --repo: {error.message}"; exit 2 }
  guard repo.is_dir() else { eprint f"xnet-compile-report: --repo is not a directory: {repo}"; exit 2 }
  let native_lex = fp"{options.native_lex}".resolve() ?? { |error| eprint f"xnet-compile-report: --native-lex: {error.message}"; exit 2 }
  let native_lex_bytes = fs.stat(native_lex)?.size
  let manifest_path = if options.manifest != "" { fp"{options.manifest}" } else { repo / "dev/n6/native-compile/closure.json" }
  guard manifest_path.exists() else { eprint f"xnet-compile-report: manifest not found: {manifest_path}"; exit 2 }
  let manifest_text = manifest_path.read_text()?
  let manifest = match json.decode(manifest_text) {
    Ok(value) => value.require(ReportManifest) ?? { |error| eprint f"xnet-compile-report: manifest: {error.message}"; exit 2 }
    Err(error) => { eprint f"xnet-compile-report: manifest: {error.message}"; exit 2 }
  }
  guard manifest.schema_version == 1 else {
    eprint f"xnet-compile-report: manifest schema_version: expected 1, found {manifest.schema_version}"
    exit 2
  }
  guard !manifest.entrypoints.is_empty() else { eprint "xnet-compile-report: manifest has no entrypoints"; exit 2 }
  guard options.top >= 1 else { eprint "xnet-compile-report: --top must be at least 1"; exit 2 }
  let native_lex_sha = hash.sha256(native_lex)?.hex()
  let work = fp"{options.work}"
  if !work.exists() { work.mkdir() }
  let prefix = f"{repo}/"
  let modes = if options.hybrid { [Strict, Hybrid] } else { [Strict] }
  let reports: List[ModeReport] = collect {
    for mode in modes {
      var outcomes: List[Outcome] = [
        run_package(native_lex, repo, prefix, entry, mode, work)?
        for entry in manifest.entrypoints
      ]
      yield aggregate(mode, outcomes, manifest)?
    }
  }
  let sha = hash.sha256(manifest_path)?.hex()
  print "xnet-native-compile-report schema=1"
  print f"manifest={manifest_path} manifest_sha256={sha} manifest_entrypoints={manifest.entrypoints.len()} manifest_reachable_modules={manifest.reachable_modules.len()}"
  print f"native_lex={native_lex} native_lex_bytes={native_lex_bytes} native_lex_sha256={native_lex_sha}"
  print f"module_path={repo}/src:{repo}"
  let mode_names = [mode_name(mode) for mode in modes]
  print f"modes={mode_names.join(",")} top={options.top}"
  for report in reports {
    let report_mode = mode_name(report.mode)
    print f"## mode {report_mode}"
    for outcome in report.outcomes {
      print f"entrypoint path={outcome.entry} mode={report_mode} ok={outcome.ok} code={outcome.code} functions={outcome.functions} compiled={outcome.compiled} interpreted={outcome.interpreted} boundaries={outcome.boundary_sites} boundary_functions={outcome.boundary_functions}"
      if !outcome.ok {
        print f"failure path={outcome.entry} mode={report_mode} code={outcome.code} message={outcome.error.replace("\n", with: "; ")}"
      }
    }
    print f"union functions={report.functions} compiled={report.compiled} interpreted={report.interpreted} outside={report.outside} shared={report.shared} classification_conflicts={report.classification_conflicts.len()} failed={report.failed}"
    if report.mode == Hybrid {
      print f"boundaries sites={report.boundary_sites} functions={report.boundary_functions} conflicts={report.boundary_conflicts.len()}"
    }
    print f"constructs distinct={report.constructs.len()} shown={options.top}"
    for row in report.constructs |> take(options.top) {
      print f"construct count={row.count} {row.construct}"
    }
    print "modules:"
    for row in report.modules {
      print f"module path={row.path} lines={row.lines} bytes={row.bytes} functions={row.functions} compiled={row.compiled} interpreted={row.interpreted} boundaries={row.boundaries}"
    }
    print f"refused functions={report.refused.len()}"
    for row in report.refused {
      print f"refused {row.name} | {row.construct} | entrypoints={row.entries}"
    }
    for conflict in report.classification_conflicts { print f"conflict classification {conflict}" }
    for conflict in report.boundary_conflicts { print f"conflict boundary {conflict}" }
  }
  let failures = reports |> map { .failed } |> sum()
  if failures > 0 { exit 1 }
}
