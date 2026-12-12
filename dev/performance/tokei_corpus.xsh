##! The pinned Rust corpus of the Tokei correctness scenario: projects the
##! tracked, regular, non-hidden `.rs` blobs of the pinned uutils commit into a
##! directory, and reconciles that directory and the file sets of an XSH and a
##! Tokei JSON report against the same Git source.
##!
##!     xsh dev/performance/tokei_corpus.xsh -- project-uutils-rust --source-root DIR --output DIR
##!     xsh dev/performance/tokei_corpus.xsh -- reconcile-uutils-rust --source-root DIR --projection DIR \
##!         --xsh-json FILE --tokei-json FILE
##!
##! Each mode prints one compact JSON object with sorted keys. It exits 0, 1
##! when reconciliation finds a file set that differs, and 2 with a
##! `tokei-corpus: ...` line on stderr when the corpus cannot be read or
##! checked, or with a usage report when the command line is refused.
##!
##! Git runs without the caller's `GIT_*` variables and with
##! `GIT_NO_REPLACE_OBJECTS=1`, under a deadline and output limits, and every
##! blob read through `git cat-file --batch` is checked against its SHA-1.

## The pinned uutils coreutils commit.
export const UUTILS_COMMIT = "e7c9f3194280835c4487c2945c68d5f01ccacc8d"

## The fewest Rust files the pinned projection may hold.
export const MIN_UUTILS_RUST_FILES = 500

## The most entries the pinned Git tree may list.
export const MAX_TREE_ENTRIES = 16384

## The most files and directories a projection may hold, its root included.
export const MAX_PROJECTION_NODES = 16384

## The most Rust files a projection may hold.
export const MAX_SOURCE_FILES = 2048

## The largest Rust file a projection may hold.
export const MAX_FILE_BYTES = 2097152

## The most bytes a projection may hold.
export const MAX_SOURCE_BYTES = 33554432

## The largest JSON report that reconciliation reads.
export const MAX_REPORT_BYTES = 16777216

## The deadline of the Git reads of one projection or reconciliation.
export const GIT_TIMEOUT_SECONDS = 60

## The most bytes a Git command may write to stderr.
export const MAX_GIT_STDERR_BYTES = 65536

## The most bytes a small Git query may write to stdout.
export const MAX_SMALL_GIT_OUTPUT_BYTES = 65536

## The most bytes the recursive tree listing may write.
export const MAX_TREE_OUTPUT_BYTES = 16777216

## The longest `git cat-file --batch` object header.
export const MAX_OBJECT_HEADER_BYTES = 128

const MAX_READ_BYTES = 16777216
const commit_id = rx"^[0-9a-f]{40}$"
const hex_digits = "0123456789abcdef"
const usage_root = "usage: tokei_corpus.xsh [-h] {project-uutils-rust,reconcile-uutils-rust} ..."
const usage_project = "usage: tokei_corpus.xsh project-uutils-rust [-h] --source-root SOURCE_ROOT\n                                            --output OUTPUT"
const usage_reconcile = "usage: tokei_corpus.xsh reconcile-uutils-rust [-h] --source-root SOURCE_ROOT\n                                              --projection PROJECTION\n                                              --xsh-json XSH_JSON\n                                              --tokei-json TOKEI_JSON"
# A symlink chain longer than this resolves no further, as for the kernel.
const max_link_depth = 40

## A corpus that cannot be read or does not match its pinned source.
export error CorpusError = Invalid

## A refused command line: `mode` is the subcommand whose options were refused,
## or empty when the command line was refused as a whole.
export error UsageError = Refused(mode: Str, message: Str)

## The standard output, standard error and status of a bounded child.
export type Captured = {stdout: Bytes, stderr: Bytes, status: Status}

## A Rust blob of the pinned tree.
export type SourceFile = {executable: Bool, content: Bytes}

## The summary of a written projection.
export type Projection = {revision: Str, files: Int, bytes: Int}

## The file set one report selected, against the pinned projection.
export type Selection = {selected_files: Int, missing: List[Str], unexpected: List[Str]}

## The reconciliation of a projection and two reports with the pinned source.
export type Reconciliation = {revision: Str, expected_files: Int, xsh: Selection, tokei: Selection, exact: Bool}

type Candidate = {relative: Str, mode: Str, oid: Str, size: Int}

type PollEntry = {fd: Int, events: List[Str]}

type ReadFile = {data: Bytes, mode: Int}

type Request = {mode: Str, values: Map[Str]}

pure invalid(message: Str) -> CorpusError { .Invalid(message) }

proc monotonic() [time, error] -> Result[Int, Error] { time.monotonic() }

pure seconds_ns(seconds: Int) -> Int { seconds * 1000000000 }

# Milliseconds left until `deadline`, rounded up, for a poll or a wait.
pure wait_ms(left: Int) -> Int { left / 1000000 + 1 }

# Reads at most one more byte than `limit` allows from a ready descriptor.
# Null means end of file.
proc drain(fd: Int, buffer: Bytes, limit: Int, failure: Str) [net, process, error] -> Result[Bytes?, Error] {
  let room = limit - buffer.len() + 1
  let chunk = unix.read_fd(fd, if room < 65536 { room } else { 65536 })?
  return Ok(null) when chunk.is_empty()
  guard buffer.len() + chunk.len() <= limit else { return Err(invalid(failure)) }
  Ok(bytes.concat([buffer, chunk]))
}

## Runs `argv` as the leader of its own process group with `input` on stdin
## (or `/dev/null` when it is empty) and returns its output. Fails, after
## killing the group and reaping the child, when stdout passes `stdout_limit`,
## stderr passes `stderr_limit` or the monotonic `deadline` (nanoseconds)
## passes. `label` names the command in those failures: `Git` gives
## `Git stdout exceeded its N-byte limit`.
export proc run_bounded(
  argv: List[Str],
  deadline: Int,
  stdout_limit: Int,
  input = b"",
  stderr_limit = MAX_GIT_STDERR_BYTES,
  label = "Git",
  scratch_parent: Path? = null,
) [fs, net, process, time, error] -> Result[Captured, Error] {
  let expired = if label == "Git" {
    "Git operation exceeded its deadline"
  } else {
    f"command exceeded deadline: {argv[0]}"
  }
  let scratch = if let parent = scratch_parent { fs.tempdir_in(parent)? } else { fs.tempdir()? }
  let base = scratch.host_path()?
  let out_path = fp"{base}/stdout"
  let err_path = fp"{base}/stderr"
  let stdin = if input.is_empty() { p"/dev/null" } else { fp"{base}/stdin" }
  if ! input.is_empty() { stdin.write(input, mode: 0o600) }
  fs.mkfifo(out_path, 0o600)
  fs.mkfifo(err_path, 0o600)
  let out_fd = unix.open_fd(out_path, nonblock: true)?
  defer { let _ = unix.close_fd(out_fd) }
  let err_fd = unix.open_fd(err_path, nonblock: true)?
  defer { let _ = unix.close_fd(err_fd) }
  # Hold a writer of each FIFO until the child has its own, so neither reader
  # sees end of file before the child starts.
  let out_holder = unix.open_fd(out_path, write: true, nonblock: true)?
  let err_holder = unix.open_fd(err_path, write: true, nonblock: true)?
  let command = process.command_argv(argv[0], argv, stdin:, stdout: out_path, stderr: err_path)
  let started = spawn command
  let _ = unix.close_fd(out_holder)
  let _ = unix.close_fd(err_holder)
  let child = started?
  var settled = false
  defer {
    if ! settled {
      let _ = try { process.kill_group(child.pid, "KILL") }
      let _ = process.wait_timeout([child], 1s)
    }
  }
  var stdout = b""
  var stderr = b""
  var out_open = true
  var err_open = true
  let out_failure = f"{label} stdout exceeded its {stdout_limit}-byte limit"
  let err_failure = f"{label} stderr exceeded its {stderr_limit}-byte limit"
  while out_open or err_open {
    let left = deadline - monotonic()?
    guard left > 0 else { return Err(invalid(expired)) }
    let entries: List[PollEntry] = collect {
      yield PollEntry(out_fd, ["readable"]) when out_open
      yield PollEntry(err_fd, ["readable"]) when err_open
    }
    for ready in unix.poll_fds(entries, timeout: time.millis(wait_ms(left)))? {
      if ready.fd == out_fd {
        if let more = drain(out_fd, stdout, stdout_limit, out_failure)? { stdout = more } else { out_open = false }
      } else if let more = drain(err_fd, stderr, stderr_limit, err_failure)? {
        stderr = more
      } else {
        err_open = false
      }
    }
  }

  let left = deadline - monotonic()?
  guard left > 0 else { return Err(invalid(expired)) }
  guard let done = process.wait_timeout([child], time.millis(wait_ms(left)))? else { return Err(invalid(expired)) }
  settled = true
  Ok(Captured(stdout:, stderr:, status: done.status))
}

## The `env(1)` prefix that runs a command without any inherited `GIT_*`
## variable and with replace refs disabled.
export proc git_prefix() [env, error] -> Result[List[Str], Error] {
  let unset = collect {
    for entry in env.entries()? {
      if entry.name.starts_with(b"GIT_") {
        yield "-u"
        yield entry.name as Str
      }
    }
  }
  Ok(["env", @unset, "GIT_NO_REPLACE_OBJECTS=1"])
}

## Runs `git -C root ARGS` under `deadline` and returns its stdout; a nonzero
## status fails with `git command failed: ARGS[0]`.
export proc git(
  root: Path,
  arguments: List[Str],
  deadline: Int? = null,
  stdout_limit = MAX_SMALL_GIT_OUTPUT_BYTES,
) [fs, net, process, env, time, error] -> Result[Bytes, Error] {
  let limit_at = deadline ?? monotonic()? + seconds_ns(GIT_TIMEOUT_SECONDS)
  let argv = [@git_prefix()?, "git", "-C", root.display(), @arguments]
  let result = run_bounded(argv, limit_at, stdout_limit)?
  guard result.status.shell_code()? == 0 else { return Err(invalid(f"git command failed: {arguments[0]}")) }
  Ok(result.stdout)
}

# Reads every candidate blob with one `git cat-file --batch` and checks each
# header, size, terminator and SHA-1.
proc git_blob_files(
  root: Path,
  candidates: List[Candidate],
  deadline: Int,
  max_file_bytes: Int,
  max_total_bytes: Int,
) [fs, net, process, env, time, error] -> Result[Map[SourceFile], Error] {
  let request = bytes.from_text([candidate.oid + "\n" for candidate in candidates].join(""))
  let output_limit = max_total_bytes + candidates.len() * MAX_OBJECT_HEADER_BYTES
  let argv = [@git_prefix()?, "git", "-C", root.display(), "cat-file", "--batch"]
  let result = run_bounded(argv, deadline, output_limit, input: request)?
  guard result.status.shell_code()? == 0 else { return Err(invalid("git cat-file failed")) }
  guard result.stderr.is_empty() else { return Err(invalid("git cat-file wrote diagnostics")) }
  let output = result.stdout
  var files: Map[SourceFile] = {}
  var offset = 0
  var total = 0
  for candidate in candidates {
    let relative = candidate.relative
    guard monotonic()? < deadline else { return Err(invalid("Git operation exceeded its deadline")) }
    let newline = output.find(b"\n", start: offset) ?? -1
    guard newline >= 0 and newline - offset <= MAX_OBJECT_HEADER_BYTES else {
      return Err(invalid(f"invalid Git blob header: {relative}"))
    }
    let fields = output.slice(offset, length: newline - offset).split(b" ")
    guard fields.len() == 3 and fields[0] == bytes.from_text(candidate.oid) and fields[1] == b"blob" else {
      return Err(invalid(f"missing Git blob: {relative}"))
    }
    let size = (fields[2].utf8() ?? "").parse_uint() ?? -1
    guard size == candidate.size and size <= max_file_bytes else {
      return Err(invalid(f"Git blob size mismatch: {relative}"))
    }
    let content_start = newline + 1
    let content_end = content_start + size
    guard content_end < output.len() and output.byte_at(content_end) == 10 else {
      return Err(invalid(f"truncated Git blob: {relative}"))
    }
    let content = output.slice(content_start, length: size)
    let object_id = bytes.concat([bytes.from_text(f"blob {size}\0"), content]).sha1().hex()
    guard object_id == candidate.oid else { return Err(invalid(f"Git blob hash mismatch: {relative}")) }
    total += size
    guard total <= max_total_bytes else {
      return Err(invalid(f"source projection exceeds {max_total_bytes} bytes"))
    }
    files[relative] = SourceFile(executable: candidate.mode == "100755", content:)
    offset = content_end + 1
  }

  guard offset == output.len() else { return Err(invalid("git cat-file returned unexpected data")) }
  Ok(files)
}

# The kind of the entry at `entry` without following a final symlink, or
# null when there is none.
proc entry_kind(entry: Path) [fs, error] -> Result[Str?, Error] {
  match fs.stat(entry, follow_symlinks: false) {
    Ok(info) => Ok(info.kind)
    Err(failure) => {
      return Ok(null) when (failure.errno ?? 0) in [2, 20]
      Err(failure)
    }
  }
}

## Reads a regular file of at most `limit` bytes without following a final
## symlink or waiting on a FIFO, and checks that it did not change while it
## was read. Returns its bytes and permission bits.
export proc read_bounded_regular(file: Path, limit: Int, label: Str) [fs, error] -> Result[ReadFile, Error] {
  guard limit >= 0 else { return Err(invalid(f"invalid {label} byte limit")) }
  let cannot = invalid(f"cannot read {label}: {file}")
  let before = fs.stat(file, follow_symlinks: false) ?? { |_| return Err(cannot) }
  # A final symlink is refused as `O_NOFOLLOW` refuses it.
  guard before.kind != "symlink" else { return Err(cannot) }
  guard before.kind == "file" else { return Err(invalid(f"{label} must be a regular file: {file}")) }
  let exceeds = invalid(f"{label} exceeds its {limit}-byte limit: {file}")
  guard before.size <= limit else { return Err(exceeds) }
  let directory = fs.open_root(file.parent()) ?? { |_| return Err(cannot) }
  let name = fp"{file.name()}".require(RelPath) ?? { |_| return Err(cannot) }
  # `read_regular` reads at most 16 MiB, the report limit: a file that grew
  # past it fails as oversize, and the size checks below catch the rest.
  let opened = directory.read_regular(name, max_bytes: if limit < MAX_READ_BYTES { limit + 1 } else { MAX_READ_BYTES }) ?? { |_|
    let grown = fs.stat(file, follow_symlinks: false) ?? { |_| return Err(cannot) }
    return Err(if grown.size > limit { exceeds } else { cannot })
  }
  guard opened.data.len() <= limit else { return Err(exceeds) }
  let after = fs.stat(file, follow_symlinks: false) ?? { |_| return Err(cannot) }
  guard opened.dev == before.dev and opened.ino == before.ino and after.dev == before.dev and after.ino == before.ino
    and after.size == before.size and after.mtime_ns == before.mtime_ns and after.ctime_ns == before.ctime_ns
    and opened.data.len() == after.size else {
    return Err(invalid(f"{label} changed while being read: {file}"))
  }
  Ok(ReadFile(opened.data, opened.mode))
}

# A Git path checked as Python's `PurePosixPath` read it: nonempty, without
# NUL or backslash, without empty, `.` or `..` components, and UTF-8.
pure safe_relative(raw: Bytes) -> Result[Str, CorpusError] {
  guard ! raw.is_empty() and raw.find(b"\0") == null and raw.find(b"\\") == null else {
    return Err(invalid("unsupported Git path"))
  }
  for part in raw.split(b"/") {
    guard part != b"" and part != b"." and part != b".." else { return Err(invalid("unsafe Git path")) }
  }

  if let Ok(text) = raw.utf8() {
    Ok(text)
  } else {
    Err(invalid("unsupported Git path"))
  }
}

# The text of a Git path for a message, with bytes that are not UTF-8 replaced.
pure path_text(raw: Bytes) -> Str {
  if let Ok(text) = raw.utf8() {
    text
  } else {
    (Path.parse_bytes(raw) ?? p"?").display()
  }
}

## Reads the tracked, regular, non-hidden `.rs` blobs of `revision` in the
## Git repository whose root is `source_root`, within the given bounds. Every
## bound on the candidates is checked before any blob is read.
export proc git_source_files(
  source_root: Path,
  revision: Str,
  max_entries = MAX_TREE_ENTRIES,
  max_files = MAX_SOURCE_FILES,
  max_file_bytes = MAX_FILE_BYTES,
  max_total_bytes = MAX_SOURCE_BYTES,
  min_files = MIN_UUTILS_RUST_FILES,
) [fs, net, process, env, time, error] -> Result[Map[SourceFile], Error] {
  guard commit_id.matches(revision) else { return Err(invalid("revision must be a full lowercase Git commit ID")) }
  let deadline = monotonic()? + seconds_ns(GIT_TIMEOUT_SECONDS)
  let root = source_root.resolve() ?? { |_| return Err(invalid(f"cannot resolve source root: {source_root}")) }
  guard entry_kind(root)? == "dir" else { return Err(invalid("source root must be a directory")) }
  let top = git(root, ["rev-parse", "--show-toplevel"], deadline:)?.utf8()?.trim()
  let top_root = fp"{top}".resolve() ?? { |_| return Err(invalid("source root must be a Git repository root")) }
  guard top_root == root else { return Err(invalid("source root must be a Git repository root")) }
  let peeled = revision + r"^{commit}"
  let actual = git(root, ["rev-parse", peeled], deadline:)?.utf8()?.trim()
  guard actual == revision else { return Err(invalid("pinned commit is unavailable")) }
  let tree = git(
    root,
    ["ls-tree", "-r", "-l", "-z", "--full-tree", revision],
    deadline:,
    stdout_limit: MAX_TREE_OUTPUT_BYTES,
  )?
  var entries = tree.split(b"\0")
  guard entries[-1] == b"" else { return Err(invalid("invalid Git tree listing")) }
  entries = entries[..entries.len() - 1]
  guard entries.len() <= max_entries else { return Err(invalid(f"Git tree exceeds {max_entries} entries")) }
  let candidates: List[Candidate] = collect {
    for entry in entries {
      let tab = entry.find(b"\t") ?? -1
      guard tab >= 0 else { return Err(invalid("invalid Git tree listing")) }
      let metadata = [field for field in entry.slice(0, length: tab).utf8()?.fields()]
      guard metadata.len() == 4 else { return Err(invalid("invalid Git tree listing")) }
      let raw_path = entry.slice(tab + 1)
      let mode = metadata[0]
      guard mode != "160000" else {
        return Err(invalid(f"Git submodule is not a source file: {path_text(raw_path)}"))
      }
      continue when ! (mode in ["100644", "100755"]) or metadata[1] != "blob"
      let relative = safe_relative(raw_path)?
      continue when ! [part for part in relative.split("/") if part.starts_with(".")].is_empty()
      continue when ! relative.lower().ends_with(".rs")
      let size = metadata[3].parse_uint() ?? -1
      guard size >= 0 else { return Err(invalid("invalid Git tree listing")) }
      guard size <= max_file_bytes else {
        return Err(invalid(f"source file exceeds {max_file_bytes} bytes: {relative}"))
      }
      yield Candidate(relative:, mode:, oid: metadata[2], size:)
    }
  }

  guard candidates.len() <= max_entries else { return Err(invalid("source candidates exceed the tree-entry limit")) }
  guard candidates.len() <= max_files else { return Err(invalid(f"source candidates exceed {max_files} files")) }
  let candidate_bytes = candidates |> map .size |> sum
  guard candidate_bytes <= max_total_bytes else {
    return Err(invalid(f"source candidates exceed {max_total_bytes} bytes"))
  }
  let files = git_blob_files(root, candidates, deadline, max_file_bytes, max_total_bytes)?
  guard files.len() <= max_files else { return Err(invalid(f"source projection exceeds {max_files} files")) }
  guard files.len() >= min_files else {
    return Err(invalid(f"Rust source projection has {files.len()} files; requires at least {min_files}"))
  }
  Ok(files)
}

## `raw` made absolute against the working directory, with empty and `.`
## components dropped and `..` kept, as Python's `Path.absolute` gives it.
export proc absolute(raw: Path) [fs, error] -> Result[Path, Error] {
  let text = raw.display()
  let full = if text.starts_with("/") { text } else { f"{fs.cwd()?.display()}/{text}" }
  let parts = [part for part in full.split("/") if part != "" and part != "."]
  Ok(fp"/{parts.join("/")}")
}

## `file` resolved as Python's `Path.resolve(strict=False)` resolves it: each
## symlink met is followed, `..` applies to what it resolved to, and the
## components after the first missing one are kept as they are.
export proc resolve_loose(file: Path) [fs, error] -> Result[Path, Error] {
  let start = absolute(file)?
  resolve_from(p"/", [part for part in start.display().split("/") if part != ""], 0)
}

proc resolve_from(base: Path, parts: List[Str], depth: Int) [fs, error] -> Result[Path, Error] {
  var current = base
  for index in range(parts.len()) {
    let part = parts[index]
    continue when part == "."
    if part == ".." {
      current = current.parent()
      continue
    }

    let next = if current == "/" { fp"/{part}" } else { fp"{current}/{part}" }
    let kind = entry_kind(next) ?? null
    if kind == "symlink" and depth < max_link_depth {
      let target = next.readlink()?.display()
      let from = if target.starts_with("/") { p"/" } else { current }
      let resolved = resolve_from(from, [item for item in target.split("/") if item != ""], depth + 1)?
      current = resolved
    } else {
      current = next
    }
  }

  Ok(current)
}

## Writes the projection of `revision` to the new directory `projection_root`
## through a staging directory beside it, and returns its summary. No partial
## destination is left behind on failure.
export proc project_commit(
  source_root: Path,
  projection_root: Path,
  revision: Str,
  max_entries = MAX_TREE_ENTRIES,
  max_files = MAX_SOURCE_FILES,
  max_file_bytes = MAX_FILE_BYTES,
  max_total_bytes = MAX_SOURCE_BYTES,
  min_files = MIN_UUTILS_RUST_FILES,
) [fs, net, process, env, time, error] -> Result[Projection, Error] {
  let files = git_source_files(
    source_root,
    revision,
    max_entries:,
    max_files:,
    max_file_bytes:,
    max_total_bytes:,
    min_files:,
  )?
  let destination = absolute(projection_root)?
  guard resolve_loose(destination)? == destination and ! (".." in destination.display().split("/")) else {
    return Err(invalid("projection path must not contain symlinks"))
  }
  guard entry_kind(destination)? == null else {
    return Err(invalid(f"projection destination already exists: {destination}"))
  }
  let parent = destination.parent()
  guard entry_kind(parent)? == "dir" and (parent.resolve() ?? p"") == parent else {
    return Err(invalid("projection parent must exist and contain no symlinks"))
  }
  let staging = fp"{parent}/.tokei-projection-{random.bytes(8)?.sha256().hex()[0..16]}"
  staging.mkdir()
  staging.chmod(0o700)
  let written = try {
    for relative in files.keys() {
      let file = files.get(relative)?
      let target = fp"{staging}/{relative}"
      target.parent().mkdir()
      target.write(file.content, mode: if file.executable { 0o755 } else { 0o644 })
    }

    fs.rename_noreplace(staging, destination)?
  }
  match written {
    Ok(_) => {}
    Err(failure) => {
      match staging.remove() {
        Ok(_) => return Err(failure)
        Err(cleanup) => return Err(invalid(f"{failure.message}; projection staging cleanup failed: {cleanup.message}"))
      }
    }
  }

  Ok(Projection(revision:, files: files.len(), bytes: [files.get(name)?.content.len() for name in files.keys()] |> sum))
}

## Reads a JSON report of at most `limit` bytes whose root is an object.
export proc read_report(file: Path, limit = MAX_REPORT_BYTES) [fs, error] -> Result[Record, Error] {
  let data = read_bounded_regular(file, limit, "report")?.data
  let text = data.utf8() ?? { |_| return Err(invalid(f"invalid JSON report: {file}")) }
  let value = json.decode(text) ?? { |failure|
    if failure.message.starts_with("duplicate key `") and failure.message.ends_with("`") {
      let key = failure.message["duplicate key `".count_chars()..failure.message.count_chars() - 1]
      return Err(invalid(f"duplicate JSON field: {key}"))
    }

    return Err(invalid(f"invalid JSON report: {file}"))
  }
  let record = value.require(Record) ?? { |_| return Err(invalid(f"report root must be an object: {file}")) }
  Ok(record)
}

# The projection-relative path that a report names.
proc relative_report_path(name: Any, root: Path) [fs, error] -> Result[Str, Error] {
  let text = name.require(Str) ?? { |_| return Err(invalid("file report has no nonempty name")) }
  guard text != "" else { return Err(invalid("file report has no nonempty name")) }
  let candidate = if text.starts_with("/") { fp"{text}" } else { fp"{root}/{text}" }
  let resolved = resolve_loose(candidate)?
  guard resolved.starts_with(root) else { return Err(invalid(f"file report escapes projection: {text}")) }
  let relative = resolved.relative_to(root).display()
  guard relative != "." and relative != "" and ! (".." in relative.split("/")) else {
    return Err(invalid(f"invalid file report path: {text}"))
  }
  Ok(relative)
}

proc report_names(values: List[Any], root: Path, label: Str) [fs, error] -> Result[Set[Str], Error] {
  let result: List[Str] = collect {
    for value in values {
      guard value is Str else { return Err(invalid(f"{label} file report name must be a string")) }
      yield relative_report_path(value, root)?
    }
  }

  let unique = set.from(result)
  guard unique.len() == result.len() else { return Err(invalid(f"{label} contains duplicate file reports")) }
  Ok(unique)
}

# The name field of a decoded file report row, or null when it has none.
pure row_name(row: Record) -> Any { row.get("name") ?? null }

## The projection files that an XSH `--json` report lists under
## `Total.children`.
export proc xsh_names(report: Record, root: Path) [fs, error] -> Result[Set[Str], Error] {
  let missing = invalid("XSH report has no Total.children file inventory")
  let total = (report.get("Total") ?? null).require(Record) ?? { |_| return Err(missing) }
  let children = (total.get("children") ?? null).require(Record) ?? { |_| return Err(missing) }
  let names: List[Any] = collect {
    for label in children.keys() {
      let reports = children.get(label)?.require(List[Any]) ?? { |_|
        return Err(invalid("invalid XSH language file inventory"))
      }
      for row in reports {
        let fields = row.require(Record) ?? { |_| return Err(invalid("invalid XSH file report")) }
        yield row_name(fields)
      }
    }
  }

  report_names(names, root, "XSH")
}

## The projection files that a Tokei `--output json` report lists in the
## per-file reports of its languages.
export proc tokei_names(report: Record, root: Path) [fs, error] -> Result[Set[Str], Error] {
  let names: List[Any] = collect {
    for label in report.keys() {
      let language = report.get(label)?.require(Record) ?? { |_| return Err(invalid("invalid Tokei language entry")) }
      let reports = (language.get("reports") ?? null).require(List[Any]) ?? { |_|
        return Err(invalid(f"Tokei JSON has no per-file reports for {label}"))
      }
      for row in reports {
        let fields = row.require(Record) ?? { |_| return Err(invalid(f"invalid Tokei file report for {label}")) }
        yield row_name(fields)
      }
    }
  }

  report_names(names, root, "Tokei")
}

pure selection(expected: Set[Str], selected: Set[Str]) -> Selection {
  Selection(
    selected_files: selected.len(),
    missing: [name for name in expected if ! (name in selected)] |> sort,
    unexpected: [name for name in selected if ! (name in expected)] |> sort,
  )
}

## Checks that the projection at `projection_root` holds exactly the pinned
## Rust blobs with their executable bits, then compares the file sets of the
## two reports with them. `exact` is true when both reports select exactly the
## pinned files.
export proc reconcile(
  source_root: Path,
  projection_root: Path,
  xsh_json: Path,
  tokei_json: Path,
  revision = UUTILS_COMMIT,
  max_entries = MAX_TREE_ENTRIES,
  max_files = MAX_SOURCE_FILES,
  max_file_bytes = MAX_FILE_BYTES,
  max_total_bytes = MAX_SOURCE_BYTES,
  min_files = MIN_UUTILS_RUST_FILES,
  max_nodes = MAX_PROJECTION_NODES,
  max_report_bytes = MAX_REPORT_BYTES,
) [fs, net, process, env, time, error] -> Result[Reconciliation, Error] {
  let expected_data = git_source_files(
    source_root,
    revision,
    max_entries:,
    max_files:,
    max_file_bytes:,
    max_total_bytes:,
    min_files:,
  )?
  let root = projection_root.resolve() ?? { |_| return Err(invalid(f"cannot resolve projection: {projection_root}")) }
  guard entry_kind(root)? == "dir" else { return Err(invalid("projection must be a directory")) }
  var actual = []
  var actual_bytes = 0
  var nodes = 1
  var pending = [root]
  while ! pending.is_empty() {
    let directory = pending[-1]
    pending = pending[..pending.len() - 1]
    let listed = fs.children(directory, stat: false) ?? { |_|
      return Err(invalid(f"cannot read projection directory: {directory}"))
    }
    for entry in listed {
      nodes += 1
      guard nodes <= max_nodes else { return Err(invalid(f"projection exceeds {max_nodes} files and directories")) }
      let item = entry.path
      guard entry.kind != "symlink" else { return Err(invalid(f"projection contains a symlink: {item}")) }
      if entry.kind == "dir" {
        pending += [item]
        continue
      }

      guard entry.kind == "file" else { return Err(invalid(f"projection contains a non-regular file: {item}")) }
      let relative = item.relative_to(root).display()
      actual += [relative]
      guard actual.len() <= max_files else { return Err(invalid(f"projection exceeds {max_files} files")) }
      let room = max_total_bytes - actual_bytes
      let file_limit = if room < max_file_bytes { room } else { max_file_bytes }
      let read = read_bounded_regular(item, file_limit, f"projection file {relative}")?
      actual_bytes += read.data.len()
      guard actual_bytes <= max_total_bytes else {
        return Err(invalid(f"projection exceeds {max_total_bytes} bytes"))
      }
      let differs = invalid(f"projection contents differ from pinned Git source: {relative}")
      let wanted = expected_data.get(relative) ?? { |_| return Err(differs) }
      guard read.data == wanted.content else { return Err(differs) }
      let required = if wanted.executable { 3 } else { 0 }
      guard read.mode / 0o100 % 2 + read.mode / 0o10 % 2 + read.mode % 2 == required else {
        return Err(invalid(f"projection mode differs from pinned Git source: {relative}"))
      }
    }
  }

  let expected = set.from(expected_data.keys())
  guard set.from(actual) == expected and actual.len() == expected.len() else {
    return Err(invalid("projection file set differs from pinned Git source projection"))
  }
  let expected_bytes = [expected_data.get(name)?.content.len() for name in expected_data.keys()] |> sum
  guard actual_bytes == expected_bytes else {
    return Err(invalid("projection byte count differs from pinned Git source projection"))
  }
  let xsh = selection(expected, xsh_names(read_report(xsh_json, limit: max_report_bytes)?, root)?)
  let tokei = selection(expected, tokei_names(read_report(tokei_json, limit: max_report_bytes)?, root)?)
  let exact = xsh.missing.is_empty() and xsh.unexpected.is_empty() and tokei.missing.is_empty()
    and tokei.unexpected.is_empty()
  Ok(Reconciliation(revision:, expected_files: expected.len(), xsh:, tokei:, exact:))
}

# Two lowercase hexadecimal digits of a byte or the four of a code unit.
pure hex4(value: Int) -> Str {
  hex_digits[value / 4096 % 16..value / 4096 % 16 + 1] + hex_digits[value / 256 % 16..value / 256 % 16 + 1] + hex_digits[value / 16 % 16..value / 16 % 16 + 1] + hex_digits[value % 16..value % 16 + 1]
}

## `text`, which is JSON, with each character outside ASCII written as a
## `\uXXXX` escape (a surrogate pair above U+FFFF), as Python's `json.dumps`
## writes it by default.
export pure ascii_json(text: Str) -> Result[Str, Error] {
  let data = bytes.from_text(text)
  var start = 0
  var index = 0
  let out: List[Str] = collect {
    while index < data.len() {
      let lead = data.byte_at(index) ?? 0
      if lead < 128 {
        index += 1
        continue
      }

      yield data.slice(start, length: index - start) as Str when start < index
      let width = if lead >= 240 { 4 } else if lead >= 224 { 3 } else { 2 }
      var code = if width == 4 { lead % 8 } else if width == 3 { lead % 16 } else { lead % 32 }
      for offset in range(1, width) {
        code = code * 64 + (data.byte_at(index + offset) ?? 128) % 64
      }

      if code >= 65536 {
        let reduced = code - 65536
        yield @["\\u" + hex4(55296 + reduced / 1024), "\\u" + hex4(56320 + reduced % 1024)]
      } else {
        yield "\\u" + hex4(code)
      }

      index += width
      start = index
    }

    yield data.slice(start) as Str when start < data.len()
  }
  Ok(out.join(""))
}

## The usage text of the entry, or of one of its subcommands.
export pure usage(mode: Str) -> Str {
  match mode {
    "project-uutils-rust" => usage_project
    "reconcile-uutils-rust" => usage_reconcile
    else => usage_root
  }
}

## The report of a refused command line, as `argparse` printed it.
export pure usage_report(refused: UsageError) -> Str {
  match refused {
    UsageError.Refused {mode, message} => {
      let prog = if mode == "" { "tokei_corpus.xsh" } else { f"tokei_corpus.xsh {mode}" }
      f"{usage(mode)}\n{prog}: error: {message}\n"
    }
  }
}

## The help text of the entry, or of one of its subcommands.
export pure help(mode: Str) -> Str {
  let options = match mode {
    "project-uutils-rust" => ["--source-root SOURCE_ROOT", "--output OUTPUT"],
    "reconcile-uutils-rust" => [
      "--source-root SOURCE_ROOT",
      "--projection PROJECTION",
      "--xsh-json XSH_JSON",
      "--tokei-json TOKEI_JSON",
    ],
    else => [],
  }
  let positional = if mode == "" {
    "positional arguments:\n  {project-uutils-rust,reconcile-uutils-rust}\n\n"
  } else {
    ""
  }
  let lines = ["  -h, --help            show this help message and exit", @[f"  {option}" for option in options]]
  f"{usage(mode)}\n\n{positional}options:\n" + [line + "\n" for line in lines].join("")
}

# The option that `word` names: itself, or the one option it abbreviates.
pure option_name(word: Str, names: List[Str]) -> Str {
  return word when word in names or ! word.starts_with("--")
  let matched = [name for name in names if name.starts_with(word)]
  if matched.len() == 1 { matched[0] } else { word }
}

## Parses the command line as the former `argparse` entry did: a subcommand,
## then its options as `--name value` or `--name=value`. A request for help
## has mode `help` and the subcommand in its `topic` value.
export pure parse_request(argv: List[Str]) -> Result[Request, UsageError] {
  let modes = ["project-uutils-rust", "reconcile-uutils-rust"]
  var index = 0
  while index < argv.len() and argv[index].starts_with("-") {
    let word = argv[index]
    return Ok(Request("help", {topic: ""})) when word in ["-h", "--help"]
    fail .Refused(mode: "", message: f"unrecognized arguments: {argv[index..].join(" ")}")
  }

  guard index < argv.len() else {
    fail .Refused(mode: "", message: "the following arguments are required: command")
  }
  let mode = argv[index]
  guard mode in modes else {
    let choices = [f"'{name}'" for name in modes].join(", ")
    fail .Refused(mode: "", message: f"argument command: invalid choice: '{mode}' (choose from {choices})")
  }
  let names = if mode == "project-uutils-rust" {
    ["--source-root", "--output"]
  } else {
    ["--source-root", "--projection", "--xsh-json", "--tokei-json"]
  }
  var values: Map[Str] = {}
  var position = index + 1
  let extra: List[Str] = collect {
    while position < argv.len() {
      let word = argv[position]
      position += 1
      return Ok(Request("help", {topic: mode})) when word in ["-h", "--help"]
      let split = word.find("=")
      let name = option_name(if word.starts_with("--") and split != null { word[0..split] } else { word }, names)
      if ! (name in names) {
        yield word
        continue
      }

      if word.starts_with("--") and split != null {
        values[name] = word[split + 1..]
      } else {
        guard position < argv.len() and ! argv[position].starts_with("-") else {
          fail .Refused(mode:, message: f"argument {name}: expected one argument")
        }
        values[name] = argv[position]
        position += 1
      }
    }
  }

  let missing = [name for name in names if ! (name in values)]
  guard missing.is_empty() else {
    fail .Refused(mode:, message: f"the following arguments are required: {missing.join(", ")}")
  }
  guard extra.is_empty() else { fail .Refused(mode: "", message: f"unrecognized arguments: {extra.join(" ")}") }
  Ok(Request(mode:, values:))
}

# Runs a parsed subcommand and returns its JSON result and exit status.
proc dispatch(request: Request, work_root: Path) [fs, net, process, env, time, error] -> Result[List[Str], Error] {
  let given = request.values
  let source_root = fp"{given.get("--source-root")?}"
  if request.mode == "project-uutils-rust" {
    let output = absolute(fp"{given.get("--output")?}")?
    guard output.starts_with(work_root) else {
      return Err(invalid("projection output must be under repository .work/tmp"))
    }
    let result = project_commit(source_root, output, UUTILS_COMMIT, min_files: MIN_UUTILS_RUST_FILES)?
    return Ok([json.encode(result)?, "0"])
  }

  let result = reconcile(
    source_root,
    fp"{given.get("--projection")?}",
    fp"{given.get("--xsh-json")?}",
    fp"{given.get("--tokei-json")?}",
  )?
  Ok([json.encode(result)?, if result.exact { "0" } else { "1" }])
}

## Runs one subcommand and returns its exit status after printing its JSON
## result or its failure. `work_root` is the directory under which a
## projection may be written (the checkout's `.work/tmp`).
export proc run_main(argv: List[Str], work_root: Path) [fs, net, process, env, time, error, io] -> Result[Int, Error] {
  let request = parse_request(argv) ?? { |refused|
    io.write_stderr(usage_report(refused))
    return Ok(2)
  }
  if request.mode == "help" {
    io.write_stdout(help(request.values.get("topic") ?? ""))
    return Ok(0)
  }

  match dispatch(request, work_root) {
    Ok(lines) => {
      io.write_stdout(ascii_json(lines[0])? + "\n")
      Ok(lines[1] as Int)
    }
    Err(failure) => {
      io.write_stderr(f"tokei-corpus: {failure.message}\n")
      Ok(2)
    }
  }
}

proc main(...argv: List[Str]) [fs, net, process, env, time, error, io] {
  let work_root = fp"{process.script_path()?.resolve()?.parent().parent().parent()}/.work/tmp"
  exit run_main(argv, work_root)?
}
