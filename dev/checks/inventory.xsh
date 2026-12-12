##! Checks the retained command inventory, `dev/checks/inventory.json`, against repository sources.
##!
##! The pinned upstream feature denominator and the expanded command surface are
##! kept without suite runner reports; native test origins carry behavioral
##! provenance. The inventory is regenerated offline from its own upstream
##! columns, or from a uutils checkout at the pinned commit, and every live
##! implementation, alias, exclusion and native test field is compared.
##!
##!     xsh dev/checks/inventory.xsh -- [--root DIR] [--uutils-root DIR] [--check]
##!
##! Without `--check` the command writes the regenerated inventory.

## The committed inventory, relative to the repository root.
export const MANIFEST = "dev/checks/inventory.json"

const LOCK = "dev/checks/upstream.lock.json"
const ALIASES = "core/aliases.json"
const SURFACE = "dev/checks/surface.json"
const EXCLUSIONS = "core/tests/origins/exclusions.json"
const GENERATOR = "dev/checks/inventory.xsh"
const ENTRY_SET = "feat_os_unix"
const CAPABILITY_SETS: Map[Str] = {feat_require_selinux: "selinux"}

## An inventory that cannot be built or does not match the repository. A
## `PinMismatch` means that the uutils checkout is not at the pinned commit.
export error InventoryError = PinMismatch | Invalid

## One utility of the pinned upstream feature set.
export type UtilityRow = {utility: Str, capability: Str?, xsh_implementation: Str?, present: Bool, native_tests: Str?, uutils_test_count: Int, excluded_tests: List[Str]}
## One command of the expanded Linux surface.
export type SurfaceRow = {command: Str, phase: Str, domain: Str, reference: Str, optional: Bool, xsh_implementation: Str?, present: Bool, native_tests: Str?}
type UpstreamPin = {repository: Str?, commit: Str?, entry_feature_set: Str}
type Totals = {upstream_utilities: Int, in_scope: Int, capability_gated: Int, present: Int, present_in_scope: Int, missing_in_scope: List[Str]}
type SurfaceTotals = {commands: Int, present: Int, optional: Int, missing: List[Str]}
type SurfaceSummary = {totals: SurfaceTotals, commands: List[SurfaceRow]}
## The inventory document.
export type Manifest = {generated_by: Str, upstream: UpstreamPin, totals: Totals, utilities: List[UtilityRow], linux_surface: SurfaceSummary}

## A native test file: its name under `core/tests` and its text.
export type TestSource = {name: Str, text: Str}

type Pin = {repository: Str, commit: Str}
type Lock = {uutils: Pin, denominator: Map[Int]}
type Alias = {name: Str, target: Str}
type AliasFile = {aliases: List[Alias]}
type SurfaceEntry = {command: Str, phase: Str, domain: Str, reference: Str, optional: Bool}
type SurfaceFile = {commands: List[SurfaceEntry]}
type Exclusion = {id: Str, utility: Str}
type ExclusionFile = {tests: List[Exclusion]}
type CommittedRow = {utility: Str, capability: Str?, uutils_test_count: Int}
type Committed = {utilities: List[CommittedRow]}
type CargoManifest = {features: Map[List[Str]]}
type Expansion = {names: List[Str], seen: Set[Str]}
type Upstream = {base: List[Str], gated: Map[Str], test_counts: Map[Int]}

# Patterns that show a native test passing a command name to a runner.
type CommandPatterns = {direct: List[Regex], family_name: Regex}

const LOOP = rx"\bfor\s+(\w+)\s+in\s*\[([^\]]*)\]"
const FAMILY_INVOCATION = rx"\binvoke\(\s*\w+\s*,\s*family\.(?:encode|decode)\b"
const REGEX_META = "\\.+*?()|[]{}^$#&-~"

pure regex_escape(text: Str) -> Str {
  let escaped = [if c in REGEX_META { f"\\{c}" } else { c } for c in text]
  escaped.join("")
}

# Expands a feature set into utility names, those with a `src/uu` crate, in
# first-seen order. `seen` is shared across the whole expansion.
pure expand(features: Map[List[Str]], name: Str, seen: Set[Str], crates: Set[Str]) -> Expansion {
  var names = []
  var visited = seen
  for item in features.get(name) ?? [] {
    # Crate-feature toggles such as "cp/selinux" name no utility.
    continue when "/" in item or item in visited
    visited = visited.add(item)
    if item in crates {
      # Most utilities are optional dependencies; a few (`test`) are features
      # that alias `uu_<name>`. Either way the crate decides.
      names += [item]
    } else if item in features {
      let inner = expand(features, item, visited, crates)
      names += inner.names
      visited = inner.seen
    }
  }
  Expansion(names:, seen: visited)
}

proc upstream_from_tree(uutils_root: Path) [fs, error] -> Result[Upstream, Error] {
  let cargo = toml.decode(fp"{uutils_root}/Cargo.toml".read_text()?)?.require(CargoManifest)?
  # Only names with a src/uu/<name> crate are utilities; this filters out helper
  # features such as "selinux" or "expensive_tests".
  let crate_names = fs.children(fp"{uutils_root}/src/uu")? |> where .kind == "dir" |> map .name |> collect
  let crates = set.from(crate_names)
  let base = expand(cargo.features, ENTRY_SET, set.empty(), crates).names
  var gated: Map[Str] = {}
  for {key: feature_set, value: capability} in CAPABILITY_SETS {
    for util in expand(cargo.features, feature_set, set.empty(), crates).names {
      gated[util] = capability when util not in base
    }
  }
  # Counts #[test] functions per utility in tests/by-util.
  let by_util = fp"{uutils_root}/tests/by-util"
  let test_files = fs.children(by_util)? |> where .kind != "dir" and .name.starts_with("test_") and .name.ends_with(".rs") |> map .name |> sort()
  var test_counts: Map[Int] = {}
  for name in test_files {
    let util = name.byte_slice(5, length: name.byte_len() - 8)
    test_counts[util] = fp"{by_util}/{name}".read_text()?.split("#[test]").len() - 1
  }
  Upstream(base:, gated:, test_counts:)
}

pure upstream_from_manifest(committed: Committed) -> Upstream {
  var gated: Map[Str] = {}
  var test_counts: Map[Int] = {}
  for row in committed.utilities {
    if row.capability != null { gated[row.utility] = row.capability }
    test_counts[row.utility] = row.uutils_test_count
  }
  Upstream(base: [row.utility for row in committed.utilities if row.capability == null], gated:, test_counts:)
}

## The native test files `core/tests/test-*.xsh` under `core`, sorted by name.
export proc test_sources(core: Path) [fs, error] -> Result[List[TestSource], Error] {
  let tests = fp"{core}/tests"
  let names = fs.children(tests)? |> where .kind != "dir" and .name.starts_with("test-") and .name.ends_with(".xsh") |> map .name |> sort()
  [TestSource(name:, text: fp"{tests}/{name}".read_text()?) for name in names]
}

proc command_patterns(util: Str) [error] -> Result[CommandPatterns, Error] {
  let quoted = regex_escape(util)
  CommandPatterns(
    [
      regex.compile(f"\\b(?:run_storage|invoke)\\(\\s*\\w+\\s*,\\s*\"{quoted}\"\\s*[,\\)]")?,
      regex.compile(f"\\bname\\s*:\\s*\"{quoted}\"\\s*[,\\}}]")?,
      regex.compile(f"\\{{\\s*ctx\\.core_dir\\s*\\}}\\s*/\\s*{quoted}\\.xsh\\b")?,
    ],
    regex.compile(f"\\b(?:encode|decode)\\s*:\\s*\"{quoted}\"")?,
  )
}

## Whether a native test source passes the command name `util` to a native
## command runner: directly, through a loop variable over a list of names, or
## as a member of an encode/decode family.
export proc invokes_native_command(util: Str, source: Str) [error] -> Result[Bool, Error] {
  let patterns = command_patterns(util)?
  matches_invocation(util, source, patterns)
}

proc matches_invocation(util: Str, source: Str, patterns: CommandPatterns) [error] -> Result[Bool, Error] {
  # Every pattern needs the quoted name or `NAME.xsh` literally; most sources
  # have neither, and a literal search is much cheaper than the patterns.
  let quoted = f"\"{util}\""
  return false unless quoted in source or f"{util}.xsh" in source
  return true when patterns.direct |> any { |pattern| pattern.matches(source) }
  for found in LOOP.find(source) {
    let listed = LOOP.captures(found.text)
    continue unless quoted in listed[2]
    let variable = listed[1]
    return true when regex.compile(f"\\b(?:run_storage|invoke)\\(\\s*\\w+\\s*,\\s*{variable}\\b")?.matches(source)
    return true when regex.compile(f"\\{{\\s*ctx\\.core_dir\\s*\\}}\\s*/\\s*\\{{\\s*{variable}\\s*\\}}\\.xsh\\b")?.matches(source)
  }
  patterns.family_name.matches(source) and FAMILY_INVOCATION.matches(source)
}

# Whether the byte at `offset` is an ASCII word character or `-`. A byte of a
# non-ASCII character is not one, as for `\w` in XSH regexes.
pure word_byte(text: Str, offset: Int) -> Bool {
  let byte = text.byte_at(offset) ?? 32
  (byte >= 48 and byte <= 57) or (byte >= 65 and byte <= 90) or (byte >= 97 and byte <= 122) or byte == 95 or byte == 45
}

## Counts the mentions of `word` that no word character or `-` touches on
## either side. Word characters are ASCII, as for `\w` in XSH regexes.
export pure word_mentions(word: Str, text: Str) -> Int {
  return 0 when word == ""
  # A rejected mention resumes after the first character of `word`, so that the
  # next search starts on a character boundary.
  let lead = word.byte_at(0) ?? 0
  let step = if lead < 128 { 1 } else if lead < 224 { 2 } else if lead < 240 { 3 } else { 4 }
  var count = 0
  var cursor = 0
  while true {
    let found = text.find(word, start: cursor)
    break when found == null
    let after = found + word.byte_len()
    if word_byte(text, found - 1) or word_byte(text, after) {
      cursor = found + step
    } else {
      count += 1
      cursor = after
    }
  }
  count
}

## The native test file that owns `util`, given its implementation `impl` and
## the native test sources. A file named for the command or its implementation
## wins; then the file that passes the name to a runner most often; then the
## file that mentions the name most often, at least twice. Ties keep the first
## file in name order.
export proc native_tests(util: Str, impl: Str?, sources: List[TestSource]) [error] -> Result[Str?, Error] {
  let names = [source.name for source in sources]
  return f"core/tests/test-{util}.xsh" when f"test-{util}.xsh" in names
  if impl != null {
    # `impl` is always `core/NAME.xsh`.
    let file_name = fp"{impl}".name()
    let base = file_name.byte_slice(0, length: file_name.byte_len() - 4)
    return f"core/tests/test-{base}.xsh" when f"test-{base}.xsh" in names
  }
  # Runner arguments are the strongest family ownership signal. Mentions such
  # as the `mount` field returned by fs.mounts() are a fallback for old family
  # tests without a recognizable runner call.
  let patterns = command_patterns(util)?
  var best_hits = 0
  var best = null
  var invoked_hits = 0
  var invoked = null
  for source in sources {
    continue unless util in source.text
    let hits = word_mentions(util, source.text)
    if (invoked == null or hits > invoked_hits) and matches_invocation(util, source.text, patterns) {
      invoked_hits = hits
      invoked = source.name
    }
    if hits >= 2 and (best == null or hits > best_hits) {
      best_hits = hits
      best = source.name
    }
  }
  return f"core/tests/{invoked}" when invoked != null
  return f"core/tests/{best}" when best != null
  null
}

proc implementation(root: Path, util: Str, aliases: Map[Str]) [fs, error] -> Result[Str?, Error] {
  return f"core/{util}.xsh" when fp"{root}/core/{util}.xsh".exists()
  if util in aliases {
    let target = aliases[util]
    return f"core/{target}.xsh" when fp"{root}/core/{target}.xsh".exists()
  }
  null
}

proc pinned_head(uutils_root: Path) [fs, error] -> Result[Str?, Error] {
  let git = fp"{uutils_root}/.git"
  return null unless git.exists()
  let head = fp"{git}/HEAD".read_text()?.trim()
  guard head.starts_with("ref:") else { return if head == "" { null } else { head } }
  let reference = fp"{git}/{head.fields()[1]}"
  return null unless reference.exists()
  let commit = reference.read_text()?.trim()
  if commit == "" { null } else { commit }
}

## Builds the inventory of the repository at `root`, from the committed
## inventory's upstream columns or, with `uutils_root`, from a uutils checkout
## at the pinned commit. Fails when the denominator differs from the lock.
export proc build(root: Path, uutils_root: Path? = null) [fs, error] -> Result[Manifest, Error] {
  let lock = json.read(fp"{root}/{LOCK}")?.require(Lock)?
  let upstream = if uutils_root != null {
    let head = pinned_head(uutils_root)?
    if head != null and head != lock.uutils.commit {
      return Err(InventoryError.PinMismatch(f"UUTILS_ROOT is at {head}, lock pins {lock.uutils.commit}"))
    }
    upstream_from_tree(uutils_root)?
  } else {
    let committed_file = fp"{root}/{MANIFEST}"
    guard committed_file.exists() else {
      return Err(InventoryError.Invalid(f"{MANIFEST} is missing; run {GENERATOR} with UUTILS_ROOT set"))
    }
    upstream_from_manifest(json.read(committed_file)?.require()?)
  }
  let alias_rows = json.read(fp"{root}/{ALIASES}")?.require(AliasFile)?.aliases
  let aliases = {row.name: row.target for row in alias_rows}
  let exclusions = json.read(fp"{root}/{EXCLUSIONS}")?.require(ExclusionFile)?.tests
  let sources = test_sources(fp"{root}/core")?

  let utilities: List[UtilityRow] = collect {
    for util in [@upstream.base, @upstream.gated.keys()] {
      let impl = implementation(root, util, aliases)?
      let capability: Str? = if util in upstream.gated { upstream.gated[util] } else { null }
      yield UtilityRow(
        utility: util,
        capability:,
        xsh_implementation: impl,
        present: impl != null,
        native_tests: native_tests(util, impl, sources)?,
        uutils_test_count: upstream.test_counts.get(util) ?? 0,
        excluded_tests: [item.id for item in exclusions if item.utility == util] |> sort(),
      )
    }
  }
  let surface: List[SurfaceRow] = collect {
    for entry in json.read(fp"{root}/{SURFACE}")?.require(SurfaceFile)?.commands {
      let impl = implementation(root, entry.command, aliases)?
      yield SurfaceRow(...entry, xsh_implementation: impl, present: impl != null, native_tests: native_tests(entry.command, impl, sources)?)
    }
  }
  let in_scope = utilities |> where .capability == null
  let manifest = Manifest(
    generated_by: GENERATOR,
    upstream: UpstreamPin(repository: lock.uutils.repository, commit: lock.uutils.commit, entry_feature_set: ENTRY_SET),
    totals: Totals(
      upstream_utilities: utilities.len(),
      in_scope: in_scope.len(),
      capability_gated: utilities.len() - in_scope.len(),
      present: utilities |> where .present |> count(),
      present_in_scope: in_scope |> where .present |> count(),
      missing_in_scope: in_scope |> where ! .present |> map .utility |> sort(),
    ),
    utilities:,
    linux_surface: SurfaceSummary(
      SurfaceTotals(
        commands: surface.len(),
        present: surface |> where .present |> count(),
        optional: surface |> where .optional |> count(),
        missing: surface |> where ! .present |> map .command |> sort(),
      ),
      surface,
    ),
  )
  check_denominator(manifest, lock.denominator)
  manifest
}

## Compares the inventory totals with the denominator that the lock pins.
## Surface additions are scope growth and raise the pin deliberately; a drop
## below the pin, or any change in the upstream totals, fails.
export proc check_denominator(manifest: Manifest, pinned: Map[Int]) [error] {
  let totals: Map[Int] = {
    upstream_utilities: manifest.totals.upstream_utilities,
    in_scope: manifest.totals.in_scope,
    capability_gated: manifest.totals.capability_gated,
    present: manifest.totals.present,
    present_in_scope: manifest.totals.present_in_scope,
    surface_commands: manifest.linux_surface.totals.commands,
  }
  for {key, value: pin} in pinned {
    guard key in totals else { return Err(InventoryError.Invalid(f"the lock pins an unknown denominator total {key}")) }
    if key == "surface_commands" {
      guard totals[key] >= pin else { return Err(InventoryError.Invalid(f"denominator shrank: surface_commands is {totals[key]}, lock pins {pin}")) }
    } else if totals[key] != pin {
      return Err(InventoryError.Invalid(f"denominator shrank or grew: {key} is {totals[key]}, lock pins {pin}"))
    }
  }
}

## The inventory as committed: pretty JSON with sorted keys and a final newline.
export pure render(manifest: Manifest) -> Result[Str, Error] {
  json.encode(manifest, pretty: true)? + "\n"
}

## Checks that the committed inventory matches the regenerated one.
export proc check(root: Path, uutils_root: Path? = null) [fs, error] -> Result[Str, Error] {
  let manifest = build(root, uutils_root:)?
  let committed = fp"{root}/{MANIFEST}"
  if ! committed.exists() or committed.read_text()? != render(manifest)? {
    return Err(InventoryError.Invalid(f"{MANIFEST} is stale; rerun xsh {GENERATOR}"))
  }
  f"inventory: {manifest.totals.upstream_utilities} upstream utilities and {manifest.linux_surface.totals.commands} surface commands match {MANIFEST}"
}

## Regenerates the committed inventory.
export proc write(root: Path, uutils_root: Path? = null) [fs, error] {
  fp"{root}/{MANIFEST}".write(render(build(root, uutils_root:)?)?)
}

type Options = {root: Str, uutils_root: Str, check: Bool}

proc main(...argv: List[Str]) [fs, env, error, io] {
  let options: Options = cli.parse(argv, {
    root: {form: "--root PATH", default: "."},
    uutils_root: {form: "--uutils-root PATH", default: ""},
    check: {form: "--check", default: false},
  })?
  let uutils_text = if options.uutils_root == "" { env.get("UUTILS_ROOT") ?? "" } else { options.uutils_root }
  let uutils_root: Path? = if uutils_text == "" { null } else { fp"{uutils_text}".resolve()? }
  let root = fp"{options.root}"
  let outcome = if options.check { check(root, uutils_root:) } else { try { write(root, uutils_root:); "" } }
  match outcome {
    Ok(_) => {}
    Err(InventoryError.PinMismatch {message}) => { eprint $message; exit 2 }
    Err(error) => { eprint $error.message; exit 1 }
  }
}
