##! Behavior and persistent filesystem-effect parity for the frozen workloads of
##! the standard-library port benchmark, ported from `parity.py`.
##!
##! `compare_workload` runs one workload script once on each binary, either on
##! the host or in the pinned Linux container, and records exit status, output
##! and the files the run changed. The timed runner stores this evidence next to
##! its samples; `parity.xsh` runs it over every workload.

## The workloads that print their own timings; their `N ms` fields are
## normalized before stdout is compared.
export const SELF_TIMED = [
  "linux_uptime",
  "linux_meminfo",
  "linux_memory",
  "linux_modules_full",
  "linux_modules_partial",
  "linux_os_release",
]

## One persistent filesystem entry: its kind (`file`, `directory`, `link` or
## `special`), its permission bits, and the SHA-256 of a file or the target of
## a link.
export type Entry = {kind: Str, mode: Int, detail: Str?}

## A path whose entry differs between two snapshots; `null` means absent.
export type Change = {before: Entry?, after: Entry?}

## One finished run: exit status (negative signal number when a signal ended
## it, as Python reports it), raw output and the JSON-shaped side effects.
export type RunResult = {status: Int, stdout: Bytes, stderr: Bytes, effects: Any}

## The JSON record of one run.
export type RunRecord = {
  status: Int,
  stdout_base64: Str,
  normalized_stdout_base64: Str,
  stderr_base64: Str,
  side_effects: Any,
}

## Which observations agree between the reference and candidate runs.
export type Matches = {status: Bool, stdout: Bool, stderr: Bool, side_effects: Bool}

## The parity evidence for one workload.
export type Parity = {
  expected_status: Int,
  effect_scope: Str,
  reference: RunRecord,
  candidate: RunRecord,
  matches: Matches,
  passed: Bool,
}

## The pinned container a Linux comparison runs in: the image ID and the
## digests of the committed `/proc` fixtures, keyed as `fixtures/NAME`.
export type LinuxTarget = {image_id: Str, fixtures: Map[Str]}

## Where the benchmark lives: `here` is the workload directory and `root` the
## repository root, both absolute.
export type Layout = {here: Path, root: Path}

const HOST_SCOPE = "benchmark directory and core tree"
const LINUX_SCOPE = "container writable layer outside read-only worktree and executable mounts"

## The shell that binds the committed fixtures over `/proc`, checks their
## digests (`$1` to `$3`) and runs the workload `$4`.
export const LINUX_PARITY_SHELL = "mount --bind /work/bench/stdlib-port/fixtures/modules-200.txt /proc/modules && mount --bind /work/bench/stdlib-port/fixtures/meminfo.txt /proc/meminfo && mount --bind /work/bench/stdlib-port/fixtures/uptime.txt /proc/uptime && test \"$(wc -l </proc/modules)\" -eq 200 && test \"$(sha256sum /proc/modules | cut -d \" \" -f 1)\" = \"$1\" && test \"$(sha256sum /proc/meminfo | cut -d \" \" -f 1)\" = \"$2\" && test \"$(sha256sum /proc/uptime | cut -d \" \" -f 1)\" = \"$3\" && exec /bench/xsh \"$4\""

## The layout for the workload directory `here`.
export pure layout(here: Path) -> Layout {
  Layout(here:, root: fp"{here}/../..".normalize())
}

## The SHA-256 of a file's contents, as lowercase hex.
export proc sha256_file(file: Path) [fs, error] -> Result[Str, Error] {
  let digest = hash.digest_file(file, "sha256") ?? { |failure| fail f"{failure.message}: '{file}'" }
  Ok(digest.hex())
}

## Fingerprints every entry below each root, keyed by its path relative to
## `base`. Like `os.walk(followlinks=False)`, it sees hidden and ignored
## entries, does not descend into linked directories, and leaves the roots
## themselves out. The loop calls no helper proc: a call per entry dominated
## the cost of a debug build.
export proc snapshot_paths(roots: List[Path], base: Path) [fs, error] -> Result[Map[Entry], Error] {
  var result: Map[Entry] = {}
  for root in roots {
    for entry in fs.walk(root, gitignore: false, stat: true, hidden: true)? {
      continue when entry.path == root
      let mode = entry.mode % 4096
      result[entry.path.relative_to(base).display()] = match entry.kind {
        "symlink" => Entry(kind: "link", mode:, detail: entry.path.readlink()?.display()),
        "dir" => Entry(kind: "directory", mode:, detail: null),
        "file" => Entry(kind: "file", mode:, detail: hash.digest_file(entry.path, "sha256")?.hex()),
        else => Entry(kind: "special", mode:, detail: null),
      }
    }
  }

  Ok(result)
}

## The paths whose entries differ between two snapshots, in key order.
export pure changed_paths(before: Map[Entry], after: Map[Entry]) -> Map[Change] {
  var changes: Map[Change] = {}
  return changes when before == after
  var keys: List[Str] = before.keys()
  for key in after.keys() {
    keys += [key] unless key in before
  }

  for key in keys {
    let old: Entry? = if key in before { before[key] } else { null }
    let new: Entry? = if key in after { after[key] } else { null }
    changes[key] = Change(before: old, after: new) unless old == new
  }

  changes
}

# An entry as the list that `parity.py` stores.
pure entry_json(entry: Entry?) -> Any {
  guard let present = entry else { return null }
  let kind: Any = present.kind
  let mode: Any = present.mode
  let shaped: List[Any] = if let detail = present.detail { [kind, mode, detail] } else { [kind, mode] }
  shaped
}

## The JSON shape of a set of changes: each path maps to its `before` and
## `after` entry lists, or null.
export pure changes_json(changes: Map[Change]) -> Any {
  var result: Map[Any] = {}
  for {key, value} in changes {
    let shaped: Map[Any] = {before: entry_json(value.before), after: entry_json(value.after)}
    result[key] = shaped
  }

  result
}

## The exit status as Python's `returncode` reports it: the exit code, or the
## negative number of the signal that ended the process.
export pure status_code(status: Status) -> Result[Int, Error] {
  if status.signaled() { Ok(-status.signal_number()?) } else { status.exit_code() }
}

## Runs `script` once with `binary` from the workload directory and records
## the files it changed in the workload directory and the core tree.
export proc run_host(binary: Str, script: Path, place: Layout) [fs, process, env, error] -> Result[RunResult, Error] {
  let roots = [place.here, fp"{place.root}/core"]
  let before = snapshot_paths(roots, place.root)?
  let done = cd (place.here) { run.capture --bytes $binary $script }?
  let after = snapshot_paths(roots, place.root)?
  Ok(
    RunResult(
      status: status_code(done.status)?,
      stdout: done.stdout,
      stderr: done.stderr,
      effects: changes_json(changed_paths(before, after)),
    ),
  )
}

## The output of one `docker` call.
export type DockerOutput = {status: Int, stdout: Bytes, stderr: Bytes}

## Runs `docker` with `arguments`; with `check` a nonzero status fails with the
## end of its stderr.
export proc docker(arguments: List[Str], check = true) [process, error] -> Result[DockerOutput, Error] {
  let done = run.capture --bytes docker @arguments
  let status = status_code(done.status)?
  if check and status != 0 {
    let detail = bytes_text(done.stderr)
    fail f"docker {arguments[0]} failed: {last_chars(detail, 1000)}"
  }

  Ok(DockerOutput(status:, stdout: done.stdout, stderr: done.stderr))
}

## Text from bytes, with each invalid UTF-8 byte replaced by U+FFFD as
## Python's `errors="replace"` does for the cases these reports meet.
export pure bytes_text(data: Bytes) -> Str {
  if let Ok(text) = data.utf8() {
    text
  } else {
    let pieces = collect {
      for index in range(data.len()) {
        let byte = data.byte_at(index) ?? 0
        yield if byte < 128 { data.slice(index, length: 1).utf8() ?? "�" } else { "�" }
      }
    }

    pieces.join("")
  }
}

## The first `count` characters of `text`.
export pure first_chars(text: Str, count: Int) -> Str {
  if text.count_chars() <= count { text } else { text[0..count] }
}

## The last `count` characters of `text`.
export pure last_chars(text: Str, count: Int) -> Str {
  let total = text.count_chars()
  if total <= count { text } else { text[total - count..] }
}

# A NUL-terminated header field.
pure nts(field: Bytes) -> Str {
  let end = field.find(b"\0") ?? field.len()
  bytes_text(field.slice(0, length: end))
}

# An octal numeric header field, as `tarfile.nti` reads it.
pure nti(field: Bytes) -> Result[Int, Error] {
  let first = field.byte_at(0) ?? 0
  if first == 128 or first == 255 {
    var value = 0
    for index in range(1, field.len()) { value = value * 256 + (field.byte_at(index) ?? 0) }
    var span = 1
    for _ in range(1, field.len()) { span *= 256 }
    return Ok(if first == 255 { value - span } else { value })
  }

  let text = nts(field).trim()
  var value = 0
  for index in range(text.byte_len()) {
    let digit = (text.byte_at(index) ?? 0) - 48
    guard digit >= 0 and digit < 8 else { fail f"invalid tar number: {text}" }
    value = value * 8 + digit
  }

  Ok(value)
}

# The records of a pax extended header: `LENGTH KEY=VALUE\n`.
pure pax_records(data: Bytes) -> Result[Map[Str], Error] {
  var records: Map[Str] = {}
  var offset = 0
  while offset < data.len() {
    let space = data.find(b" ", start: offset) ?? -1
    guard space > offset else { break }
    let length = bytes_text(data.slice(offset, length: space - offset)) as Int
    guard length > 0 else { fail "invalid pax record length" }
    let record = data.slice(space + 1, length: length - (space - offset) - 2)
    let equals = record.find(b"=") ?? -1
    guard equals >= 0 else { fail "invalid pax record" }
    records[bytes_text(record.slice(0, length: equals))] = bytes_text(record.slice(equals + 1))
    offset += length
  }

  Ok(records)
}

# `text` without trailing slashes.
pure strip_slashes(text: Str) -> Str {
  var result = text
  while result.ends_with("/") { result = result[0..result.count_chars() - 1] }
  result
}

# A tar type flag as Python decodes `member.type`.
pure type_text(flag: Int) -> Str {
  if flag == 0 { "\0" } else { bytes_text(bytes.from_ints([flag]) ?? b"") }
}

## The digest of a tar stream's members, as `tar_fingerprint` in `parity.py`
## computes it: each member's name, type flag, mode, link name and the SHA-256
## of a regular file's contents, encoded as compact JSON and hashed. It reads
## ustar, pax (`path`, `linkpath`, `size`) and GNU long-name headers.
export pure tar_fingerprint(data: Bytes) -> Result[Str, Error] {
  var offset = 0
  var global: Map[Str] = {}
  var local: Map[Str] = {}
  var long_name = null
  var long_link = null
  let entries: List[Any] = collect {
    while offset + 512 <= data.len() {
      let header = data.slice(offset, length: 512)
      break when header == bytes.zero(512)?
      var flag = header.byte_at(156) ?? 0
      var name = nts(header[..100])
      let mode = nti(header.slice(100, length: 8))?
      var size = nti(header.slice(124, length: 12))?
      var link = nts(header.slice(157, length: 100))
      let prefix = nts(header.slice(345, length: 155))
      let body = offset + 512
      offset = body + (size + 511) / 512 * 512
      if flag == 120 or flag == 103 {
        let records = pax_records(data.slice(body, length: size))?
        for {key, value} in records {
          if flag == 120 { local[key] = value } else { global[key] = value }
        }

        continue
      }

      if flag == 76 or flag == 75 {
        let text = nts(data.slice(body, length: size))
        if flag == 76 { long_name = text } else { long_link = text }
        continue
      }

      let gnu = flag == 76 or flag == 75 or flag == 83
      if long_name == null and flag == 0 and name.ends_with("/") { flag = 53 }
      if long_name == null and flag == 53 { name = strip_slashes(name) }
      if long_name == null and prefix != "" and ! gnu { name = prefix + "/" + name }
      if let given = long_name {
        name = if flag == 53 and given.ends_with("/") { given[0..given.count_chars() - 1] } else { given }
      }

      if let given = long_link { link = given }
      var headers = global
      for {key, value} in local { headers[key] = value }
      if "path" in headers { name = strip_slashes(headers["path"]) }
      if "linkpath" in headers { link = headers["linkpath"] }
      if "size" in headers {
        let declared = headers["size"].parse_int() ?? 0
        offset = body + (declared + 511) / 512 * 512
        size = declared
      }

      let regular = flag == 48 or flag == 0 or flag == 55 or flag == 83
      let digest: Str? = if regular { data.slice(body, length: size).sha256().hex() } else { null }
      let entry: List[Any] = [name, type_text(flag), mode, link, digest]
      yield entry
      local = {}
      long_name = null
      long_link = null
    }
  }

  Ok(bytes.from_text(json.encode(entries)?).sha256().hex())
}

## The leaf paths of a `docker diff` listing, each with its action (`A`,
## `C` or `D`), leaving out the read-only worktree and executable mounts and
## every path that has a changed path below it.
export pure diff_leaves(listing: Str) -> Result[Map[Str], Error] {
  var changes: Map[Str] = {}
  for line in listing.lines() {
    let parts = line.split(" ", maxsplit: 1)
    guard parts.len() == 2 else { fail f"invalid docker diff line: {line}" }
    let changed = parts[1]
    continue when changed == "/work" or changed.starts_with("/work/")
    continue when changed == "/bench" or changed.starts_with("/bench/")
    changes[changed] = parts[0]
  }

  let paths = changes.keys()
  Ok({key: value for {key, value} in changes if ! (paths |> any .starts_with(key + "/"))})
}

## The persistent changes in a container: each changed leaf path maps to its
## `docker diff` action and, unless deleted, the fingerprint of its
## `docker cp` archive.
export proc container_effects(container: Str) [process, error] -> Result[Any, Error] {
  var effects: Map[Any] = {}
  for {key, value} in diff_leaves(bytes_text(docker(["diff", container])?.stdout))? {
    let fingerprint: Str? = if value != "D" {
      tar_fingerprint(docker(["cp", f"{container}:{key}", "-"])?.stdout)?
    } else {
      null
    }

    let shaped: Map[Any] = {action: value, fingerprint: fingerprint}
    effects[key] = shaped
  }

  Ok(effects)
}

## The `docker create` arguments of one Linux parity run.
export pure linux_create_arguments(binary: Str, script: Path, target: LinuxTarget, root: Path) -> List[Str] {
  [
    "create",
    "--platform",
    "linux/arm64",
    "--privileged",
    "-v",
    f"{root}:/work:ro",
    "-v",
    f"{binary}:/bench/xsh:ro",
    "-w",
    "/work/bench/stdlib-port",
    "-e",
    "TARGET=aarch64-unknown-linux-musl",
    "-e",
    "XSH_LINUX_REAL=1",
    target.image_id,
    "sh",
    "-c",
    LINUX_PARITY_SHELL,
    "sh",
    target.fixtures.get("fixtures/modules-200.txt") ?? "",
    target.fixtures.get("fixtures/meminfo.txt") ?? "",
    target.fixtures.get("fixtures/uptime.txt") ?? "",
    f"/work/bench/stdlib-port/{script.name()}",
  ]
}

## Whether `text` is a full Docker container ID: 64 lowercase hex digits.
export pure is_container_id(text: Str) -> Bool {
  guard text.byte_len() == 64 else { return false }
  for index in range(64) {
    let byte = text.byte_at(index) ?? 0
    return false unless (byte >= 48 and byte <= 57) or (byte >= 97 and byte <= 102)
  }

  true
}

## Runs `script` once with `binary` in the pinned container and records the
## container's persistent changes; the container is always removed.
export proc run_linux(
  binary: Str,
  script: Path,
  target: LinuxTarget,
  root: Path,
) [process, error] -> Result[RunResult, Error] {
  let container = bytes_text(docker(linux_create_arguments(binary, script, target, root))?.stdout).trim()
  guard is_container_id(container) else { fail f"invalid Docker container ID: '{container}'" }
  defer { let _ = docker(["rm", "-f", container]) }
  let output = docker(["start", "--attach", container], check: false)?
  let inspect = docker(["inspect", "--format", "{{.State.Status}} {{.State.ExitCode}}", container])?
  let state = bytes_text(inspect.stdout).trim().words()
  guard state.len() == 2 and state[0] == "exited" else {
    fail f"Docker benchmark container did not exit: {state.join(" ")}"
  }

  Ok(
    RunResult(
      status: state[1] as Int,
      stdout: output.stdout,
      stderr: output.stderr,
      effects: container_effects(container)?,
    ),
  )
}

# Whether `byte` is an ASCII word character, as Python's bytes `\b` sees it.
pure word_byte(byte: Int?) -> Bool {
  guard let value = byte else { return false }
  (value >= 48 and value <= 57) or (value >= 65 and value <= 90) or (value >= 97 and value <= 122) or value == 95
}

## Replaces each self-timed field, `\b\d+ ms\b`, with `<ms>`.
export pure normalize_timings(data: Bytes) -> Bytes {
  var copied = 0
  var index = 0
  let pieces = collect {
    while index < data.len() {
      let byte = data.byte_at(index) ?? 0
      if byte < 48 or byte > 57 or word_byte(data.byte_at(index - 1)) {
        index += 1
        continue
      }

      var end = index
      while (data.byte_at(end) ?? 0) >= 48 and (data.byte_at(end) ?? 0) <= 57 { end += 1 }
      if data.slice(end, length: 3) == b" ms" and ! word_byte(data.byte_at(end + 3)) {
        yield @[data.slice(copied, length: index - copied), b"<ms>"]
        copied = end + 3
        index = end + 3
      } else {
        index = end
      }
    }

    yield data.slice(copied)
  }
  bytes.concat(pieces)
}

## The JSON record of one run of workload `name`.
export pure encode_run(name: Str, outcome: RunResult) -> RunRecord {
  let normalized = if name in SELF_TIMED { normalize_timings(outcome.stdout) } else { outcome.stdout }
  RunRecord(
    status: outcome.status,
    stdout_base64: outcome.stdout.base64(),
    normalized_stdout_base64: normalized.base64(),
    stderr_base64: outcome.stderr.base64(),
    side_effects: outcome.effects,
  )
}

## Compares two encoded runs of one workload.
export pure compare_runs(left: RunRecord, right: RunRecord, expected_status: Int, scope: Str) -> Result[Parity, Error] {
  let matches = Matches(
    status: left.status == expected_status and right.status == expected_status,
    stdout: left.normalized_stdout_base64 == right.normalized_stdout_base64,
    stderr: left.stderr_base64 == right.stderr_base64,
    side_effects: json.encode(left.side_effects)? == json.encode(right.side_effects)?,
  )
  Ok(
    Parity(
      expected_status:,
      effect_scope: scope,
      reference: left,
      candidate: right,
      matches:,
      passed: matches.status and matches.stdout and matches.stderr and matches.side_effects,
    ),
  )
}

## Compares one frozen workload script on both binaries before timing, on the
## host, or in the pinned container when `linux` is given.
export proc compare_workload(
  name: Str,
  reference: Str,
  candidate: Str,
  expected_status: Int,
  container: LinuxTarget?,
  place: Layout,
) [fs, process, env, error] -> Result[Parity, Error] {
  let script = fp"{place.here}/{name}.xsh"
  guard script.exists() else { fail f"no such workload script: {script}" }
  if let target = container {
    let left = encode_run(name, run_linux(reference, script, target, place.root)?)
    let right = encode_run(name, run_linux(candidate, script, target, place.root)?)
    return compare_runs(left, right, expected_status, LINUX_SCOPE)
  }

  let left = encode_run(name, run_host(reference, script, place)?)
  let right = encode_run(name, run_host(candidate, script, place)?)
  compare_runs(left, right, expected_status, HOST_SCOPE)
}

## A shell script that prints `word` and `warn`, and exits 7.
export pure fake_binary(word: Str) -> Str {
  f"#!/bin/sh\nprintf '{word}\\n'\nprintf 'warn\\n' >&2\nexit 7\n"
}

# Checks one self-test expectation.
pure expect(condition: Bool, label: Str) -> Result[Unit, Error] {
  guard condition else { fail f"parity self-test failed: {label}" }
  Ok()
}

## The self-test of `parity.xsh`: an expected nonzero status passes, an output
## mismatch and a new file are detected, and self-timed fields are normalized.
export proc self_test(here: Path) [fs, process, env, error, io] -> Result[Int, Error] {
  let place = layout(here)
  tempdir directory {
    let reference = fp"{directory}/reference"
    let candidate = fp"{directory}/candidate"
    reference.write(fake_binary("same"), mode: 0o755)
    candidate.write(fake_binary("same"), mode: 0o755)
    let equal = compare_workload("cold_trivial", reference.display(), candidate.display(), 7, null, place)?
    expect(equal.passed and equal.reference.status == 7, "equal runs with expected status 7")
    candidate.write(fake_binary("different"), mode: 0o755)
    let different = compare_workload("cold_trivial", reference.display(), candidate.display(), 7, null, place)?
    expect(! different.passed and ! different.matches.stdout, "stdout mismatch")
    let before = snapshot_paths([directory], directory)?
    fp"{directory}/new-file".write("side effect")
    expect(! changed_paths(before, snapshot_paths([directory], directory)?).is_empty(), "new file")
  }?
  let first = encode_run(
    "linux_meminfo",
    RunResult(status: 0, stdout: b"meminfo 1 ms bytes=5\n", stderr: b"", effects: {}),
  )
  let second = encode_run(
    "linux_meminfo",
    RunResult(status: 0, stdout: b"meminfo 2 ms bytes=5\n", stderr: b"", effects: {}),
  )
  expect(first.stdout_base64 != second.stdout_base64, "raw self-timed output differs")
  expect(first.normalized_stdout_base64 == second.normalized_stdout_base64, "normalized self-timed output")
  print "parity self-test: expected nonzero and output mismatch detected"
  Ok(0)
}
