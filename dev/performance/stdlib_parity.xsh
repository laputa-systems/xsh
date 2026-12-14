##! Compares the behavior and persistent filesystem effects of two xsh binaries
##! on the frozen standard-library workloads, before they are timed.
##!
##! `compare_workload` runs one workload's script with each binary, on the host
##! or in the pinned Linux container, and records the status, the output and the
##! files each run changed. `stdlib_run.xsh` stores this evidence next to its
##! samples and `stdlib-port-parity.xsh` writes it on its own. This is the XSH
##! port of `bench/stdlib-port/parity.py`; its self-test is
##! `dev/tests/test-stdlib-port.xsh`.
##!
##! A host run's status is the shell's: 128 plus the signal for a child that a
##! signal killed, where the Python program recorded the negative signal number.

use cli_options as options
use stdlib_port as port

# The script that binds the fixtures over `/proc`, checks them and runs the
# workload with the xsh mounted at `/bench/xsh`.
const LINUX_SHELL = r"""
mount --bind /work/bench/stdlib-port/fixtures/modules-200.txt /proc/modules &&
mount --bind /work/bench/stdlib-port/fixtures/meminfo.txt /proc/meminfo &&
mount --bind /work/bench/stdlib-port/fixtures/uptime.txt /proc/uptime &&
test "$(wc -l </proc/modules)" -eq 200 &&
test "$(sha256sum /proc/modules | cut -d " " -f 1)" = "$1" &&
test "$(sha256sum /proc/meminfo | cut -d " " -f 1)" = "$2" &&
test "$(sha256sum /proc/uptime | cut -d " " -f 1)" = "$3" &&
exec /bench/xsh "$4"
"""

const PROGRAM = "stdlib-port-parity.xsh"

const USAGE = "usage: stdlib-port-parity.xsh [-h] --reference REFERENCE --candidate CANDIDATE\n                              [--linux] [--out OUT]\n"

const HELP = USAGE + "\noptions:\n  -h, --help            show this help message and exit\n  --reference REFERENCE\n  --candidate CANDIDATE\n  --linux\n  --out OUT\n"

## One finished run of a workload: its exit status, output and the files it
## changed (by path, with the state before and after).
export type Observed = {status: Int, stdout: Bytes, stderr: Bytes, effects: Map[Any]}

## The container and fixtures of a Linux comparison: the ID of the pinned test
## image and the digests of the fixtures bound over `/proc`.
export type Linux = {image_id: Str, fixtures: Map[Str]}

## The tree the benchmark lives in: `bench/stdlib-port` and its checkout.
export type Tree = {root: Path, here: Path}

## The tree of the checkout at `root`.
export pure tree_of(root: Path) -> Tree {
  Tree(root:, here: fp"{root}/bench/stdlib-port")
}

# The permission bits of `mode`.
pure permission_bits(mode: Int) -> Int {
  mode % 4096
}

## Fingerprints the persistent files below each of `roots`: for a link its
## target, for a file its digest, for a directory only its mode, by path below
## `root`. A link is not followed.
export proc snapshot_paths(root: Path, roots: List[Path]) [fs, error] -> Result[Map[Any], Error] {
  var result: Map[Any] = {}
  for directory in roots {
    continue unless directory.exists()
    for entry in fs.walk(directory, gitignore: false, hidden: true)? {
      continue when entry.path == directory
      let relative = entry.path.relative_to(root).display()
      let mode = permission_bits(entry.mode)
      let row: List[Any] = match entry.kind {
        "symlink" => ["link", mode, entry.path.readlink()?.display()],
        "dir" => ["directory", mode],
        "file" => ["file", mode, port.sha256_file(entry.path)?],
        else => ["special", mode],
      }
      result[relative] = row
    }
  }

  Ok(result)
}

## The paths whose state differs between two snapshots, with both states
## (null where the path is absent).
export pure changed_paths(before: Map[Any], after: Map[Any]) -> Map[Any] {
  var paths: List[Str] = [path for path in before.keys()]
  for path in after.keys() {
    paths += [path] when path not in before
  }

  var changed: Map[Any] = {}
  for path in paths |> sort {
    let was: Any = before.get(path) ?? null
    let now: Any = after.get(path) ?? null
    if was != now {
      let both: Map[Any] = {before: was, after: now}
      changed[path] = both
    }
  }

  changed
}

## Runs `script` with `binary` in the benchmark directory and reports its
## status, output and the files it changed below the benchmark directory and
## `core`.
export proc run_host(binary: Str, script: Path, where: Tree) [fs, process, env, error] -> Result[Observed, Error] {
  let roots = [where.here, fp"{where.root}/core"]
  let before = snapshot_paths(where.root, roots)?
  let finished = cd (where.here) { run.capture --bytes $binary $script }?
  let effects = changed_paths(before, snapshot_paths(where.root, roots)?)
  Ok(Observed(status: finished.status.shell_code()?, stdout: finished.stdout, stderr: finished.stderr, effects:))
}

type Docker = {status: Int, stdout: Bytes, stderr: Bytes}

# Runs `docker ARGS`; a failure is fatal unless `check` is off.
proc docker(args: List[Str], check = true) [process, error] -> Result[Docker, Error] {
  let finished = run.capture --bytes docker @args
  let status = finished.status.shell_code()?
  if check and status != 0 {
    let text = finished.stderr.utf8() ?? "(not text)"
    let tail = if text.byte_len() > 1000 { text.byte_slice(text.byte_len() - 1000) } else { text }
    fail f"docker {args[0]} failed: {tail}"
  }

  Ok(Docker(status:, stdout: finished.stdout, stderr: finished.stderr))
}

## The ID of the local image `image`.
export proc image_id(image: Str) [process, error] -> Result[Str, Error] {
  Ok((docker(["image", "inspect", "--format", "{{.Id}}", image])?.stdout.utf8() ?? "").trim())
}

# The type letter a tar header gives an entry kind.
pure type_letter(kind: archive.EntryKind) -> Str {
  if kind == .File {
    "0"
  } else if kind == .Hardlink {
    "1"
  } else if kind == .Symlink {
    "2"
  } else if kind == .CharDevice {
    "3"
  } else if kind == .BlockDevice {
    "4"
  } else if kind == .Directory {
    "5"
  } else if kind == .Fifo {
    "6"
  } else {
    "?"
  }
}

## The SHA-256 of the entries of a tar archive: each one's name, type letter,
## mode, link target and, for a file, content digest.
export proc tar_fingerprint(data: Bytes, scratch: Path) [fs, error] -> Result[Str, Error] {
  let entries = archive.list(data, .Tar)?.collect()
  let contents = fp"{scratch}/contents"
  contents.mkdir()
  archive.extract(data, contents, .Tar)
  let rows: List[Any] = collect {
    for entry in entries {
      let digest: Any = if entry.kind == .File { port.sha256_file(fp"{contents}/{entry.path}")? } else { null }
      let target = if let link = entry.link_name { link.display() } else { "" }
      let name = entry.path.display()
      let row: List[Any] = [
        if name.ends_with("/") { name.byte_slice(0, length: name.byte_len() - 1) } else { name },
        type_letter(entry.kind),
        entry.mode ?? 0,
        target,
        digest,
      ]
      yield row
    }
  }

  Ok(bytes.from_text(json.encode(rows)?).sha256().hex())
}

# Whether `byte` is a letter, digit or underscore.
pure word_byte(byte: Int?) -> Bool {
  guard let value = byte else { return false }
  (value >= 48 and value <= 57) or (value >= 65 and value <= 90) or (value >= 97 and value <= 122) or value == 95
}

## `output` with every whole number of milliseconds (`12 ms`) replaced by
## `<ms>`, so the self-timed workloads compare without their clocks.
export pure normalize_milliseconds(output: Bytes) -> Bytes {
  var cursor = 0
  var search = 0
  let pieces: List[Bytes] = collect {
    while true {
      guard let at = output.find(b" ms", search) else { break }
      var start = at
      while start > 0 and word_byte(output.byte_at(start - 1)) and (output.byte_at(start - 1) ?? 0) >= 48 and (output.byte_at(
        start - 1,
      ) ?? 0) <= 57 {
        start -= 1
      }

      let after = output.byte_at(at + 3)
      let boundary = start == 0 or ! word_byte(output.byte_at(start - 1))
      if start < at and boundary and ! word_byte(after) {
        yield @[output.slice(cursor, length: start - cursor), b"<ms>"]
        cursor = at + 3
      }

      search = at + 1
    }

    yield output.slice(cursor)
  }
  bytes.concat(pieces)
}

# The files a container changed outside the read-only mounts, with their action
# and the fingerprint of what is there now.
proc container_effects(container: Str, scratch: Path) [fs, process, error] -> Result[Map[Any], Error] {
  let listing = docker(["diff", container])?
  var changes: Map[Str] = {}
  for line in (listing.stdout.utf8() ?? "").split("\n") {
    continue when line == ""
    let parts = line.split(" ", maxsplit: 1)
    let path = parts[1]
    # The repository and the executable are mounted read-only.
    continue when path == "/work" or path.starts_with("/work/") or path == "/bench" or path.starts_with("/bench/")
    changes[path] = parts[0]
  }

  var effects: Map[Any] = {}
  var index = 0
  for path in changes.keys() |> sort {
    let action = changes[path]
    let nested = ! [other for other in changes.keys() if other.starts_with(path + "/")].is_empty()
    continue when nested
    var fingerprint: Any = null
    if action != "D" {
      index += 1
      fingerprint = tar_fingerprint(docker(["cp", f"{container}:{path}", "-"])?.stdout, fp"{scratch}/{index}")?
    }

    let row: Map[Any] = {action: action, fingerprint: fingerprint}
    effects[path] = row
  }

  Ok(effects)
}

## Runs `script` with `binary` (a Linux build) in a private container of the
## pinned image, with the checkout mounted read-only and the fixtures bound
## over `/proc`, and reports the container's status, output and writable layer.
export proc run_linux(
  binary: Str,
  script: Path,
  linux: Linux,
  where: Tree,
) [fs, process, error] -> Result[Observed, Error] {
  let command = [
    "create",
    "--platform",
    "linux/arm64",
    "--privileged",
    "-v",
    f"{where.root}:/work:ro",
    "-v",
    f"{binary}:/bench/xsh:ro",
    "-w",
    "/work/bench/stdlib-port",
    "-e",
    "TARGET=aarch64-unknown-linux-musl",
    "-e",
    "XSH_LINUX_REAL=1",
    linux.image_id,
    "sh",
    "-c",
    LINUX_SHELL,
    "sh",
    linux.fixtures["fixtures/modules-200.txt"],
    linux.fixtures["fixtures/meminfo.txt"],
    linux.fixtures["fixtures/uptime.txt"],
    f"/work/bench/stdlib-port/{script.name()}",
  ]
  let container = (docker(command)?.stdout.utf8() ?? "").trim()
  fail f"invalid Docker container ID: {container}" unless rx"^[0-9a-f]{64}$".matches(container)
  defer { let _ = docker(["rm", "-f", container], check: false) }
  let output = docker(["start", "--attach", container], check: false)?
  let state = (docker(["inspect", "--format", "{{.State.Status}} {{.State.ExitCode}}", container])?.stdout.utf8() ?? "").trim()
    .split(" ")
  if state.len() != 2 or state[0] != "exited" {
    fail f"Docker benchmark container did not exit: {state.join(" ")}"
  }

  tempdir scratch {
    let effects = container_effects(container, scratch)?
    Observed(status: state[1] as Int, stdout: output.stdout, stderr: output.stderr, effects:)
  }
}

# One run as the result records it.
pure encode_run(name: Str, observed: Observed) -> Map[Any] {
  let normalized = if name in port.SELF_TIMED { normalize_milliseconds(observed.stdout) } else { observed.stdout }
  {
    status: observed.status,
    stdout_base64: observed.stdout.base64(),
    normalized_stdout_base64: normalized.base64(),
    stderr_base64: observed.stderr.base64(),
    side_effects: observed.effects,
  }
}

## Compares one frozen script run with each binary, before timing, with an
## explicit scope for the effects.
export proc compare_workload(
  name: Str,
  reference: Str,
  candidate: Str,
  expected_status: Int,
  linux: Linux?,
  where: Tree,
) [fs, process, env, error] -> Result[Map[Any], Error] {
  let script = fp"{where.here}/{name}.xsh"
  fail f"{script}" unless script.exists()
  let scope = if linux == null {
    "benchmark directory and core tree"
  } else {
    "container writable layer outside read-only worktree and executable mounts"
  }
  let first = if let held = linux {
    run_linux(reference, script, held, where)?
  } else {
    run_host(reference, script, where)?
  }
  let second = if let held = linux {
    run_linux(candidate, script, held, where)?
  } else {
    run_host(candidate, script, where)?
  }
  let left = encode_run(name, first)
  let right = encode_run(name, second)
  let status_match = left.get("status")? == right.get("status")? and left.get("status")? == expected_status
  let matches: Map[Any] = {
    status: status_match,
    stdout: left.get("normalized_stdout_base64")? == right.get("normalized_stdout_base64")?,
    stderr: left.get("stderr_base64")? == right.get("stderr_base64")?,
    side_effects: left.get("side_effects")? == right.get("side_effects")?,
  }
  let passed = matches.values() |> all . == true
  Ok({
    expected_status: expected_status,
    effect_scope: scope,
    reference: left,
    candidate: right,
    matches: matches,
    passed: passed,
  })
}

pure option_list() -> List[options.Option] {
  [
    options.single("--reference", required: true),
    options.single("--candidate", required: true),
    options.switch("--linux"),
    options.single("--out"),
  ]
}

# Compares every workload and returns the command's status.
proc compare_all(root: Path, argv: List[Str]) [fs, process, env, error, io] -> Result[Int, Error] {
  let values = port.read_options(PROGRAM, USAGE, HELP, option_list(), argv)?
  let reference = options.last(values, "--reference") ?? ""
  let candidate = options.last(values, "--candidate") ?? ""
  if ! reference.starts_with("/") or ! candidate.starts_with("/") {
    return Err(port.refusal(PROGRAM, USAGE, "binary paths must be absolute"))
  }

  let where = tree_of(root)
  let fixtures = port.ensure_fixtures(fp"{where.here}/fixtures")?
  var linux: Linux? = null
  if "--linux" in values {
    let image = env.get_or("XSH_TEST_IMAGE", "xsh-test")?
    linux = Linux(image_id: image_id(image)?, fixtures:)
  }

  var results: Map[Any] = {}
  var skipped = []
  var failed = []
  for item in port.workloads() {
    if item.linux_only and linux == null {
      skipped += [item.name]
      continue
    }

    let result = compare_workload(item.name, reference, candidate, port.expected_status(item.name), linux, where)?
    results[item.name] = result
    let passed = (result.get("passed") ?? false).require(Bool)?
    failed += [item.name] unless passed
    io.write_stdout(f"{item.name:<22} {if passed { "identical" } else { "DIFFERS" }}\n")
  }

  if let out = options.last(values, "--out") {
    let report: Map[Any] = {workloads: results, skipped: skipped}
    fp"{out}".write(json.encode(report, pretty: true)?)
  }

  Ok(if failed.is_empty() { 0 } else { 1 })
}

## The command: compares every workload of the checkout at `root` run with the
## binaries named in `argv`, prints one line each and returns the exit status
## (0 when all match, 1 when one differs, 2 for a refused command line).
export proc run_main(root: Path, argv: List[Str]) [fs, process, env, error, io] -> Result[Int, Error] {
  port.finish(PROGRAM, compare_all(root, argv))
}
