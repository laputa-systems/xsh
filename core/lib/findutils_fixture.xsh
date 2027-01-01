##! Directory tree fixture for the find and xargs applets' tests.
##!
##! The tree has fixed modification times and permissions so that the same
##! command line gives byte-identical output on any host. Entries that depend
##! on the current time live under `recent/` with ages that sit in the middle
##! of a minute, hour, or day so that a test finishing seconds later still sees
##! the same ages. Nothing here is used by an applet itself.

## Modification time of the fixed-age entries: 2001-09-09T01:46:40Z.
export const EPOCH_NS = 1000000000000000000

const SECOND = 1000000000
const DIGITS = "0123456789abcdef"

proc put(target: Path, text: Str, mode: Int, mtime_ns: Int, atime_ns: Int? = null) [fs, error] {
  target.write(text, mode:)
  fs.set_times(target, atime_ns: atime_ns ?? mtime_ns, mtime_ns:)
}

## Recreate `recent` below the tree directory with ages at the middle of a
## minute, hour, or day (5.5 minutes, 2.5 hours and a minute is avoided, 3.5
## days, 10.5 days) so that a run finishing seconds later sees the same ages.
export proc build_recent(tree: Path) [fs, time, error] -> Result[Unit, Error] {
  let now = time.now() * 1000000
  let recent = fp"{tree}/recent"
  recent.remove()
  recent.mkdir()
  put(fp"{recent}/m5", "r", 0o644, now - 330 * SECOND)
  put(fp"{recent}/h2", "r", 0o644, now - 9030 * SECOND)
  put(fp"{recent}/d3", "r", 0o644, now - 302400 * SECOND)
  put(fp"{recent}/d10", "r", 0o644, now - 907200 * SECOND)
}

## Build the fixture tree named `name` below `root`.
export proc build(root: Path, name = "tree") [fs, time, error] -> Result[Unit, Error] {
  let tree = fp"{root}/{name}"
  tree.mkdir()
  let T = EPOCH_NS
  put(fp"{tree}/a.txt", "alpha\n", 0o644, T)
  put(fp"{tree}/B.TXT", "", 0o644, T + 86400 * SECOND)
  put(fp"{tree}/.hidden", "h", 0o644, T)
  put(fp"{tree}/exec.sh", "#!/bin/sh\n", 0o755, T)
  put(fp"{tree}/ro.txt", "ro", 0o444, T)
  put(fp"{tree}/secret", "s", 0o600, T)
  put(fp"{tree}/suid", "u", 0o4755, T)
  put(fp"{tree}/sgid", "g", 0o2755, T)
  put(fp"{tree}/hard1", "h\n", 0o644, T)
  fs.link(fp"{tree}/hard1", fp"{tree}/hard2")
  fs.mkfifo(fp"{tree}/fifo", 0o644)
  put(bytes.concat([tree.bytes(), b"/odd\nname"]) as Path, "n", 0o644, T)
  put(bytes.concat([tree.bytes(), b"/bad\xffname"]) as Path, "b", 0o644, T)
  fp"{tree}/link_a".symlink(to: p"a.txt")
  fp"{tree}/link_dir".symlink(to: p"sub")
  fp"{tree}/broken".symlink(to: p"nowhere")
  for link in ["link_a", "link_dir", "broken"] {
    fs.set_times(fp"{tree}/{link}", atime_ns: T, mtime_ns: T, follow_symlinks: false)
  }
  fs.set_times(fp"{tree}/fifo", atime_ns: T, mtime_ns: T)

  let sub = fp"{tree}/sub"
  sub.mkdir()
  put(fp"{sub}/c.log", "log\n", 0o644, T + 1000 * SECOND)
  fp"{sub}/deep/deeper".mkdir()
  put(fp"{sub}/deep/d.txt", "deep\n", 0o644, T + 2000 * SECOND)
  put(fp"{sub}/deep/e.c", "int x;\n", 0o644, T + 3000 * SECOND)
  put(fp"{sub}/deep/deeper/f.txt", "ff", 0o644, T + 4000 * SECOND)
  fp"{tree}/with space".mkdir()
  put(fp"{tree}/with space/f g.txt", "fg", 0o644, T)
  fp"{tree}/empty_dir".mkdir()
  fp"{tree}/stick".mkdir()
  fp"{tree}/stick".chmod(0o1777)
  fp"{tree}/sizes".mkdir()
  for size in [1, 511, 512, 513, 1024, 1025, 2049] {
    let sized = fp"{tree}/sizes/n{size}"
    sized.write(bytes.zero(size) ?? b"")
    fs.set_times(sized, atime_ns: T, mtime_ns: T)
  }
  fp"{tree}/chain/l1/l2/l3".mkdir()
  put(fp"{tree}/chain/l1/l2/l3/leaf", "l", 0o644, T)
  fp"{tree}/times".mkdir()
  put(fp"{tree}/times/old", "o", 0o644, T, T + 5000 * SECOND)
  put(fp"{tree}/times/mid", "m", 0o644, T + 1000 * SECOND, T)
  put(fp"{tree}/times/new", "n", 0o644, T + 2000 * SECOND, T + 1000 * SECOND)

  build_recent(tree)

  for dir in ["sub", "sub/deep/deeper", "sub/deep", "with space", "empty_dir", "stick", "sizes", "chain/l1/l2/l3", "chain/l1/l2", "chain/l1", "chain", "times", "recent"] {
    fs.set_times(fp"{tree}/{dir}", atime_ns: T, mtime_ns: T + 7000 * SECOND)
  }
  fs.set_times(tree, atime_ns: T, mtime_ns: T + 7000 * SECOND)
}

## A small mutable copy of the tree for the actions that change it: `-delete`
## and the output files.
export proc build_scratch(root: Path) [fs, error] -> Result[Unit, Error] {
  let scratch = fp"{root}/scratch"
  scratch.remove()
  scratch.mkdir()
  let T = EPOCH_NS
  fp"{scratch}/sub/deep/deeper".mkdir()
  put(fp"{scratch}/sub/c.log", "log\n", 0o644, T)
  put(fp"{scratch}/sub/deep/d.txt", "deep\n", 0o644, T)
  put(fp"{scratch}/sub/deep/e.c", "int x;\n", 0o644, T)
  put(fp"{scratch}/sub/deep/deeper/f.txt", "ff", 0o644, T)
  put(fp"{scratch}/a.txt", "alpha\n", 0o644, T)
  put(fp"{scratch}/ro.txt", "ro", 0o444, T)
  put(fp"{scratch}/hard1", "h\n", 0o644, T)
  fs.link(fp"{scratch}/hard1", fp"{scratch}/hard2")
  fp"{scratch}/link_a".symlink(to: p"a.txt")
  fp"{scratch}/broken".symlink(to: p"nowhere")
  fp"{scratch}/empty_dir".mkdir()
}

## Symlink loops, kept away from the tree so that following links there does
## not report them on every run.
export proc build_loops(root: Path) [fs, error] -> Result[Unit, Error] {
  fp"{root}/loops".mkdir()
  fp"{root}/loops/file".write("f")
  fp"{root}/loops/loop1".symlink(to: p"loop2")
  fp"{root}/loops/loop2".symlink(to: p"loop1")
  fp"{root}/loops/self".symlink(to: p".")
}

## An unreadable directory and a readable one that cannot be searched, both
## beside the tree. Call `restore` before the temporary directory is removed.
export proc build_hostile(root: Path) [fs, error] -> Result[Unit, Error] {
  build_loops(root)
  fp"{root}/locked".mkdir()
  fp"{root}/locked".chmod(0o000)
  fp"{root}/noexec".mkdir()
  fp"{root}/noexec/inside".write("i")
  fp"{root}/noexec".chmod(0o644)
}

## Make the hostile directories removable again.
export proc restore(root: Path) [fs, error] -> Result[Unit, Error] {
  fp"{root}/locked".chmod(0o755)
  fp"{root}/noexec".chmod(0o755)
}

## One command line of a corpus. `flags` selects how the harness runs it:
## `n` skips the case for a privileged user, who is not refused by file
## permissions and owns what the fixture builds as root, `r` recreates the
## time-relative entries first, `s` and `z` compare newline- or NUL-separated records as sorted sets, `t`
## runs inside the tree, `d` rebuilds `scratch` first and appends what the
## command left behind, `l` blanks the volatile columns of `-ls` lines, `u`
## expects the invoking user's ids where the stored output has `@UID@` and
## `@GID@`. For a group-only output, `g` uses the group marker even when the
## UID and GID match.
export type Case = {name: Str, flags: Str, input: Bytes, args: List[Str]}
## What a run printed, with the exit status.
export type Observed = {status: Int, stdout: Bytes, stderr: Bytes}

## Lowercase hexadecimal text of the bytes.
export pure hex(data: Bytes) -> Str {
  let parts = collect {
    for at in range(data.len()) {
      let byte = data.byte_at(at) ?? 0
      yield @[DIGITS.byte_slice(byte / 16, 1), DIGITS.byte_slice(byte % 16, 1)]
    }
  }
  parts.join("")
}

## The bytes that `hex` encoded.
export pure unhex(text: Str) -> Bytes {
  var at = 0
  let values = collect {
    while at + 1 < text.byte_len() {
      yield (DIGITS.find(text.byte_slice(at, 1)) ?? 0) * 16 + (DIGITS.find(text.byte_slice(at + 1, 1)) ?? 0)
      at += 2
    }
  }
  bytes.from_ints(values) ?? b""
}

## Whether the bytes are valid UTF-8 without NUL, so a JSON string holds them.
export pure textual(data: Bytes) -> Bool {
  return false when data.utf8() is Err(_)
  for at in range(data.len()) { return false when data.byte_at(at) == 0 }
  true
}

## The stored form of a byte string: text when it round-trips, hex otherwise.
export pure stored_text(data: Bytes) -> Str {
  if textual(data) { data.utf8() ?? "" } else { "" }
}

## Hex form of the bytes when they do not fit in a JSON string, else empty.
export pure stored_hex(data: Bytes) -> Str {
  if textual(data) { "" } else { hex(data) }
}

## Rebuild the bytes from the pair stored by `stored_text` and `stored_hex`.
export pure stored_bytes(text: Str, encoded: Str) -> Bytes {
  if encoded != "" { unhex(encoded) } else { bytes.from_text(text) }
}

## Replace the invoking user's ids in recorded output with portable markers.
export pure mark_ids(data: Bytes, uid: Int, gid: Int) -> Bytes {
  if let Ok(text) = data.utf8() {
    bytes.from_text(text.replace(f"{uid}", with: "@UID@").replace(f"{gid}", with: "@GID@"))
  } else {
    data
  }
}

pure sorted_records(data: Bytes, separator: Int) -> List[Str] {
  let records = collect {
    var start = 0
    for at in range(data.len()) {
      if data.byte_at(at) == separator {
        yield hex(data[start..at])
        start = at + 1
      }
    }
    yield hex(data[start..]) when start < data.len()
  }
  records |> sort() |> collect()
}

## Blank inode, block count, owner and group, which differ between hosts.
export pure normalize_ls(data: Bytes) -> Bytes {
  return data when data.utf8() is Err(_)
  let text = data.utf8() ?? ""
  var lines = []
  for line in text.split("\n") {
    var fields = []
    var at = 0
    while fields.len() < 10 {
      while at < line.byte_len() and line.byte_slice(at, 1) == " " { at += 1 }
      let start = at
      while at < line.byte_len() and line.byte_slice(at, 1) != " " { at += 1 }
      break when at == start
      fields += [line.byte_slice(start, at - start)]
    }
    if fields.len() < 10 { lines += [line]; continue }
    while at < line.byte_len() and line.byte_slice(at, 1) == " " { at += 1 }
    fields[0] = "-"; fields[1] = "-"; fields[4] = "U"; fields[5] = "G"
    lines += [f"{fields.join(" ")} {line.byte_slice(at)}"]
  }
  bytes.from_text(lines.join("\n"))
}

# Paths below `directory` relative to the directory `strip` bytes up.
proc listing(directory: Path, strip: Int) [fs, error] -> Result[List[Bytes]] {
  let names = collect {
    for entry in fs.children(directory)? {
      let full = entry.path.bytes()
      yield full[strip..]
      yield @listing(entry.path, strip)? when entry.kind == "dir"
    }
  }
  Ok(names)
}

pure with_root_name(data: Bytes, root: Path) -> Bytes {
  if let Ok(text) = data.utf8() {
    bytes.from_text(text.replace(root.display(), with: "/fixture"))
  } else {
    data
  }
}

## The standard input of a case. `@seq:N` stands for the numbers 1 to N one
## per line and `@wide:N` for N long words, so large inputs stay out of the
## stored corpus; anything else is the bytes themselves.
export pure expand_input(data: Bytes) -> Bytes {
  let text = data.utf8() ?? ""
  var lines = []
  if text.starts_with("@seq:") {
    for number in range(1, (text.byte_slice(5).parse_int() ?? 0) + 1) { lines += [f"{number}\n"] }
    return bytes.from_text(lines.join(""))
  }
  if text.starts_with("@wide:") {
    for number in range(1, (text.byte_slice(6).parse_int() ?? 0) + 1) { lines += [f"word{number}-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx "] }
    return bytes.from_text(lines.join(""))
  }
  data
}

## Run one case of a corpus and return what the applet printed.
export proc invoke(xsh_bin: Path, script: Path, root: Path, work: Path, c: Case) [fs, process, time, error] -> Result[Observed, Error] {
  let identity = unix.id()?
  let scratch = fp"{root}/scratch"
  if "d" in c.flags { build_scratch(root) }
  if "r" in c.flags { build_recent(fp"{root}/tree") }
  var args: List[Str] = [xsh_bin.display(), script.display(), "--"]
  for arg in c.args { args += [resolve_ids(arg, identity.uid, identity.gid)] }
  let out = fp"{work}/stdout"
  let err = fp"{work}/stderr"
  let cwd = if "t" in c.flags { fp"{root}/tree" } else { root }
  let plan = process.command_argv(xsh_bin, args, cwd, {LC_ALL: "C", TZ: "UTC"}, expand_input(c.input), out, err)
  let status = process.run(plan)?
  var stdout = out.read_bytes()?
  if "d" in c.flags {
    var tail: List[Bytes] = [b"--- after ---\n"]
    let cap = fp"{scratch}/cap"
    if cap.exists() { tail += [b"cap:\n", cap.read_bytes()?] }
    var names = ["scratch"] |> map(bytes.from_text) |> collect()
    names += listing(scratch, root.bytes().len() + 1)?
    let keyed = collect {
      for name in names { yield hex(name) }
    }
    let ordered = keyed |> sort() |> collect()
    for key in ordered { tail += [unhex(key), b"\n"] }
    stdout = bytes.concat([stdout, @tail])
  }
  if "l" in c.flags { stdout = normalize_ls(stdout) }
  Ok({status: status.exit_code() ?? -1, stdout: with_root_name(stdout, root), stderr: with_root_name(err.read_bytes()?, root)})
}

## Diagnostics of a case that sorts its output are compared as a set of lines
## too: the order in which unreadable entries are reported follows the
## directory enumeration order.
export pure same_errors(c: Case, expected: Bytes, actual: Bytes) -> Bool {
  if "s" in c.flags or "z" in c.flags { return sorted_records(expected, 10) == sorted_records(actual, 10) }
  expected == actual
}

## Replace the stored `@UID@` and `@GID@` markers with the given ids.
export pure resolve_ids(text: Str, uid: Int, gid: Int) -> Str {
  text.replace("@UID@", with: f"{uid}").replace("@GID@", with: f"{gid}")
}

## True when the observation equals the stored one, comparing sorted records
## when the case asks for it.
export pure same_output(c: Case, expected: Bytes, actual: Bytes) -> Bool {
  return sorted_records(expected, 10) == sorted_records(actual, 10) when "s" in c.flags
  return sorted_records(expected, 0) == sorted_records(actual, 0) when "z" in c.flags
  expected == actual
}

# Printable rendering of output for failure messages.
pure show(data: Bytes) -> Str {
  let parts = collect {
    for at in range(data.len()) {
      let byte = data.byte_at(at) ?? 0
      if byte == 10 { yield "\\n" } else if byte == 9 { yield "\\t" } else if byte >= 32 and byte < 127 {
        yield (bytes.from_ints([byte]) ?? b"").utf8() ?? "?"
      } else { yield f"\\x{DIGITS.byte_slice(byte / 16, 1)}{DIGITS.byte_slice(byte % 16, 1)}" }
    }
  }
  f"\"{parts.join("")}\""
}

## One recorded run, as stored in a corpus file: text fields hold UTF-8 without
## NUL and the matching `_hex` field holds anything else.
export type Stored = {name: Str, flags: Str, args: List[Str], input: Str, input_hex: Str, status: Int, stdout: Str, stdout_hex: Str, stderr: Str, stderr_hex: Str}

# Directory st_size is a property of the host filesystem, while regular-file
# sizes remain part of the frozen GNU oracle and must still compare exactly.
pure replace_expected_row(data: Bytes, case_name: Str, before: Str, after: Str) -> Result[Bytes, Error] {
  let text = data as Str
  let at = text.find(before) ?? -1
  return Err(error.failure(f"{case_name}: missing frozen directory-size row {hex(bytes.from_text(before))}")) when at < 0
  let end = at + before.byte_len()
  return Err(error.failure(f"{case_name}: repeated frozen directory-size row {hex(bytes.from_text(before))}")) when text.byte_slice(end).find(before) != null
  Ok(bytes.from_text(text.byte_slice(0, length: at) + after + text.byte_slice(end)))
}

proc fixture_directory_size(root: Path, relative: Str) [fs, error] -> Result[Int, Error] {
  let metadata = fs.stat(fp"{root}/{relative}", follow_symlinks: true)?
  return Err(error.failure(f"expected fixture directory at {relative}")) when metadata.kind != "dir"
  Ok(metadata.size)
}

proc update_ls_directory_sizes(data: Bytes, root: Path, case_name: Str) [fs, error] -> Result[Bytes, Error] {
  return Err(error.failure(f"{case_name}: unterminated normalized -ls output")) when ! data.is_empty() and data.byte_at(data.len() - 1) != 10
  var output = []
  var start = 0
  for at in range(data.len()) {
    continue when data.byte_at(at) != 10
    let line = data[start..at]
    if line.is_empty() {
      output += [line, b"\n"]
      start = at + 1
      continue
    }

    var fields = []
    var begins = []
    var ends = []
    var cursor = 0
    while fields.len() < 10 {
      while cursor < line.len() and line.byte_at(cursor) == 32 { cursor += 1 }
      let begin = cursor
      while cursor < line.len() and line.byte_at(cursor) != 32 { cursor += 1 }
      break when begin == cursor
      begins += [begin]
      ends += [cursor]
      fields += [line[begin..cursor]]
    }
    if fields.len() != 10 or fields[0] != b"-" or fields[1] != b"-" or fields[4] != b"U" or fields[5] != b"G" {
      return Err(error.failure(f"{case_name}: unsupported normalized -ls row {hex(line)}"))
    }
    while cursor < line.len() and line.byte_at(cursor) == 32 { cursor += 1 }
    let listed_path = line[cursor..]
    return Err(error.failure(f"{case_name}: missing path in normalized -ls row {hex(line)}")) when listed_path.is_empty()
    if fields[2].starts_with(b"d") {
      let full_path = if listed_path == b"tree" or listed_path.starts_with(b"tree/") {
        bytes.concat([root.bytes(), b"/", listed_path]) as Path
      } else if listed_path == b"/fixture" or listed_path.starts_with(b"/fixture/") {
        bytes.concat([root.bytes(), listed_path[8..]]) as Path
      } else {
        return Err(error.failure(f"{case_name}: unsupported directory path in -ls row {hex(listed_path)}"))
      }
      let metadata = fs.stat(full_path, follow_symlinks: true)?
      return Err(error.failure(f"{case_name}: -ls directory row resolves to {metadata.kind}")) when metadata.kind != "dir"
      let replacement = bytes.from_text(f"{metadata.size}")
      output += [bytes.concat([line[0..begins[6]], replacement, line[ends[6]..]]), b"\n"]
    } else {
      output += [line, b"\n"]
    }
    start = at + 1
  }
  if start < data.len() { output += [data[start..]] }
  Ok(bytes.concat([@output]))
}

proc may_print_directory_size(c: Case, root: Path) [fs, error] -> Result[Bool, Error] {
  var expects_format = false
  var prints_size = false
  var type_argument = false
  var selects_only_files = false
  var uses_or = false
  for arg in c.args {
    if expects_format {
      prints_size = prints_size or arg.find("%s") != null
      expects_format = false
    }
    if arg in ["-printf", "-fprintf"] { expects_format = true }
    if type_argument {
      selects_only_files = selects_only_files or arg == "f"
      type_argument = false
    }
    if arg == "-type" { type_argument = true }
    if arg in ["-o", "-or"] { uses_or = true }
  }
  return Ok(false) when ! prints_size or (selects_only_files and ! uses_or)

  for arg in c.args {
    continue when arg.starts_with("-")
    let start = if arg.starts_with("/") { fp"{arg}" } else { fp"{root}/{arg}" }
    return Ok(fs.stat(start, follow_symlinks: true)?.kind == "dir")
  }
  Err(error.failure(f"{c.name}: cannot locate find start path for a %s format"))
}

proc update_expected_directory_sizes(c: Case, expected: Bytes, root: Path) [fs, error] -> Result[Bytes, Error] {
  return update_ls_directory_sizes(expected, root, c.name) when "-ls" in c.args
  if c.name == "printf_s" {
    let size = fixture_directory_size(root, "tree/sizes")?
    return replace_expected_row(expected, c.name, "180 sizes\n", f"{size} sizes\n")
  }
  if c.name == "fprintf" {
    var updated = expected
    let sub_size = fixture_directory_size(root, "tree/sub")?
    updated = replace_expected_row(updated, c.name, "sub:80\n", f"sub:{sub_size}\n")?
    let deep_size = fixture_directory_size(root, "tree/sub/deep")?
    updated = replace_expected_row(updated, c.name, "deep:100\n", f"deep:{deep_size}\n")?
    let deeper_size = fixture_directory_size(root, "tree/sub/deep/deeper")?
    updated = replace_expected_row(updated, c.name, "deeper:60\n", f"deeper:{deeper_size}\n")?
    return Ok(updated)
  }
  if c.name == "printf_n_directive_names" {
    let size = fixture_directory_size(root, "tree/times")?
    return replace_expected_row(expected, c.name, "tree/times d 755 100\n", f"tree/times d 755 {size}\n")
  }
  if may_print_directory_size(c, root) {
    return Err(error.failure(f"{c.name}: unsupported directory-size output format"))
  }
  Ok(expected)
}

## The fixture fixes atime/mtime, but the filesystem owns ctime. Keep every
## recorded GNU row and replace only its year with that file's UTC ctime year.
export pure ctime_year_rows(expected: Bytes, years: Map[Str]) -> Result[Bytes, Error] {
  let rows = (expected.utf8() ?? "").split("\n")
  if rows.len() != 4 or rows[3] != "" {
    return Err(error.failure("printf_C_ctime_year: expected three terminated frozen rows"))
  }
  var names: List[Str] = []
  var output: List[Str] = []
  for index in range(3) {
    let row = rows[index]
    if !rx"^[0-9]{4}-(new|mid|old)$".matches(row) {
      return Err(error.failure("printf_C_ctime_year: invalid frozen row"))
    }
    let name = row.byte_slice(5)
    if name in names { return Err(error.failure("printf_C_ctime_year: duplicate frozen row")) }
    names += [name]
    let year = years.get(name) ?? ""
    if !rx"^[0-9]{4}$".matches(year) {
      return Err(error.failure("printf_C_ctime_year: missing or invalid fixture year"))
    }
    output += [f"{year}-{name}\n"]
  }
  Ok(bytes.from_text(output.join("")))
}

proc expected_ctime_year(c: Case, expected: Bytes, root: Path) [fs, time, error] -> Result[Bytes, Error] {
  if c.args != ["tree/times", "-type", "f", "-printf", "%CY-%f\\n"] or c.flags != "s" {
    return Err(error.failure("printf_C_ctime_year: unsupported frozen command"))
  }
  var years: Map[Str] = {}
  for name in ["new", "mid", "old"] {
    let metadata = fs.stat(fp"{root}/tree/times/{name}", follow_symlinks: false)?
    if metadata.kind != "file" {
      return Err(error.failure(f"printf_C_ctime_year: expected fixture file {name}"))
    }
    years[name] = time.format(metadata.ctime_ns, "%F", utc: true)?.byte_slice(0, 4)
  }
  ctime_year_rows(expected, years)
}

## Run the cases of a JSON Lines corpus whose position leaves `part` when
## divided by `parts` (so several tests can share the work) and describe each
## difference from the recorded GNU output; an empty list means the applet
## matches.
export proc run_corpus(xsh_bin: Path, script: Path, corpus: Path, root: Path, work: Path, part: Int, parts: Int) [fs, process, time, error] -> Result[List[Str], Error] {
  let identity = unix.id()?
  var position = -1
  let failures = collect {
    for line in corpus.read_text()?.split("\n") {
      continue when line == ""
      position += 1
      continue when position % parts != part
      let stored = json.decode(line)?.require(Stored)?
      let c: Case = Case(name: stored.name, flags: stored.flags, input: stored_bytes(stored.input, stored.input_hex), args: stored.args)
      continue when "n" in c.flags and identity.euid == 0
      let frozen_out = resolve_ids(stored.stdout, identity.uid, identity.gid) |> stored_bytes(_, stored.stdout_hex)
      let adjusted_out = if c.name == "printf_C_ctime_year" { expected_ctime_year(c, frozen_out, root)? } else { frozen_out }
      let seen = invoke(xsh_bin, script, root, work, c)?
      let status = stored.status
      let expected_out = update_expected_directory_sizes(c, adjusted_out, root)?
      let expected_err = stored_bytes(stored.stderr, stored.stderr_hex)
      yield f"{c.name}: exit {seen.status}, expected {status}" when seen.status != status
      if ! same_output(c, expected_out, seen.stdout) {
        yield f"{c.name}: stdout {show(seen.stdout)} expected {show(expected_out)}"
      }

      if ! same_errors(c, expected_err, seen.stderr) {
        yield f"{c.name}: stderr {show(seen.stderr)} expected {show(expected_err)}"
      }
    }
  }
  Ok(failures)
}
