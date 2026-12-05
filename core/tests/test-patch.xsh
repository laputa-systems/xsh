use data.patch.tree
use support.fixture_links

type Ran = {status: Int, stdout: Str, stderr: Str}

proc invoke(ctx: TestContext, args: List[Str], input = b"", vars: Record = {LC_ALL: "C", TERM: "xterm"}, cwd: Path? = null) [fs, process, error] -> Result[Ran] {
  let root = test.temp_dir(ctx, name: "patch-capture")?
  let out = fp"{root}/out"
  let err = fp"{root}/err"
  let script = fp"{ctx.core_dir}/patch.xsh"
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin.display(), script.display(), "--"].extend(args), cwd ?? root, vars, input, out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_bytes()?.utf8()?, stderr: err.read_text()?})
}

test test_patch_applies_unified_stdin { |ctx|
  let root = test.temp_dir(ctx, name: "patch-root")?
  let target = fp"{root}/file"
  target.write("old\n")
  let patch_text = b"--- a/file\n+++ b/file\n@@ -1 +1 @@\n-old\n+new\n"
  let result = invoke(ctx, ["-p1", "-d", root.display()], patch_text)?
  assert result.status == 0, result.stderr
  assert target.read_text()? == "new\n"
}

test test_patch_rejects_escape_and_checks_dry_run { |ctx|
  let root = test.temp_dir(ctx, name: "patch-root")?
  let escaped = invoke(ctx, ["-p0", "-d", root.display()], b"--- /dev/null\n+++ ../outside\n@@ -0,0 +1 @@\n+bad\n")?
  assert escaped.status != 0
  assert !fp"{root}/../outside".exists()?
  fp"{root}/file".write("old\n")
  let dry = invoke(ctx, ["--dry-run", "-d", root.display()], b"--- file\n+++ file\n@@ -1 +1 @@\n-old\n+new\n")?
  assert dry.status == 0, dry.stderr
  assert dry.stdout == "checking file file\n"
  assert fp"{root}/file".read_text()? == "old\n"
}

test test_patch_named_original_and_input_file { |ctx|
  let root = test.temp_dir(ctx, name: "patch-original")?
  let target = fp"{root}/target"
  target.write("old\n")
  let input = test.temp_file(ctx, name: "patch-input", contents: b"--- old-name\n+++ new-name\n@@ -1 +1 @@\n-old\n+new\n")?
  let result = invoke(ctx, [target.display(), input.display()])?
  assert result.status == 0, result.stderr
  assert target.read_text()? == "new\n"
}

test test_patch_multi_file_failure_keeps_prior_applied_file { |ctx|
  let root = test.temp_dir(ctx, name: "patch-multi")?
  fp"{root}/first".write("old\n")
  fp"{root}/second".write("different\n")
  let input = b"--- first\n+++ first\n@@ -1 +1 @@\n-old\n+new\n--- second\n+++ second\n@@ -1 +1 @@\n-old\n+new\n"
  let result = invoke(ctx, ["-d", root.display()], input)?
  assert result.status == 1
  assert fp"{root}/first".read_text()? == "new\n"
  assert fp"{root}/second".read_text()? == "different\n"
}

pure hex_digit(byte: Int) -> Int {
  return byte - 48 when byte >= 48 and byte <= 57
  return byte - 55 when byte >= 65 and byte <= 70
  return byte - 87 when byte >= 97 and byte <= 102
  -1
}

# A stored file name with its %XX escapes turned back into bytes.
pure decode_name(name: Str) -> Bytes {
  let raw = bytes.from_text(name)
  var at = 0
  let output = collect {
    while at < raw.len() {
      let byte = raw.byte_at(at) ?? 0
      let high = hex_digit(raw.byte_at(at + 1) ?? 0)
      let low = hex_digit(raw.byte_at(at + 2) ?? 0)
      if byte == 37 and high >= 0 and low >= 0 {
        yield high * 16 + low
        at += 3
      } else {
        yield byte
        at += 1
      }
    }
  }
  bytes.from_ints(output) ?? b""
}

# A real file name as the corpus stores it: anything outside letters, digits,
# and `._-/` is written as %XX, so the repository holds no names that need
# quoting.
pure encode_name(name: Str) -> Str {
  var output = ""
  for byte in bytes.from_text(name) {
    let safe = (byte >= 48 and byte <= 57) or (byte >= 65 and byte <= 90) or (byte >= 97 and byte <= 122) or byte == 46 or byte == 95 or byte == 45 or byte == 47
    if safe {
      output += (bytes.from_ints([byte]) ?? b"").utf8() ?? ""
    } else {
      let digits = "0123456789ABCDEF"
      output += "%" + digits.byte_slice(byte / 16, length: 1) + digits.byte_slice(byte % 16, length: 1)
    }
  }
  output
}

# Octal permission text such as "644" as a number.
pure octal(text: Str) -> Int {
  var value = 0
  for digit in text { value = value * 8 + (digit.parse_int() ?? 0) }
  value
}

# What one corpus case produced, compared with what GNU patch produced and
# recorded under `out/`. Returns a description of each difference.
proc check_case(ctx: TestContext, root: Path) [fs, process, env, error] -> Result[List[Str], Error] {
  let name = root.name()
  let work = test.temp_dir(ctx, name: "patch-case")?
  # A case with no starting files has no `in` directory: git cannot keep an
  # empty directory, so the tree is created empty instead of copied.
  if fp"{root}/in".exists() {
    let _ = fs.copy_tree(fp"{root}/in", fp"{work}/w")?
  } else {
    fp"{work}/w".mkdir()
  }
  fixture_links.create_fixture_links(fp"{root}/in", fp"{work}/w")
  # Stored names are percent-encoded; restore them, deepest first.
  let encoded = collect {
    for entry in fs.walk(fp"{work}/w", hidden: true)? {
      yield entry.path.display() when entry.path.display().find("%") != null
    }
  }
  let ascending = encoded |> sort
  var position = ascending.len()
  while position > 0 {
    position -= 1
    let old = ascending[position]
    let at = old.find("/w/") ?? 0
    let decoded_tail = decode_name(old.byte_slice(at + 3))
    let parent = fp"{work}/w"
    fp"{old}".rename(to: bytes.concat([parent.bytes(), b"/", decoded_tail]) as Path)
  }
  # Empty directories are not kept by git either. Every directory of the
  # recorded final tree is created up front: GNU patch makes missing parents
  # silently, so a directory that existed before and one that patch would have
  # made leave the same final tree and the same output.
  for row in fp"{root}/out/manifest".read_lines()? {
    if row.starts_with("d ") {
      let relative = row.byte_slice(4)
      if relative != "" and relative != "." and !fp"{work}/w/{relative}".exists() { fp"{work}/w/{relative}".mkdir() }
    }
  }
  var mtimes = []
  if fp"{root}/mtimes".exists() { mtimes = fp"{root}/mtimes".read_lines()?.collect() }
  if fp"{root}/setup".exists() {
    for line in fp"{root}/setup".read_lines()? {
      let words = line.split(" ")
      if words[0] == "chmod" { fp"{work}/w/{words[2]}".chmod(octal(words[1])) }
      if words[0] == "touch" {
        let seconds = words[1] as Int
        fs.set_times(fp"{work}/w/{words[2]}", atime_sec: seconds, mtime_sec: seconds)
      }
    }
  }
  var arguments = []
  if fp"{root}/args".exists() { arguments = fp"{root}/args".read_lines()?.collect() }
  var input = b""
  if fp"{root}/stdin".exists() { input = fp"{root}/stdin".read_bytes()? }
  var recorded_env = ""
  if fp"{root}/env".exists() { recorded_env = fp"{root}/env".read_text()? }
  var vars: Record = {LC_ALL: "C", TERM: "xterm"}
  if recorded_env.starts_with("PATCH_VERSION_CONTROL=") {
    vars = {LC_ALL: "C", TERM: "xterm", PATCH_VERSION_CONTROL: recorded_env.byte_slice(22).trim()}
  } else if recorded_env.starts_with("POSIXLY_CORRECT=") {
    vars = {LC_ALL: "C", TERM: "xterm", POSIXLY_CORRECT: recorded_env.byte_slice(16).trim()}
  } else if recorded_env.starts_with("QUOTING_STYLE=") {
    vars = {LC_ALL: "C", TERM: "xterm", QUOTING_STYLE: recorded_env.byte_slice(14).trim()}
  } else if recorded_env.starts_with("VERSION_CONTROL=") {
    vars = {LC_ALL: "C", TERM: "xterm", VERSION_CONTROL: recorded_env.byte_slice(16).trim()}
  }
  let out = fp"{work}/stdout"
  let err = fp"{work}/stderr"
  let script = fp"{ctx.core_dir}/patch.xsh"
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin.display(), script.display(), "--"].extend(arguments), fp"{work}/w", vars, input, out, err)
  let status = process.run(plan)?
  var problems = []
  let expected_status = fp"{root}/out/status".read_text()?.trim() as Int
  if status.exit_code()? != expected_status {
    problems += [f"{name}: exit status {status.exit_code()?}, expected {expected_status}"]
  }
  let expected_out = fp"{root}/out/stdout".read_bytes()?
  if out.read_bytes()? != expected_out {
    problems += [f"{name}: stdout differs\n--- expected\n{expected_out.utf8() ?? "(binary)"}--- actual\n{out.read_bytes()?.utf8() ?? "(binary)"}"]
  }
  let expected_err = fp"{root}/out/stderr".read_bytes()?
  if err.read_bytes()? != expected_err {
    problems += [f"{name}: stderr differs\n--- expected\n{expected_err.utf8() ?? "(binary)"}--- actual\n{err.read_bytes()?.utf8() ?? "(binary)"}"]
  }
  let manifest = tree.describe(fp"{work}/w", mtimes)?
  let expected_manifest = fp"{root}/out/manifest".read_lines()?.collect()
  if manifest != expected_manifest {
    problems += [f"{name}: tree differs\n--- expected\n{expected_manifest.join("\n")}\n--- actual\n{manifest.join("\n")}"]
    return Ok(problems)
  }
  for row in expected_manifest {
    continue unless row.starts_with("f ")
    # An unreadable file's content cannot be compared.
    continue when (row.byte_slice(2, length: 1).parse_int() ?? 0) < 4
    var relative = row.byte_slice(4)
    let stamp = relative.find(" mtime=") ?? -1
    if stamp >= 0 { relative = relative.byte_slice(0, stamp) }
    let encoded_name = encode_name(relative)
    let stored = fp"{root}/out/tree/{encoded_name}"
    let wanted = if stored.exists() { stored.read_bytes()? } else { fp"{root}/in/{encoded_name}".read_bytes()? }
    let actual = fp"{work}/w/{relative}".read_bytes()?
    if actual != wanted {
      problems += [f"{name}: content of {relative} differs\n--- expected\n{wanted.utf8() ?? "(binary)"}--- actual\n{actual.utf8() ?? "(binary)"}"]
    }
  }
  # Cases that leave unwritable directories must not block cleanup.
  for row in expected_manifest {
    if row.starts_with("d ") {
      let relative = row.byte_slice(4)
      if fp"{work}/w/{relative}".exists() { fp"{work}/w/{relative}".chmod(493) }
    }
  }
  Ok(problems)
}

# Each directory under data/patch is one case recorded from GNU patch: the
# starting tree, the arguments, standard input, and the exact standard
# output, standard error, exit status, and resulting tree. The cases are
# split over several tests so the runner can work on them in parallel.
proc run_shard(ctx: TestContext, shard: Int, shards: Int) [fs, process, env, error] {
  let corpus = fp"{ctx.core_dir}/tests/data/patch"
  let names = collect {
    for entry in fs.children(corpus, stat: true)? {
      yield entry.name when entry.kind == "dir"
    }
  }
  let ordered = names |> sort
  var count = 0
  let problems = collect {
    for index in range(ordered.len()) {
      continue when index % shards != shard
      let name = ordered[index]
      continue when name in ["unreadable-target", "read-only-file-default", "output-file-in-unwritable-directory", "read-only-file-fail", "patch-file-unreadable", "reject-file-in-unwritable-directory", "read-only-file-quiet"]
      continue unless fp"{corpus}/{name}/out/status".exists()
      count += 1
      yield @check_case(ctx, fp"{corpus}/{name}")?
    }
  }
  assert count > 0, "no recorded cases in this shard"
  assert problems.is_empty(), f"{problems.len()} differences in {count} cases:\n{problems.join("\n")}"
  Ok()
}

test test_patch_recorded_results_permissions { |ctx|
  if unix.id()?.euid == 0 { test.skip("root bypasses file and directory permission checks") }
  let corpus = fp"{ctx.core_dir}/tests/data/patch"
  let problems = collect {
    for name in ["unreadable-target", "read-only-file-default", "output-file-in-unwritable-directory", "read-only-file-fail", "patch-file-unreadable", "reject-file-in-unwritable-directory", "read-only-file-quiet"] { yield @check_case(ctx, fp"{corpus}/{name}")? }
  }
  assert problems.is_empty(), problems.join("\n")
}

test test_patch_recorded_results_shard_0 { |ctx| run_shard(ctx, 0, 8) }
test test_patch_recorded_results_shard_1 { |ctx| run_shard(ctx, 1, 8) }
test test_patch_recorded_results_shard_2 { |ctx| run_shard(ctx, 2, 8) }
test test_patch_recorded_results_shard_3 { |ctx| run_shard(ctx, 3, 8) }
test test_patch_recorded_results_shard_4 { |ctx| run_shard(ctx, 4, 8) }
test test_patch_recorded_results_shard_5 { |ctx| run_shard(ctx, 5, 8) }
test test_patch_recorded_results_shard_6 { |ctx| run_shard(ctx, 6, 8) }
test test_patch_recorded_results_shard_7 { |ctx| run_shard(ctx, 7, 8) }

# GNU patch prints its own copyright banner; the applets here announce
# themselves with the project's common version line instead.
test test_patch_version_uses_project_banner { |ctx|
  let result = invoke(ctx, ["--version"])?
  assert result.status == 0, result.stderr
  assert result.stdout.starts_with("patch (XSH core)"), result.stdout
}
