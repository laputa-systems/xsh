##! The selective benchmark registry behind `cargo dev bench`.
##!
##! Each registry row names a workload, its tier, area and the commands that
##! run it. A selection takes a tier ceiling, workloads, an area and skips;
##! `--dry-run` prints the commands, `--check` runs the preflight only, and a
##! run writes each workload's log and result under `.work/bench/RUN/` with a
##! `summary.json`. Qualified workloads are judged against
##! `dev/performance/anchors.json`, which `--write-anchors` records.
##!
##! Several rows still run other lanes' Python harnesses
##! (`bench/consolidation/run.py`, `bench/stdlib-port/run.py` and the
##! consolidation harness unit tests) as external commands.
use performance.qualified_bench as qualified

## The tiers, from the cheapest to the most expensive.
export const tiers = ["edit", "change", "scenario", "full"]

## One benchmark workload.
export type Row = {name: Str, tier: Str, area: Str, purpose: Str, cost: Str}

## Every workload, in run order.
export const registry: List[Row] = [
  Row(
    name: "harness-tests",
    tier: "edit",
    area: "harness",
    purpose: "benchmark accounting and parity contracts",
    cost: "estimated 30s",
  ),
  Row(
    name: "consolidation-startup",
    tier: "change",
    area: "startup",
    purpose: "fresh process startup and output parity",
    cost: "estimated 1m",
  ),
  Row(
    name: "stdlib-cold",
    tier: "change",
    area: "stdlib",
    purpose: "cold script and reference parity",
    cost: "estimated 1m",
  ),
  Row(
    name: "tree-memory",
    tier: "scenario",
    area: "memory",
    purpose: "pipeline tree peak and exact output",
    cost: "estimated 1m",
  ),
  Row(
    name: "tooling-check",
    tier: "scenario",
    area: "tooling",
    purpose: "fixed corpus check throughput and findings",
    cost: "estimated 5m",
  ),
  Row(
    name: "tooling-lint",
    tier: "scenario",
    area: "tooling",
    purpose: "fixed corpus lint throughput and findings",
    cost: "estimated 5m",
  ),
  Row(
    name: "artifact-size",
    tier: "scenario",
    area: "artifacts",
    purpose: "release product bytes and ELF completeness",
    cost: "estimated 1m",
  ),
  Row(
    name: "consolidation-pipeline",
    tier: "scenario",
    area: "pipeline",
    purpose: "stream transformation and output parity",
    cost: "estimated 10m",
  ),
  Row(
    name: "consolidation-spawn",
    tier: "scenario",
    area: "process",
    purpose: "sequential process creation and output parity",
    cost: "estimated 10m",
  ),
  Row(
    name: "consolidation-directory",
    tier: "scenario",
    area: "filesystem",
    purpose: "directory traversal and output parity",
    cost: "estimated 10m",
  ),
  Row(
    name: "consolidation-json",
    tier: "scenario",
    area: "json",
    purpose: "JSON processing and output parity",
    cost: "estimated 10m",
  ),
  Row(
    name: "legacy-fast",
    tier: "scenario",
    area: "allocation",
    purpose: "xshi allocation baseline",
    cost: "estimated 10m",
  ),
  Row(
    name: "legacy-syscalls",
    tier: "scenario",
    area: "syscalls",
    purpose: "xshi syscall diagnostic",
    cost: "estimated 10m",
  ),
  Row(
    name: "consolidation-full",
    tier: "full",
    area: "comparative",
    purpose: "all comparative workloads and full samples",
    cost: "estimated 1h",
  ),
  Row(
    name: "stdlib-full",
    tier: "full",
    area: "stdlib",
    purpose: "all host standard-library workloads",
    cost: "estimated 1h",
  ),
  Row(
    name: "legacy-baseline",
    tier: "full",
    area: "runtime",
    purpose: "complete xshi latency baseline",
    cost: "estimated 1h",
  ),
]

## The workloads that `qualified_bench.xsh` measures and anchors judge.
export const qualified_workloads = ["tree-memory", "tooling-check", "tooling-lint", "artifact-size"]

## The comparative overlay image the consolidation workloads run in.
export const comparative_image = "xsh-comparative:consolidation"

## The native test file that the `harness-tests` workload runs.
export const native_tests = "dev/tests/test-bench.xsh"

## Parsed `cargo dev bench` options. An empty `tier` or `area` is unset.
export type Options = {
  list: Bool,
  check: Bool,
  dry_run: Bool,
  full: Bool,
  write_anchors: Bool,
  tier: Str,
  workload: List[Str],
  area: Str,
  skip: List[Str],
}

## A workload left out of a selection, and why.
export type Exclusion = {name: Str, reason: Str}

## The selected rows in registry order and the exclusions.
export type Selection = {selected: List[Row], excluded: List[Exclusion]}

## Host paths and identities the commands and preflight use.
export type Config = {
  root: Path,
  binary: Path,
  products: Path,
  fixtures: Path,
  test_image: Str,
  pinned_image: Str,
  rustybench: List[Str],
  uid: Int,
  gid: Int,
}

## A readiness probe's exit status and combined output.
export type Readiness = {status: Int, output: Str}

# Long option names in argparse's declaration order, for abbreviations.
const option_names = [
  "--help",
  "--list",
  "--check",
  "--dry-run",
  "--full",
  "--write-anchors",
  "--tier",
  "--workload",
  "--area",
  "--skip",
]

const flag_options = ["--list", "--check", "--dry-run", "--full", "--write-anchors"]

const usage_text = """usage: cargo dev bench [-h] [--list] [--check] [--dry-run] [--full]
                       [--write-anchors] [--tier {edit,change,scenario,full}]
                       [--workload WORKLOAD] [--area AREA] [--skip SKIP]"""

const help_text = """usage: cargo dev bench [-h] [--list] [--check] [--dry-run] [--full]
                       [--write-anchors] [--tier {edit,change,scenario,full}]
                       [--workload WORKLOAD] [--area AREA] [--skip SKIP]

options:
  -h, --help            show this help message and exit
  --list
  --check
  --dry-run
  --full
  --write-anchors
  --tier {edit,change,scenario,full}
  --workload WORKLOAD
  --area AREA
  --skip SKIP"""

## Options with nothing selected.
export pure defaults() -> Options {
  Options(
    list: false,
    check: false,
    dry_run: false,
    full: false,
    write_anchors: false,
    tier: "",
    workload: [],
    area: "",
    skip: [],
  )
}

## A usage error, worded as argparse words it.
export pure usage(message: Str) -> Error {
  error.failure(f"{usage_text}\ncargo dev bench: error: {message}")
}

# The full option an argument names: itself, or the one long option it
# abbreviates.
pure option_name(word: Str) -> Result[Str?, Error] {
  return Ok("--help") when word == "-h"
  return Ok(null) unless word.starts_with("--") and word != "--"
  return Ok(word) when word in option_names
  let matches = [name for name in option_names if name.starts_with(word)]
  return Ok(null) when matches.is_empty()
  return Ok(matches[0]) when matches.len() == 1
  Err(usage(f"ambiguous option: {word} could match {matches.join(", ")}"))
}

## Parses `cargo dev bench` arguments as the argparse entry point did:
## unique abbreviations, `--name=value`, appended `--workload` and `--skip`,
## and `--tier` choices. Null means `--help` was requested.
export pure parse(args: List[Str]) -> Result[Options?, Error] {
  var options = defaults()
  var unknown = []
  var index = 0
  while index < args.len() {
    let word = args[index]
    index += 1
    let split = word.find("=")
    let head = if let at = split { word.byte_slice(0, length: at) } else { word }
    let explicit: Str? = if let at = split { word.byte_slice(at + 1, length: word.byte_len() - at - 1) } else { null }
    let resolved = if word.starts_with("--") { option_name(head)? } else { option_name(word)? }
    guard let name = resolved else {
      unknown += [word]
      continue
    }
    return Ok(null) when name == "--help" and explicit == null

    if name in flag_options or name == "--help" {
      if let value = explicit {
        return Err(usage(f"argument {name}: ignored explicit argument '{value}'"))
      }

      match name {
        "--list" => options = {...options, list: true}
        "--check" => options = {...options, check: true}
        "--dry-run" => options = {...options, dry_run: true}
        "--full" => options = {...options, full: true}
        else => options = {...options, write_anchors: true}
      }

      continue
    }

    let value = if let given = explicit {
      given
    } else {
      guard index < args.len() and ! (args[index].starts_with("-") and args[index] != "-") else {
        return Err(usage(f"argument {name}: expected one argument"))
      }
      index += 1
      args[index - 1]
    }
    match name {
      "--tier" => {
        guard value in tiers else {
          let choices = [f"'{tier}'" for tier in tiers].join(", ")
          return Err(usage(f"argument --tier: invalid choice: '{value}' (choose from {choices})"))
        }
        options = {...options, tier: value}
      }
      "--workload" => options = {...options, workload: [@options.workload, value]}
      "--area" => options = {...options, area: value}
      else => options = {...options, skip: [@options.skip, value]}
    }
  }

  return Err(usage(f"unrecognized arguments: {unknown.join(" ")}")) unless unknown.is_empty()
  Ok(options)
}

# The index of a tier in `tiers`.
pure tier_index(tier: Str) -> Int {
  for index in range(tiers.len()) {
    return index when tiers[index] == tier
  }

  tiers.len()
}

## Selects registry rows under the tier ceiling (scenario unless `--tier` or
## `--full` says otherwise), keeping only requested workloads and the area
## and dropping skipped ones; `full` rows also need `--full`.
export pure select(options: Options) -> Result[Selection, Error] {
  let known = [row.name for row in registry]
  for name in [@options.workload, @options.skip] {
    guard name in known else { fail f"unknown workload: {name}" }
  }

  if options.area != "" {
    guard options.area in [row.area for row in registry] else { fail f"unknown area: {options.area}" }
  }

  guard options.tier != "" or ! options.workload.is_empty() or options.area != "" or options.full or options.list else {
    fail "select a tier, workload, or area; full requires --full"
  }
  guard ! (options.tier == "full" and ! options.full) else { fail "full requires --full" }
  let ceiling = if options.tier != "" { tier_index(options.tier) } else if options.full { 3 } else { 2 }
  var selected: List[Row] = []
  var excluded: List[Exclusion] = []
  for row in registry {
    let reason = if row.name in options.skip {
      "explicitly skipped"
    } else if ! options.workload.is_empty() and row.name not in options.workload {
      "not requested"
    } else if options.area != "" and row.area != options.area {
      "different area"
    } else if tier_index(row.tier) > ceiling {
      "above tier ceiling"
    } else if row.tier == "full" and ! options.full {
      "full requires --full"
    } else {
      ""
    }
    if reason == "" {
      selected += [row]
    } else {
      excluded += [Exclusion(name: row.name, reason:)]
    }
  }

  guard ! selected.is_empty() or options.list else { fail "selection is empty" }
  let chosen = [row.name for row in selected]
  for name in options.workload {
    guard name in chosen else { fail "requested workload excluded by selectors or full guard" }
  }

  Ok(Selection(selected:, excluded:))
}

## The rustybench command prefix: `RUSTYBENCH` split into words, or a cargo run
## of the sibling rustybench checkout.
export proc rustybench_prefix(root: Path) -> Result[List[Str], Error] {
  let configured = env.get_or("RUSTYBENCH", "")?.trim()
  return process.argv_words(configured) when configured != ""
  Ok(["cargo", "run", "--quiet", "--manifest-path", fp"{root}/../../rustybench/Cargo.toml".display(), "--"])
}

## The host configuration: `XSH_BENCH_BINARY` (default: the bench-linux
## release `xsh`), its products directory, the pinned images and the caller's
## user and group.
export proc config(root: Path) -> Result[Config, Error] {
  let pinned = fp"{root}/dev/images.lock".read_lines()?[0]
  let requested_image = env.get_or("XSH_TEST_IMAGE", "")?
  let binary = if let Ok(configured) = env.get("XSH_BENCH_BINARY") {
    if configured == "" { p"." } else { fp"{configured}" }
  } else {
    fp"{root}/target/bench-linux/x86_64-unknown-linux-musl/release/xsh"
  }
  let identity = unix.id()?
  Ok(
    Config(
      root:,
      binary:,
      products: binary.parent(),
      fixtures: fp"{root}/.work/consolidation/comparative-fixtures",
      test_image: if requested_image != "" {
        requested_image
      } else {
        pinned
      },
      pinned_image: pinned,
      rustybench: rustybench_prefix(root)?,
      uid: identity.uid,
      gid: identity.gid,
    ),
  )
}

# Text output of a git command in the checkout.
proc git_text(root: Path, args: List[Str]) -> Result[Str, Error] {
  cd (root) {
    run.text git @args
  }
}

## The commands that run one workload with its output under `out`, in order;
## a run stops at the first that fails.
export proc commands(settings: Config, name: Str, out: Path) -> Result[List[List[Str]], Error] {
  let root = settings.root.display()
  let container = [
    "docker",
    "run",
    "--rm",
    "--network",
    "none",
    "--user",
    f"{settings.uid}:{settings.gid}",
    "-v",
    f"{root}:{root}",
    "-w",
    root,
  ]
  let fresh = collect {
    for variable in qualified.fresh_environment.keys() {
      let value = qualified.fresh_environment[variable]
      yield "-e"
      yield f"{variable}={value}"
    }
  }
  if name == "harness-tests" {
    return Ok(
      [
        ["python3", "-B", "-m", "unittest", "discover", "-s", "bench/consolidation", "-p", "test_harness.py"],
        ["cargo", "run", "--quiet", "-p", "xsht", "--", "test", native_tests],
      ],
    )
  }

  if name in qualified_workloads {
    return Ok(
      [
        [
          @container,
          @fresh,
          settings.pinned_image,
          fp"{settings.products}/xsh".display(),
          "dev/performance/qualified_bench.xsh",
          "--",
          name,
          settings.products.display(),
          fp"{out}/result.json".display(),
        ],
      ],
    )
  }

  if name.starts_with("consolidation-") {
    let commit = git_text(settings.root, ["rev-parse", "HEAD"])?.trim()
    let status = git_text(settings.root, ["status", "--porcelain"])?.trim()
    var argv = [
      "python3",
      "-B",
      "bench/consolidation/run.py",
      "--image",
      comparative_image,
      "--xsh",
      settings.binary.display(),
      "--fixtures",
      settings.fixtures.display(),
      "--output",
      fp"{out}/result.json".display(),
      "--scratch",
      fp"{out}/scratch".display(),
      "--source-commit",
      commit,
      "--source-dirty",
      if status != "" { "dirty" } else { "clean" },
      "--measure",
    ]
    if name != "consolidation-full" {
      argv += ["--workload", name.byte_slice(14, length: name.byte_len() - 14)]
      argv += ["--rounds", "1", "--samples", "3"] when name == "consolidation-startup"
    }

    return Ok([argv])
  }

  if name in ["stdlib-cold", "stdlib-full"] {
    var argv = [
      @container,
      "-e",
      f"TMPDIR={out}",
      @fresh,
      settings.test_image,
      "python3",
      "-B",
      "bench/stdlib-port/run.py",
      "--reference",
      settings.binary.display(),
      "--candidate",
      settings.binary.display(),
      "--observe",
      "--out",
      fp"{out}/result.json".display(),
    ]
    argv += if name == "stdlib-cold" { ["--workload", "cold_trivial", "--samples", "3"] } else { ["--rounds", "3"] }
    return Ok([argv])
  }

  if name in ["legacy-fast", "legacy-baseline"] {
    let baseline = if name == "legacy-fast" { "fast-baseline.json" } else { "baseline.json" }
    var argv = [
      @settings.rustybench,
      "baseline",
      "--root",
      root,
      "--baseline",
      fp"{settings.root}/crates/xshi/benches/{baseline}".display(),
    ]
    argv += ["--fast"] when name == "legacy-fast"
    return Ok(
      [[@argv, "--", "cargo", "bench", "-p", "xshi", "--bench", "bench", "--features", "benchmark,laputa-asterinas"]],
    )
  }

  guard name == "legacy-syscalls" else { fail f"unknown workload: {name}" }
  Ok([["cargo", "dev", "bench", "--syscalls"]])
}

## One shell word as Python's `shlex.quote` renders it.
export pure shell_word(word: Str) -> Str {
  return "''" when word == ""
  return word when rx"^[A-Za-z0-9_@%+=:,./-]+$".matches(word)
  "'" + word.replace("'", with: "'\"'\"'") + "'"
}

## A command line as Python's `shlex.join` renders it.
export pure shell_line(argv: List[Str]) -> Str {
  [shell_word(word) for word in argv].join(" ")
}

## What a workload needs on the host, as `--list` prints it.
export pure requirements(name: Str) -> Str {
  return "git, docker, pinned test image, release products, cgroup v2 memory.peak" when name in qualified_workloads
  return "python3, git, docker, comparative image, release xsh, pinned fixtures, 1 GiB free" when name.starts_with(
    "consolidation-",
  )
  return "python3, git, docker, pinned test image, release xsh, fixtures, 1 GiB free" when name in [
    "stdlib-cold",
    "stdlib-full",
  ]
  return "cargo, rustybench, 1 GiB free" when name.starts_with("legacy-")
  "python3, git, cargo, 1 GiB free"
}

# Whether a path names an existing regular file, following symlinks; a
# missing path is not one.
proc regular_file(file: Path) -> Bool {
  if let Ok(stat) = try { fs.stat(file)? } { stat.kind == "file" } else { false }
}

proc on_path(tool: Str) -> Bool {
  try { process.which(tool)? } is Ok(_)
}

## The tree's snapshot as `bench/consolidation/fixtures.py` records it in a
## manifest: each entry's relative path with its kind, permission bits and
## digest or link target.
export proc fixture_snapshot(directory: Path) -> Result[Map[Any], Error] {
  var snapshot: Map[Any] = {}
  for entry in fs.walk(directory, gitignore: false, stat: false, hidden: true)? {
    continue when entry.path == directory
    let relative = entry.path.relative_to(directory).display()
    let stat = fs.stat(entry.path, follow_symlinks: false)?
    let mode = stat.mode.bit_and(0o7777)
    let shown_path = entry.path.display()
    guard stat.kind in ["symlink", "dir", "file"] else { fail f"unsupported fixture kind: {shown_path}" }
    let recorded: List[Any] = match stat.kind {
      "symlink" => ["link", mode, entry.path.readlink()?.display()],
      "dir" => ["dir", mode],
      else => ["file", mode, hash.sha256(entry.path)?.hex()],
    }
    snapshot[relative] = recorded
  }

  Ok(snapshot)
}

## Checks the comparative fixtures against the pinned manifest digest and the
## manifest against the tree, as `bench/consolidation/run.py` does.
export proc validate_fixtures(directory: Path, root: Path) -> Result[Unit, Error] {
  let lock = json.decode(fp"{root}/bench/consolidation/versions.lock.json".read_text()?)?.require(Map[Any])?
  let pinned = (lock.get("fixtures_sha256") ?? null).require(Str)?
  let manifest_file = fp"{directory}/manifest.json"
  guard hash.sha256(manifest_file)?.hex() == pinned else { fail "fixture manifest differs from the pinned workload" }
  let manifest = json.decode(manifest_file.read_text()?)?
  var actual = fixture_snapshot(directory)?
  actual = {name: actual[name] for name in actual.keys() if name != "manifest.json"}
  guard json.encode(actual)? == json.encode(manifest)? else {
    fail "fixture bytes, modes, entries, or symlink targets differ from manifest"
  }
}

# Why the comparative overlay cannot be used, or null when it can.
proc overlay_problem() -> Result[Str?, Error] {
  let inspection = run.capture --text docker image inspect $comparative_image
  return Ok(f"missing {comparative_image}; prepare the comparative overlay") unless inspection.status.shell_code()? == 0
  let images = json.decode(inspection.stdout)?.require(List[Any])?
  let empty: Map[Any] = {}
  let image = if images.is_empty() { empty } else { images[0].require(Map[Any]) ?? empty }
  let image_config = (image.get("Config") ?? null).require(Map[Any]) ?? empty
  let labels = (image_config.get("Labels") ?? null).require(Map[Any]) ?? empty
  if let Ok(base) = (labels.get("org.xsh.comparative.base") ?? null).require(Str) {
    return Ok(null) when rx"^(?:[^@]+@)?sha256:[0-9a-f]{64}$".matches(base)
  }

  Ok("overlay has no pinned base identity; prepare it again")
}

# Whether `docker image inspect` finds an image.
proc image_present(image: Str) -> Result[Bool, Error] {
  let inspection = run.capture --bytes docker image inspect $image
  Ok(inspection.status.shell_code()? == 0)
}

# A running consolidation or stdlib runner of this user in this checkout.
proc active_runners(root: Path, uid: Int) -> Result[List[Str], Error] {
  return Ok([]) unless p"/proc".exists()
  let own = process.current_pid()?
  let pids = [child.name as Int for child in fs.children(p"/proc")? if rx"^[0-9]+$".matches(child.name)] |> sort
  let runners = [b"bench/consolidation/run.py", b"bench/stdlib-port/run.py"]
  collect {
    for pid in pids {
      continue when pid == own
      let process_dir = fp"/proc/{pid}"
      if let Ok(observed) = try {
        let owner = fs.stat(process_dir)?.uid
        let cwd = fp"{process_dir}/cwd".resolve()?
        let words = fp"{process_dir}/cmdline".read_bytes()?.split(b"\0")
        {owner: owner, cwd: cwd, words: words}
      } {
        continue unless observed.owner == uid and observed.cwd == root
        for word in observed.words {
          if word in runners {
            yield f"selected workloads: previous runner {pid} ({word.utf8() ?? "runner"}) is active; wait for it to finish"
            break
          }
        }
      } else {
        continue
      }
    }
  }
}

# The host python3's (major, minor) version, or null when it cannot be read.
proc python_version() -> Result[List[Int]?, Error] {
  let reported = run.capture --text python3 --version
  let text = (reported.stdout + reported.stderr).trim()
  let groups = rx"^Python ([0-9]+)\.([0-9]+)".captures(text)
  return Ok(null) when groups.is_empty()
  Ok([groups[1] as Int, groups[2] as Int])
}

## Checks every host requirement of the selected rows and returns one message
## per problem; an empty list means the selection can run.
export proc preflight(settings: Config, selected: List[Row]) -> Result[List[Str], Error] {
  let root = settings.root
  var failures = []
  var fixture_problem = null
  var overlay = null
  var fixtures_checked = false
  var overlay_checked = false
  for row in selected {
    let name = row.name
    let comparative = name.starts_with("consolidation-")
    let stdlib = name in ["stdlib-cold", "stdlib-full"]
    var tools = []
    tools += ["python3"] when comparative or name == "harness-tests"
    tools += ["git"]
    tools += ["docker"] when comparative or stdlib or name in qualified_workloads
    if name in qualified_workloads {
      for product in ["xsh", @[product for product in qualified.measured_products(name) if product != "xsh"]] {
        let file = fp"{settings.products}/{product}"
        failures += [f"{name}: missing release product {file}"] unless regular_file(file)
      }
    }

    if name.starts_with("legacy-") {
      tools += ["cargo"]
      let configured = env.get_or("RUSTYBENCH", "")?.trim() != ""
      if configured {
        let program = settings.rustybench[0]
        failures += [f"{name}: missing {program}; fix RUSTYBENCH"] unless on_path(program)
      }

      if ! configured and ! regular_file(fp"{root}/../../rustybench/Cargo.toml") {
        failures += [f"{name}: missing rustybench checkout; set RUSTYBENCH to its executable"]
      }
    }

    tools += ["cargo"] when name == "harness-tests"
    for tool in tools {
      failures += [f"{name}: missing {tool}; install it and retry"] unless on_path(tool)
    }

    if comparative or stdlib {
      let executable = regular_file(settings.binary) and (fs.access(settings.binary, execute: true) ?? false)
      if ! executable {
        failures += [f"{name}: missing executable {settings.binary}; build a release xsh and retry"]
      } else if ! settings.binary.resolve()?.starts_with(root) {
        failures += [f"{name}: product must reside in this worktree; copy or build it here"]
      }
    }

    if stdlib {
      for fixture in ["unicode.txt", "modules-200.txt", "meminfo.txt", "uptime.txt"] {
        failures += [f"{name}: missing fixture {fixture}; restore it before running"] unless regular_file(
          fp"{root}/bench/stdlib-port/fixtures/{fixture}",
        )
      }
    }

    if comparative {
      if ! regular_file(fp"{settings.fixtures}/manifest.json") {
        failures += [f"{name}: missing fixtures; run python3 -B bench/consolidation/fixtures.py {settings.fixtures}"]
      } else {
        if ! fixtures_checked {
          fixtures_checked = true
          fixture_problem = match try { validate_fixtures(settings.fixtures, root)? } {
            Ok(_) => null,
            Err(cause) => cause.message,
          }
        }

        if let problem = fixture_problem {
          failures += [f"{name}: invalid fixtures ({problem}); regenerate them"]
        }
      }

      if on_path("docker") {
        if ! overlay_checked {
          overlay_checked = true
          overlay = overlay_problem()?
        }

        if let problem = overlay {
          failures += [f"{name}: {problem}"]
        }
      }
    }
  }

  let names = [row.name for row in selected]
  let any_stdlib = "stdlib-cold" in names or "stdlib-full" in names
  if any_stdlib and on_path("docker") and ! image_present(settings.test_image) {
    failures += [
      f"stdlib-cold: missing test image {settings.test_image}; run docker pull {settings.test_image} and retry",
    ]
  }

  let any_qualified = ! [name for name in names if name in qualified_workloads].is_empty()
  if any_qualified and on_path("docker") and ! image_present(settings.pinned_image) {
    failures += ["qualified workloads: missing pinned test image; prepare dev/images.lock image"]
  }

  failures += active_runners(root, settings.uid)?
  for mount in linux.disk_usage(root)? {
    failures += ["selected workloads: less than 1 GiB free; free space and retry"] when mount.available < 1GiB
    break
  }

  let host_python = ! [name for name in names if name == "harness-tests" or name.starts_with("consolidation-")].is_empty()
  if host_python and on_path("python3") {
    if let version = python_version()? {
      if version[0] < 3 or (version[0] == 3 and version[1] < 11) {
        failures += ["selected workloads: Python 3.11 or newer required; update Python"]
      }
    }
  }

  Ok(failures)
}

## Whether a readiness probe ran, succeeded and saw no hot process tree.
export pure ready(result: Readiness?) -> Bool {
  guard let observed = result else { return false }
  observed.status == 0 and "hot process tree" not in observed.output
}

## Whether a workload record's timing was valid.
export pure ready_result(record: Map[Any]) -> Bool {
  ((record.get("timing_validity") ?? null).require(Str) ?? "") == "valid"
}

# Runs perf-gate-ready with its output combined.
proc readiness(root: Path, args: List[Str]) -> Result[Readiness, Error] {
  let probe = cd (root) {
    run.capture --text perf-gate-ready @args
  }?
  Ok(Readiness(probe.status.shell_code()?, probe.stdout + probe.stderr))
}

# Runs one command in the checkout with stdout and stderr appended to `log`.
proc run_logged(root: Path, argv: List[Str], log: Path) -> Result[Int, Error] {
  let command = process.command_argv(
    argv[0],
    argv,
    cwd: root,
    stdout: log,
    stdout_append: true,
    stderr: log,
    stderr_append: true,
    accept: [
      code
      for code in range(256)
    ],
  )
  time.measure(command)?.status.shell_code()
}

# Runs a workload's commands in order, stopping at the first failure.
proc run_commands(settings: Config, name: Str, out: Path, log: Path) -> Result[Int, Error] {
  for argv in commands(settings, name, out)? {
    let status = run_logged(settings.root, argv, log)?
    return Ok(status) unless status == 0
  }

  Ok(0)
}

# cgroup v2 charges a file page to the first cgroup that faults it, so the first
# container after a build pays for the binary and image pages; a discarded
# warm-up leaves the measured containers charged for their own memory.
proc tree_rounds(settings: Config, out: Path, log: Path) -> Result[Int, Error] {
  for index in range(qualified.tree_rounds + 1) {
    let directory = fp"{out}/round-{index}"
    directory.mkdir()
    let status = run_commands(settings, "tree-memory", directory, log)?
    return Ok(status) unless status == 0
  }

  let rounds = [
    json.decode(fp"{out}/round-{index}/result.json".read_text()?)?.require(Map[Any])?
    for index in range(1, qualified.tree_rounds + 1)
  ]
  fp"{out}/result.json".write_atomic(json.encode(qualified.combine_tree_rounds(rounds)?, pretty: true)? + "\n")
  Ok(0)
}

# The record's samples as floats, seconds first, then bytes; null when it has
# neither.
pure record_samples(record: Map[Any]) -> List[Float]? {
  for key in ["samples_seconds", "samples_bytes"] {
    if let Ok(values) = (record.get(key) ?? null).require(List[Any]) {
      let numbers = collect {
        for value in values {
          if let number = number_of(value) { yield number }
        }
      }
      return numbers unless numbers.is_empty()
    }
  }

  null
}

# A JSON number as a Float.
pure number_of(value: Any) -> Float? {
  match value {
    whole is Int => whole.float()
    fraction is Float => fraction
    else => null
  }
}

# One JSON value rendered at a nesting depth of `depth` two-space indents.
pure nested_json(value: Any, depth: Int) -> Result[Str, Error] {
  let pad = ["  " for _ in range(depth)].join("")
  let lines = json.encode(value, pretty: true)?.split("\n")
  Ok([if index == 0 { lines[index] } else { pad + lines[index] } for index in range(lines.len())].join("\n"))
}

# Keys in a preferred order, then the rest sorted.
pure ordered_keys(keys: List[Str], preferred: List[Str]) -> List[Str] {
  [@[key for key in preferred if key in keys], @[key for key in keys |> sort if key not in preferred]]
}

## Anchors as `json.dumps(anchors, indent=2)` wrote them: qualified workloads
## first and each anchor's value, tolerance, commit, host and date in that
## order, so rewriting unchanged anchors leaves the file's bytes unchanged.
export pure anchors_text(anchors: Map[Any]) -> Result[Str, Error] {
  return Ok("{}\n") when anchors.keys().is_empty()
  let entries = collect {
    for name in ordered_keys(anchors.keys(), qualified_workloads) {
      let value = anchors[name]
      if let fields is Map[Any] = value {
        if fields.keys().is_empty() {
          yield f"  {json.encode(name)?}: {{}}"
        } else {
          let inner = [f"    {json.encode(key)?}: {nested_json(fields[key], 2)?}" for key in ordered_keys(
            fields.keys(),
            ["value", "tolerance", "commit", "host", "date"],
          )].join(",\n")
          yield f"  {json.encode(name)?}: {{\n{inner}\n  }}"
        }
      } else {
        yield f"  {json.encode(name)?}: {nested_json(value, 1)?}"
      }
    }
  }
  Ok("{\n" + entries.join(",\n") + "\n}\n")
}

# A run directory stamp and the local date, from one clock reading.
type Clock = {stamp: Str, date: Str}

proc clock() -> Result[Clock, Error] {
  let now_ns = time.now() * 1000000
  Ok({stamp: time.format(now_ns, "%Y%m%d-%H%M%S-%6N")?, date: time.format(now_ns, "%Y-%m-%d")?})
}

# Numbers as Python prints them: integers bare, floats in their shortest form.
pure shown(value: Any) -> Str {
  if let text is Str = value {
    text
  } else {
    json.encode(value) ?? "?"
  }
}

# Runs the selection and writes the summary, and the anchors when asked.
# Returns the run directory's summary path and the number of failed workloads.
type Outcome = {summary: Path, failed: Int}

proc execute_selection(settings: Config, options: Options, selection: Selection) -> Result[Outcome, Error] {
  let root = settings.root
  let anchors_file = fp"{root}/dev/performance/anchors.json"
  let started_at = clock()?
  let run_dir = fp"{root}/.work/bench/{started_at.stamp}"
  run_dir.mkdir()
  let host = system.uname()?.nodename
  let probe = on_path("perf-gate-ready")
  let records: List[Map[Any]] = collect {
    for row in selection.selected {
      let name = row.name
      let out = fp"{run_dir}/{name}"
      out.mkdir()
      let before: Readiness? = if name != "harness-tests" and probe { readiness(root, [])? } else { null }
      let start = time.monotonic()?
      let log = fp"{out}/log.txt"
      log.write("")
      let status = if name == "tree-memory" {
        tree_rounds(settings, out, log)?
      } else {
        run_commands(settings, name, out, log)?
      }
      let duration = (time.monotonic()? - start).float() / 1000000000.0
      let after: Readiness? = if before != null { readiness(root, ["-1"])? } else { null }
      let valid = name == "harness-tests" or (ready(before) and ready(after))
      var record: Map[Any] = {
        workload: name,
        exit: status,
        duration_seconds: duration,
        timing_validity: if valid { "valid" } else { "inconclusive: host contention or readiness check failed" },
        readiness_before: if let observed = before { observed.output } else { null },
        readiness_after: if let observed = after { observed.output } else { null },
        verdict: if ! valid or name in [
          "stdlib-cold",
          "stdlib-full",
        ] {
          "inconclusive"
        } else {
          "completion is not a performance verdict"
        },
      }
      if name in qualified_workloads and status == 0 {
        var measurement = json.decode(fp"{out}/result.json".read_text()?)?.require(Map[Any])?
        let anchors = if anchors_file.exists() {
          json.decode(anchors_file.read_text()?)?.require(Map[Any])?
        } else {
          {}
        }
        let value = number_of(measurement.get("value") ?? null) ?? 0.0
        let judged = qualified.verdict(value, anchors.get(name) ?? null, valid, host:)
        measurement["verdict"] = judged.verdict
        measurement["reason"] = judged.reason
        for key in measurement.keys() {
          record[key] = measurement[key]
        }

        record["image"] = settings.pinned_image
        let reason = if let text = judged.reason { f" ({text})" } else { "" }
        let unit = shown(measurement.get("unit") ?? null)
        print f"{name}: {shown(measurement.get("value") ?? null)} {unit}: {judged.verdict}{reason}"
      }

      yield record
    }
  }

  let commit = git_text(root, ["rev-parse", "HEAD"])?.trim()
  let dirty = git_text(root, ["status", "--porcelain"])?.trim() != ""
  let summary: Map[Any] = {
    commit: commit,
    dirty: dirty,
    workloads: records,
    exclusions: {exclusion.name: exclusion.reason for exclusion in selection.excluded},
  }
  if options.write_anchors {
    var failed = dirty
    for record in records {
      failed = true unless ((record.get("exit") ?? null).require(Int) ?? 1) == 0 and ready_result(record)
    }

    guard ! failed else { fail "anchors not written: host not ready, workload failed, or source dirty" }
    var anchors = if anchors_file.exists() { json.decode(anchors_file.read_text()?)?.require(Map[Any])? } else { {} }
    for record in records {
      let workload = (record.get("workload") ?? null).require(Str)?
      let anchor: Map[Any] = {
        value: record.get("value") ?? null,
        tolerance: qualified.anchor_tolerance(record_samples(record))?,
        commit: commit,
        host: host,
        date: started_at.date,
      }
      anchors[workload] = anchor
    }

    anchors_file.write_atomic(anchors_text(anchors)?)
  }

  fp"{run_dir}/summary.json".write_atomic(json.encode(summary, pretty: true)? + "\n")
  print f"summary: {run_dir}/summary.json"
  let failures = [record for record in records if ((record.get("exit") ?? null).require(Int) ?? 1) != 0]
  Ok(Outcome(fp"{run_dir}/summary.json", failures.len()))
}

# The newest modification time of the Rust sources, in nanoseconds.
proc newest_source(root: Path) -> Result[Int, Error] {
  var newest = 0
  for directory in ["src", "crates", "core"] {
    let base = fp"{root}/{directory}"
    continue unless base.exists()
    for entry in fs.walk(base, gitignore: false, stat: false, hidden: true)? {
      continue unless entry.path.display().ends_with(".rs")
      let modified = fs.stat(entry.path)?.mtime_ns
      newest = modified when modified > newest
    }
  }

  Ok(newest)
}

## Runs `cargo dev bench ARGS` for the checkout at `root`: lists, dry-runs,
## checks or runs the selection. Usage errors, preflight failures and failed
## workloads are errors.
export proc invoke(root: Path, args: List[Str]) -> Result[Unit, Error] {
  let parsed = parse(args)?
  guard let options = parsed else {
    print $help_text
    return
  }
  let chosen = try { select(options)? }
  if let Err(cause) = chosen {
    return Err(usage(cause.message))
  }

  let selection = chosen?
  if options.list {
    for row in registry {
      let full = if row.tier == "full" { " --full" } else { "" }
      print f"{row.name}\t{row.tier}\t{row.area}\t{row.purpose}\t{row.cost}\trequirements: {requirements(row.name)}\tcommand: cargo dev bench --workload {row.name}{full}\toutput: .work/bench/<run>/{row.name}/"
    }

    return
  }

  for exclusion in selection.excluded {
    print f"excluded {exclusion.name}: {exclusion.reason}"
  }

  let settings = config(root)?
  if options.dry_run {
    for row in selection.selected {
      for argv in commands(settings, row.name, fp"{root}/.work/bench/<run>/{row.name}")? {
        print shell_line(argv)
      }
    }

    return
  }

  let failures = preflight(settings, selection.selected)?
  guard failures.is_empty() else {
    for failure in failures {
      eprint $failure
    }

    fail "preflight failed; nothing ran"
  }
  let names = [row.name for row in selection.selected]
  if ! [name for name in names if name.starts_with("consolidation-") or name in ["stdlib-cold", "stdlib-full"]].is_empty() {
    if fs.stat(settings.binary)?.mtime_ns < newest_source(root)? {
      print f"warning: {settings.binary} may be stale; rebuild it if unintended"
    }
  }

  if options.check {
    let host_ready: Readiness? = if on_path("perf-gate-ready") { readiness(root, [])? } else { null }
    print f"host readiness: {if ready(host_ready) { "ready" } else { "inconclusive" }}"
    print "preflight passed; nothing ran"
    return
  }

  if options.write_anchors and ! [name for name in names if name not in qualified_workloads].is_empty() {
    return Err(usage("--write-anchors requires only qualified workloads"))
  }

  let outcome = execute_selection(settings, options, selection)?
  guard outcome.failed == 0 else { fail f"{outcome.failed} benchmark workloads failed; see {outcome.summary}" }
}
