##! Checks xnet's reachable-closure manifest (`dev/n6/native-compile/closure.json`) against the XSH runtime surface and, with a repository root, the xnet tree.
##!
##! Usage:
##!   xsh dev/xnet_closure.xsh --manifest PATH [--repo XNET_ROOT] [--xsht PATH]
##!
##! `--manifest PATH` reads an xnet closure manifest with `schema_version: 1`
##! and reports entrypoints, pending entrypoints, reachable and unreachable
##! modules with their lines and bytes, `xsh_modules` with per-module symbol
##! counts, and `xsh_method_calls`. It fails (exit 1, one `drift:` line each)
##! on a bad schema version, an empty generator, unsorted or duplicate lists,
##! paths outside `src/*.xsh`, an entrypoint or `used_by` path outside the
##! reachable set, recomputed totals that differ from `totals`, or a runtime
##! module, symbol or method name the XSH registry does not know.
##!
##! Runtime-surface checks read `xsht api summary --format jsonl` (from
##! `--xsht PATH`, default `xsht` on PATH): every `xsh_modules[].name` must be
##! a standard XSH module; every symbol member must be a function of that
##! module or a method of a standard receiver (a method member is printed as
##! a `note:`, not a drift); every `xsh_method_calls[].name` must be a
##! receiver method or a standard module function (a module function is a
##! `note:`). Manifest texts are textual over-approximations, so those notes
##! record names that resolve on the runtime surface outside the manifest's
##! namespace.
##!
##! `--repo XNET_ROOT` additionally checks every listed module file under the
##! xnet root: it must exist, and its byte size and line count must equal the
##! manifest row. Each reachable module's top-level `use` statements must name
##! either a reachable local module or a standard module listed in
##! `xsh_modules`; pending entrypoints must not exist on disk.
##!
##! Exit status: 0 matching manifest (summary on stdout); 1 manifest or tree
##! drift (drift list on stderr); 2 usage or surface-loading error.

use bytes
use fs
use hash

## A closure check that could not be performed because its input or registry
## surface could not be read.
export error ClosureError = Invalid(detail: Str)

## One module row of the closure manifest.
export type ModuleRow = {path: Str, lines: Int, bytes: Int}

## One section total of the closure manifest.
export type Totals = {modules: Int, lines: Int, bytes: Int}

## The reachable, unreachable and combined totals.
export type ManifestTotals = {reachable: Totals, unreachable: Totals, all: Totals}

## One XSH standard module the reachable closure uses.
export type Capability = {name: Str, symbols: List[Str], used_by: List[Str]}

## One method name the reachable closure uses.
export type MethodCall = {name: Str, used_by: List[Str]}

## The xnet closure manifest (schema_version 1); unknown fields are ignored.
export type Manifest = {
  schema_version: Int,
  generator: Str,
  entrypoints: List[Str],
  pending_entrypoints: List[Str],
  reachable_modules: List[ModuleRow],
  unreachable_modules: List[ModuleRow],
  xsh_modules: List[Capability],
  xsh_method_calls: List[MethodCall],
  totals: ManifestTotals,
}

## The XSH runtime surface read from `xsht api summary --format jsonl`.
export type Surface = {
  modules: Map[List[Str]],
  methods: Map[List[Str]],
  function_modules: Map[List[Str]],
  receivers: Int,
  functions: Int,
  methods_count: Int,
}

## The counts of a checked manifest.
export type Info = {
  schema_version: Int,
  generator: Str,
  entrypoints: Int,
  pending: Int,
  reachable_modules: Int,
  reachable_lines: Int,
  reachable_bytes: Int,
  unreachable_modules: Int,
  unreachable_lines: Int,
  unreachable_bytes: Int,
  xsh_modules: Int,
  xsh_symbols: Int,
  xsh_method_calls: Int,
  surface_modules: Int,
  surface_functions: Int,
  surface_methods: Int,
  files_checked: Int,
}

## The result of checking a manifest: drift items, non-failing surface notes,
## the decoded manifest and its counts.
export type Checked = {drifts: List[Str], notes: List[Str], manifest: Manifest?, info: Info?}

type RegistryFunction = {name: Str, overloads: Int}
type RegistryModule = {name: Str, functions: List[RegistryFunction]}
type RegistryMethod = {name: Str, overloads: Int}
type RegistryReceiver = {name: Str, methods: List[RegistryMethod]}
type RegistrySummary = {schema_version: Int, modules: List[RegistryModule], method_receivers: List[RegistryReceiver]}
type DriftNotes = {drifts: List[Str], notes: List[Str]}
type FileCheck = {drifts: List[Str], texts: Map[Str], files: Int}

## The line count convention of the xnet manifest: newline-terminated lines.
export pure count_lines(text: Str) -> Int {
  let parts = text.split("\n")
  if text.ends_with("\n") { parts.len() - 1 } else { parts.len() }
}

pure sorted_unique(items: List[Str]) -> List[Str] {
  items |> unique-by { . } |> sort()
}

## Parses `xsht api summary --format jsonl` into the runtime surface.
export pure parse_surface(text: Str) -> Result[Surface, Error] {
  let decoded = json.decode(text)?
  let registry = decoded.require(RegistrySummary)?
  guard registry.schema_version == 1 else {
    return Err(ClosureError.Invalid(detail: f"xsht api summary schema_version: expected 1, found {registry.schema_version}"))
  }
  var modules: Map[List[Str]] = {}
  var function_modules: Map[List[Str]] = {}
  var functions = 0
  for module in registry.modules {
    let names = [function.name for function in module.functions] |> sort()
    modules[module.name] = names
    functions += names.len()
    for name in names {
      let owners = function_modules.get(name) ?? []
      function_modules[name] = sorted_unique([@owners, module.name])
    }
  }
  var methods: Map[List[Str]] = {}
  var methods_count = 0
  for receiver in registry.method_receivers {
    for method in receiver.methods {
      # Constructor entries are named `constructor -> module.function`; the
      # function itself is already a module function.
      continue when method.name.starts_with("constructor -> ")
      if !(method.name in methods) { methods_count += 1 }
      let owners = methods.get(method.name) ?? []
      methods[method.name] = sorted_unique([@owners, receiver.name])
    }
  }
  Ok(Surface(
    modules:,
    methods:,
    function_modules:,
    receivers: registry.method_receivers.len(),
    functions:,
    methods_count:,
  ))
}

## Loads the runtime surface from `xsht api summary --format jsonl`.
export proc load_surface(xsht: Str) [process, error] -> Result[Surface, Error] {
  let result = run.capture --text $xsht api summary --format jsonl
  guard result.status.ok else {
    return Err(ClosureError.Invalid(detail: f"{xsht} api summary failed: {result.stderr.trim()}"))
  }
  parse_surface(result.stdout)
}

## Decodes a closure manifest; a decode or schema error names the field.
export pure decode_manifest(text: Str) -> Result[Manifest, Error] {
  let decoded = json.decode(text)?
  decoded.require()
}

pure duplicate_drifts(label: Str, items: List[Str]) -> List[Str] {
  var found = []
  var seen: Set[Str] = set.empty()
  for item in items {
    if item in seen {
      let drift = f"{label}: duplicate entry {item}"
      if drift not in found { found += [drift] }
    } else {
      seen = seen.add(item)
    }
  }
  found
}

pure order_drifts(label: Str, items: List[Str]) -> List[Str] {
  if items == (items |> sort()) { [] } else { [f"{label}: entries are not sorted"] }
}

pure valid_module_path(path: Str) -> Bool {
  path.starts_with("src/") and path.ends_with(".xsh") and !path.starts_with("/") and !(".." in path.split("/"))
}

pure row_drifts(label: Str, rows: List[ModuleRow]) -> List[Str] {
  let paths = [row.path for row in rows]
  let drifts: List[Str] = collect {
    yield @duplicate_drifts(f"{label}.path", paths)
    yield @order_drifts(label, paths)
    for row in rows {
      yield f"{label}: invalid module path {row.path}" unless valid_module_path(row.path)
      yield f"{label}: {row.path} has negative lines {row.lines}" when row.lines < 0
      yield f"{label}: {row.path} has negative bytes {row.bytes}" when row.bytes < 0
    }
  }
  drifts
}

pure sum_lines(rows: List[ModuleRow]) -> Int {
  var total = 0
  for row in rows { total += row.lines }
  total
}

pure sum_bytes(rows: List[ModuleRow]) -> Int {
  var total = 0
  for row in rows { total += row.bytes }
  total
}

pure total_drifts(label: Str, expected: Totals, modules: Int, lines: Int, bytes: Int) -> List[Str] {
  let drifts: List[Str] = collect {
    if expected.modules != modules {
      yield f"totals.{label}.modules: manifest {expected.modules}, recomputed {modules}"
    }

    if expected.lines != lines { yield f"totals.{label}.lines: manifest {expected.lines}, recomputed {lines}" }
    if expected.bytes != bytes { yield f"totals.{label}.bytes: manifest {expected.bytes}, recomputed {bytes}" }
  }
  drifts
}

proc capability_drifts(manifest: Manifest, surface: Surface, reachable: Set[Str]) -> DriftNotes {
  var drifts = []
  var notes = []
  let names = [module.name for module in manifest.xsh_modules]
  drifts += duplicate_drifts("xsh_modules.name", names)
  drifts += order_drifts("xsh_modules", names)
  for module in manifest.xsh_modules {
    if !(module.name in surface.modules) { drifts += [f"xsh_modules: unknown runtime module {module.name}"] }
    drifts += duplicate_drifts(f"xsh_modules.{module.name}.symbols", module.symbols)
    drifts += order_drifts(f"xsh_modules.{module.name}.symbols", module.symbols)
    drifts += duplicate_drifts(f"xsh_modules.{module.name}.used_by", module.used_by)
    drifts += order_drifts(f"xsh_modules.{module.name}.used_by", module.used_by)
    for user in module.used_by {
      if !(user in reachable) { drifts += [f"xsh_modules.{module.name}.used_by: {user} is not a reachable module"] }
    }
    let functions = surface.modules.get(module.name) ?? []
    let prefix = module.name + "."
    for symbol in module.symbols {
      guard symbol.starts_with(prefix) else {
        drifts += [f"xsh_modules.{module.name}.symbols: {symbol} is not qualified by {prefix}"]
        continue
      }
      let member = symbol[prefix.byte_len()..]
      continue when member in functions
      if member in surface.methods {
        let receivers = surface.methods.get(member) ?? []
        notes += [
          f"xsh_modules.{module.name}.symbols: {symbol} is not a {module.name} function; {member} is a method on {receivers.join(",")}",
        ]
      } else {
        drifts += [f"xsh_modules.{module.name}.symbols: unknown XSH runtime symbol {symbol}"]
      }
    }
  }
  DriftNotes(drifts:, notes:)
}

proc method_drifts(manifest: Manifest, surface: Surface, reachable: Set[Str]) -> DriftNotes {
  var drifts = []
  var notes = []
  let names = [call.name for call in manifest.xsh_method_calls]
  drifts += duplicate_drifts("xsh_method_calls.name", names)
  drifts += order_drifts("xsh_method_calls", names)
  for call in manifest.xsh_method_calls {
    drifts += duplicate_drifts(f"xsh_method_calls.{call.name}.used_by", call.used_by)
    drifts += order_drifts(f"xsh_method_calls.{call.name}.used_by", call.used_by)
    for user in call.used_by {
      if !(user in reachable) { drifts += [f"xsh_method_calls.{call.name}.used_by: {user} is not a reachable module"] }
    }
    continue when call.name in surface.methods
    if call.name in surface.function_modules {
      let owners = surface.function_modules.get(call.name) ?? []
      let qualified = [f"{owner}.{call.name}" for owner in owners]
      notes += [
        f"xsh_method_calls: {call.name} is not a receiver method; it is a module function ({qualified.join(",")})",
      ]
    } else {
      drifts += [f"xsh_method_calls: unknown XSH runtime method {call.name}"]
    }
  }
  DriftNotes(drifts:, notes:)
}

## Checks a decoded manifest against its own consistency rules and the XSH
## runtime surface. It reads no files.
export proc validate(manifest: Manifest, surface: Surface) [error] -> Result[Checked, Error] {
  var drifts = []
  var notes = []
  if manifest.schema_version != 1 { drifts += [f"schema_version: expected 1, found {manifest.schema_version}"] }
  if manifest.generator.trim() == "" { drifts += ["generator: empty"] }

  drifts += row_drifts("reachable_modules", manifest.reachable_modules)
  drifts += row_drifts("unreachable_modules", manifest.unreachable_modules)
  let {reachable_modules: reachable_rows, unreachable_modules: unreachable_rows, ..} = manifest
  let reachable_paths = [row.path for row in reachable_rows]
  let unreachable_paths = [row.path for row in unreachable_rows]
  let reachable: Set[Str] = set.from(reachable_paths)
  let unreachable: Set[Str] = set.from(unreachable_paths)
  for path in unreachable_paths {
    if path in reachable { drifts += [f"unreachable_modules: {path} also appears in reachable_modules"] }
  }

  let reachable_lines = sum_lines(reachable_rows)
  let reachable_bytes = sum_bytes(reachable_rows)
  let unreachable_lines = sum_lines(unreachable_rows)
  let unreachable_bytes = sum_bytes(unreachable_rows)
  drifts += total_drifts("reachable", manifest.totals.reachable, reachable_rows.len(), reachable_lines, reachable_bytes)
  drifts += total_drifts("unreachable", manifest.totals.unreachable, unreachable_rows.len(), unreachable_lines, unreachable_bytes)
  drifts += total_drifts(
    "all",
    manifest.totals.all,
    reachable_rows.len() + unreachable_rows.len(),
    reachable_lines + unreachable_lines,
    reachable_bytes + unreachable_bytes,
  )

  drifts += duplicate_drifts("entrypoints", manifest.entrypoints)
  drifts += order_drifts("entrypoints", manifest.entrypoints)
  if manifest.entrypoints.is_empty() { drifts += ["entrypoints: empty"] }
  for entry in manifest.entrypoints {
    if !valid_module_path(entry) { drifts += [f"entrypoints: invalid module path {entry}"] }
    if !(entry in reachable) { drifts += [f"entrypoints: {entry} is not in reachable_modules"] }
    if entry in unreachable { drifts += [f"entrypoints: {entry} is in unreachable_modules"] }
  }
  drifts += duplicate_drifts("pending_entrypoints", manifest.pending_entrypoints)
  drifts += order_drifts("pending_entrypoints", manifest.pending_entrypoints)
  for entry in manifest.pending_entrypoints {
    if !valid_module_path(entry) { drifts += [f"pending_entrypoints: invalid module path {entry}"] }
    if entry in reachable { drifts += [f"pending_entrypoints: {entry} is in reachable_modules"] }
    if entry in manifest.entrypoints { drifts += [f"pending_entrypoints: {entry} is also an entrypoint"] }
  }

  let capabilities = capability_drifts(manifest, surface, reachable)
  drifts += capabilities.drifts
  notes += capabilities.notes
  let methods = method_drifts(manifest, surface, reachable)
  drifts += methods.drifts
  notes += methods.notes

  let symbols = [module.symbols.len() for module in manifest.xsh_modules] |> sum()
  Ok(Checked(
    drifts:,
    notes:,
    manifest:,
    info: Info(
      schema_version: manifest.schema_version,
      generator: manifest.generator,
      entrypoints: manifest.entrypoints.len(),
      pending: manifest.pending_entrypoints.len(),
      reachable_modules: reachable_rows.len(),
      reachable_lines:,
      reachable_bytes:,
      unreachable_modules: unreachable_rows.len(),
      unreachable_lines:,
      unreachable_bytes:,
      xsh_modules: manifest.xsh_modules.len(),
      xsh_symbols: symbols,
      xsh_method_calls: manifest.xsh_method_calls.len(),
      surface_modules: surface.modules.len(),
      surface_functions: surface.functions,
      surface_methods: surface.methods_count,
      files_checked: 0,
    ),
  ))
}

proc file_drifts(root: Path, label: Str, rows: List[ModuleRow]) [fs, error] -> Result[FileCheck, Error] {
  var texts: Map[Str] = {}
  var files = 0
  let drifts: List[Str] = collect {
    for row in rows {
      let file = root / row.path
      if !file.exists() {
        yield f"{label}: missing file {row.path} under {root}"
        continue
      }
      let size = fs.stat(file)?.size
      let text = file.read_text()?
      let lines = count_lines(text)
      files += 1
      texts[row.path] = text
      if size != row.bytes { yield f"{label}: {row.path} bytes: manifest {row.bytes}, file {size}" }
      if lines != row.lines { yield f"{label}: {row.path} lines: manifest {row.lines}, file {lines}" }
    }
  }
  Ok(FileCheck(drifts, texts, files))
}

proc import_drifts(
  root: Path,
  manifest: Manifest,
  surface: Surface,
  rows: List[ModuleRow],
  texts: Map[Str],
) [fs, error] -> Result[List[Str], Error] {
  let reachable: Set[Str] = set.from([row.path for row in manifest.reachable_modules])
  let capabilities: Set[Str] = set.from([module.name for module in manifest.xsh_modules])
  let drifts: List[Str] = collect {
    for row in rows {
      let text = texts.get(row.path) ?? ""
      for line in text.split("\n") {
        guard line.starts_with("use ") else { continue }
        let fields = [field for field in line[4..].split(" ") if field != ""]
        continue when fields.is_empty()
        let name = fields[0]
        let candidate = f"src/{name.split(".").join("/")}.xsh"
        let local = (root / candidate).exists()?
        if local {
          if !(candidate in reachable) {
            yield f"imports: {row.path} uses {name} ({candidate}), which is not in reachable_modules"
          }
        } else if !(name in capabilities) {
          if name in surface.modules {
            yield f"imports: {row.path} uses standard module {name}, which is missing from xsh_modules"
          } else {
            yield f"imports: {row.path} uses unknown module {name}"
          }
        }
      }
    }
  }
  drifts
}

## Checks every manifest row against the xnet tree under `root` and checks
## that reachable modules import only reachable or listed standard modules.
export proc validate_files(root: Path, manifest: Manifest, surface: Surface, checked: Checked) [fs, error] -> Result[Checked, Error] {
  var drifts = checked.drifts
  var notes = checked.notes
  let reachable = file_drifts(root, "reachable_modules", manifest.reachable_modules)?
  drifts += reachable.drifts
  let unreachable = file_drifts(root, "unreachable_modules", manifest.unreachable_modules)?
  drifts += unreachable.drifts
  drifts += import_drifts(root, manifest, surface, manifest.reachable_modules, reachable.texts)?
  for entry in manifest.pending_entrypoints {
    if (root / entry).exists() { drifts += [f"pending_entrypoints: {entry} exists under {root}"] }
  }
  let files = reachable.files + unreachable.files
  let info: Info? = if let current = checked.info { {...current, files_checked: files} } else { null }
  Ok(Checked(drifts:, notes:, manifest: checked.manifest, info:))
}

## The short summary printed on a matching manifest.
export proc summary(manifest_path: Path, manifest: Manifest, checked: Checked) [fs, error] -> Result[List[Str], Error] {
  guard let info = checked.info else {
    return Err(ClosureError.Invalid(detail: "manifest has no summary"))
  }
  let sha = hash.sha256(manifest_path)?.hex()
  var lines = [
    f"xnet-closure ok manifest={manifest_path} sha256={sha} schema_version={info.schema_version} generator={info.generator} entrypoints={info.entrypoints} pending={info.pending} reachable_modules={info.reachable_modules} reachable_lines={info.reachable_lines} reachable_bytes={info.reachable_bytes} unreachable_modules={info.unreachable_modules} unreachable_lines={info.unreachable_lines} unreachable_bytes={info.unreachable_bytes} xsh_modules={info.xsh_modules} xsh_symbols={info.xsh_symbols} xsh_method_calls={info.xsh_method_calls} surface_modules={info.surface_modules} surface_functions={info.surface_functions} surface_methods={info.surface_methods} files_checked={info.files_checked}",
  ]
  let symbol_counts = [f"{module.name}={module.symbols.len()}" for module in manifest.xsh_modules]
  lines += [f"xsh_modules: {symbol_counts.join(" ")}"]
  lines += [f"entrypoints: {manifest.entrypoints.join(" ")}"]
  let pending = if manifest.pending_entrypoints.is_empty() { "none" } else { manifest.pending_entrypoints.join(" ") }
  lines += [f"pending_entrypoints: {pending}"]
  Ok(lines)
}

type Options = {manifest: Str, repo: Str, xsht: Str}

proc main(...argv: List[Str]) [fs, process, env, error, io] {
  let options: Options = cli.parse(argv, {
    manifest: {form: "--manifest FILE", default: ""},
    repo: {form: "--repo DIR", default: ""},
    xsht: {form: "--xsht PATH", default: "xsht"},
  })?
  guard options.manifest != "" else { eprint "xnet-closure: --manifest FILE is required"; exit 2 }
  let manifest_path = fp"{options.manifest}"
  guard manifest_path.exists() else { eprint f"xnet-closure: manifest not found: {manifest_path}"; exit 2 }
  let text = manifest_path.read_text() ?? { |error| eprint f"xnet-closure: cannot read {manifest_path}: {error.message}"; exit 2 }
  let surface = load_surface(options.xsht) ?? { |error| eprint f"xnet-closure: {error.message}"; exit 2 }
  let manifest = decode_manifest(text) ?? { |error|
    eprint f"drift: manifest: {error.message}"
    eprint "xnet-closure: 1 drift items"
    exit 1
  }
  var checked = validate(manifest, surface)?
  if options.repo != "" {
    let root = fp"{options.repo}"
    guard root.is_dir() else { eprint f"xnet-closure: --repo is not a directory: {root}"; exit 2 }
    checked = validate_files(root, manifest, surface, checked)?
  }
  if !checked.drifts.is_empty() {
    for drift in checked.drifts { eprint f"drift: {drift}" }
    eprint f"xnet-closure: {checked.drifts.len()} drift items"
    exit 1
  }
  for note in checked.notes { eprint f"note: {note}" }
  for line in summary(manifest_path, manifest, checked)? { print $line }
}
