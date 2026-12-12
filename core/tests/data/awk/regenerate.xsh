##! Regenerates cases.json and the matrix groups for test-awk.xsh from the GNU awk oracle.
##!
##! Run from the repository root:
##!   xsh core/tests/data/awk/regenerate.xsh -- generate [--reuse] [--stable]   # run gawk, rewrite cases.json
##!   xsh core/tests/data/awk/regenerate.xsh -- groups         # rewrite the native test's grouped fixture files
##!   xsh core/tests/data/awk/regenerate.xsh -- check-groups   # verify exact grouped fixture and shard coverage
##! The case definitions live in cases.xsh. `generate` needs a container runtime and the xsh-oracle image
##! (dev/reference/oracle.sh); with --reuse it runs only the cases whose inputs have no recorded result, and with
##! --stable it runs them twice and drops the cases whose results differ. `groups`, `check-groups` and the native
##! test need no container. Expected output is whatever gawk 5.3.2 (default mode, UTF-8 locale) produced: the
##! directory of the run is rendered as @DIR@, and every argument spelled @DIR@/name is substituted before the run.
use cases

## One row of cases.json, as the native test reads it. Mappings are lists of [key, value] pairs; text that is not
## valid UTF-8 is in the matching `_b64` field instead.
type Stored = {
  name: Str,
  args: List[Str],
  stdin: Str,
  stdin_b64: Str,
  files: List[List[Str]],
  files_b64: List[List[Str]],
  modes: List[List[Str]],
  links: List[List[Str]],
  dirs: List[Str],
  env: List[List[Str]],
  stdout: Str,
  stdout_b64: Str,
  stderr: Str,
  stderr_b64: Str,
  status: Int,
  xsh: List[List[Str]],
  loose: List[Str],
}

# What GNU awk printed for one case.
type Outcome = {stdout: Bytes, stderr: Bytes, status: Int}

# A text field and its base64 form: one of the two is empty.
type Split = {text: Str, packed: Str}

# The native test reads each group in shards of this many cases.
const shard_size = 8

# Each group of the native test owns the cases whose names start with one of its prefixes.
const families = [
  {
    family: "patterns_and_records",
    prefixes: [
      "pat_",
      "rs_",
    ],
  },
  {
    family: "fields_and_separators",
    prefixes: [
      "fld_",
      "fs_",
    ],
  },
  {
    family: "getline",
    prefixes: [
      "get_",
    ],
  },
  {
    family: "printf",
    prefixes: [
      "printf",
    ],
  },
  {
    family: "strings",
    prefixes: [
      "str_",
    ],
  },
  {
    family: "numbers",
    prefixes: [
      "num_",
    ],
  },
  {
    family: "arrays_and_functions",
    prefixes: [
      "arr_",
      "fn_",
    ],
  },
  {
    family: "streams_and_processes",
    prefixes: [
      "io_",
    ],
  },
  {
    family: "options_and_uninitialized",
    prefixes: [
      "opt_",
    ],
  },
  {
    family: "grammar",
    prefixes: [
      "gram_",
    ],
  },
  {
    family: "regex",
    prefixes: [
      "rx_",
      "rxdyn_",
    ],
  },
  {
    family: "for_in_order_and_non_utf8_bytes",
    prefixes: [
      "ord_",
      "bin_",
    ],
  },
  {
    family: "lexical_forms",
    prefixes: [
      "lex_",
    ],
  },
  {
    family: "special_variables",
    prefixes: [
      "sv_",
    ],
  },
  {
    family: "declaration_and_newline_diagnostics",
    prefixes: [
      "diag_declname_",
      "diag_newline_in_",
    ],
  },
  {
    family: "rule_and_regexp_constant_diagnostics",
    prefixes: [
      "diag_rule_noaction_",
      "diag_regexconst_",
      "diag_string_end_",
    ],
  },
  {
    family: "source_end_diagnostics",
    prefixes: [
      "diag_source_end_",
      "file_syntax_",
    ],
  },
  {
    family: "untyped_variables",
    prefixes: [
      "typing_",
    ],
  },
  {
    family: "assignment_targets",
    prefixes: [
      "assign_",
      "field_assign_",
    ],
  },
  {
    family: "arithmetic_and_bit_functions",
    prefixes: [
      "arith_",
    ],
  },
  {
    family: "builtin_argument_counts",
    prefixes: [
      "arity_",
    ],
  },
  {
    family: "regexp_syntax_first_half",
    prefixes: [
      "regexp_syntax_0",
      "regexp_syntax_1",
    ],
  },
  {
    family: "regexp_syntax_second_half",
    prefixes: [
      "regexp_syntax_2",
      "regexp_syntax_3",
      "regexp_syntax_4",
      "regexp_syntax_5",
      "regexp_syntax_6",
      "regexp_syntax_7",
      "regexp_syntax_8",
      "regexp_syntax_9",
    ],
  },
  {
    family: "gnu_variables_and_field_modes",
    prefixes: [
      "gnu_",
    ],
  },
  {
    family: "program_files_and_includes",
    prefixes: [
      "include_",
      "option_",
    ],
  },
  {
    family: "dialect_options",
    prefixes: [
      "mode_",
    ],
  },
]

pure split_text(data: Bytes) -> Split {
  if let Ok(text) = data.utf8() { {text, packed: ""} } else { {text: "", packed: data.base64()} }
}

pure joined(data: Bytes) -> Str {
  data.utf8() ?? ""
}

# The committed shape of one case: every field present, typed uniformly.
pure stored(case: cases.Case, outcome: Outcome) -> Stored {
  let stdin = split_text(case.stdin)
  let stdout = split_text(outcome.stdout)
  let stderr = split_text(outcome.stderr)
  {
    name: case.name,
    args: case.args,
    stdin: stdin.text,
    stdin_b64: stdin.packed,
    files: [[file.name, file.text] for file in case.files],
    files_b64: [],
    modes: [[mode.name, f"{mode.mode}"] for mode in case.modes],
    links: [[link.name, link.target] for link in case.links],
    dirs: case.dirs,
    env: [[variable.name, variable.value] for variable in case.env],
    stdout: stdout.text,
    stdout_b64: stdout.packed,
    stderr: stderr.text,
    stderr_b64: stderr.packed,
    status: outcome.status,
    xsh: [[override.channel, override.value] for override in case.xsh],
    loose: case.loose,
  }
}

# What determines the oracle's answer for a case, to reuse a recorded one.
proc key(row: Stored) [error] -> Result[Str] {
  let parts = [
    json.encode(row.args)?,
    json.encode(row.stdin)?,
    json.encode(row.stdin_b64)?,
    json.encode(row.files)?,
    json.encode(row.files_b64)?,
    json.encode(row.modes)?,
    json.encode(row.links)?,
    json.encode(row.dirs)?,
    json.encode(row.env)?,
  ]
  Ok(parts.join("\n"))
}

# One row as Python's json.dump wrote it: fields in declaration order, compact separators, non-ASCII text kept.
proc encoded(row: Stored) [error] -> Result[Str] {
  let fields = [
    f"\"name\":{json.encode(row.name)?}",
    f"\"args\":{json.encode(row.args)?}",
    f"\"stdin\":{json.encode(row.stdin)?}",
    f"\"stdin_b64\":{json.encode(row.stdin_b64)?}",
    f"\"files\":{json.encode(row.files)?}",
    f"\"files_b64\":{json.encode(row.files_b64)?}",
    f"\"modes\":{json.encode(row.modes)?}",
    f"\"links\":{json.encode(row.links)?}",
    f"\"dirs\":{json.encode(row.dirs)?}",
    f"\"env\":{json.encode(row.env)?}",
    f"\"stdout\":{json.encode(row.stdout)?}",
    f"\"stdout_b64\":{json.encode(row.stdout_b64)?}",
    f"\"stderr\":{json.encode(row.stderr)?}",
    f"\"stderr_b64\":{json.encode(row.stderr_b64)?}",
    f"\"status\":{row.status}",
    f"\"xsh\":{json.encode(row.xsh)?}",
    f"\"loose\":{json.encode(row.loose)?}",
  ]
  Ok("{" + fields.join(",") + "}")
}

proc write_rows(file: Path, rows: List[Stored]) [fs, error] {
  let texts = [encoded(row)? for row in rows]
  file.write("[" + texts.join(",") + "]\n")
}

pure bytes_replaced(data: Bytes, old: Bytes, new: Bytes) -> Bytes {
  let pieces = data.split(old)
  var parts: List[Bytes] = [pieces[0]]
  for piece in pieces[1..] {
    parts += [new, piece]
  }

  bytes.concat(parts)
}

pure shell_quoted(text: Str) -> Str {
  f"'{text.replace("'", with: r"'\''")}'"
}

# Creates the files, modes, links and directories of `case` and its standard input in `directory`.
proc stage(case: cases.Case, directory: Path) [fs, error] {
  for {name, text} in case.files {
    let file = fp"{directory}/{name}"
    file.parent().mkdir()
    file.write(text)
  }

  for {name, mode} in case.modes {
    fp"{directory}/{name}".chmod(mode)
  }

  for {name, target} in case.links {
    fp"{directory}/{name}".symlink(to: fp"{target}")
  }

  for name in case.dirs {
    fp"{directory}/{name}".mkdir()
  }

  fp"{directory}/.stdin".write(case.stdin)
}

pure oracle_script(case: cases.Case) -> Str {
  let exports = [f"export {name}={shell_quoted(value)}; " for {name, value} in case.env].join("")
  "ln -s /usr/bin/gawk /tmp/awk; export LC_ALL=C.UTF-8; ulimit -f 20000; " + exports + "timeout 20 /tmp/awk \"$@\" < .stdin > /tmp/out 2> /tmp/err; echo $? > /tmp/st; " + "cp /tmp/out /fixture/.out; cp /tmp/err /fixture/.err; cp /tmp/st /fixture/.st"
}

# Runs `case` under GNU awk in the oracle container. Null when the oracle left no results.
proc run_oracle(case: cases.Case, oracle: Path) [fs, process, error] -> Result[Outcome?] {
  tempdir directory {
    let root = directory
    root.chmod(511)
    stage(case, root)
    let args = [arg.replace("@DIR@", with: "/fixture") for arg in case.args]
    let script = oracle_script(case)
    let _ = run.status $oracle --mount $root --rw -- sh -c $script sh @args < /dev/null > /dev/null 2> /dev/null
    let results = [fp"{root}/.out", fp"{root}/.err", fp"{root}/.st"]
    for file in results {
      return Ok(null) unless file.exists()
    }

    let status_text = joined(fp"{root}/.st".read_bytes()?).trim()
    let outcome: Outcome? = {
      stdout: bytes_replaced(fp"{root}/.out".read_bytes()?, b"/fixture", b"@DIR@"),
      stderr: bytes_replaced(fp"{root}/.err".read_bytes()?, b"/fixture", b"@DIR@"),
      status: if status_text.is_empty() { 0 } else { status_text as Int },
    }
    outcome
  }
}

proc table() [error] -> Result[List[cases.Case]] {
  let rows = cases.all()?
  var names: Map[Bool] = {}
  for row in rows {
    assert names.get(row.name) is Err(_), f"duplicate case {row.name}"
    names = names.set(row.name, true)
  }

  Ok(rows)
}

proc data_dir() [fs, error] -> Result[Path] {
  Ok(fp"{fs.cwd()?}/core/tests/data/awk")
}

proc recorded() [fs, error] -> Result[List[Stored]] {
  let file = fp"{data_dir()?}/cases.json"
  return Ok([]) unless file.exists()
  let decoded = json.decode(file.read_text()?)?
  Ok(decoded.require()?)
}

# The rows of each group, in the order of `families`. Every case belongs to exactly one group.
proc groups_of(rows: List[Stored]) [error] -> Result[List[List[Stored]]] {
  var grouped: List[List[Stored]] = [[] for _ in families]
  for row in rows {
    let owners = [
      index
      for index in range(families.len())
      if families[index].prefixes |> any { |prefix| row.name.starts_with(prefix) }
    ]
    assert owners.len() == 1, f"matrix case {row.name} belongs to {owners.len()} groups"
    grouped[owners[0]] += [row]
  }

  Ok(grouped)
}

proc write_groups(rows: List[Stored]) [fs, error] -> Result[Int] {
  let grouped = groups_of(rows)?
  let directory = fp"{data_dir()?}/matrix"
  directory.mkdir()
  for index in range(families.len()) {
    write_rows(fp"{directory}/{families[index].family}.json", grouped[index])
  }

  Ok(families.len())
}

pure decimal(text: Str) -> Int {
  var value = 0
  for digit in text {
    value = value * 10 + (digit.parse_int() ?? 0)
  }

  value
}

## Runs every case under GNU awk and rewrites cases.json and the matrix groups.
cli main generate(reuse = false, stable = false) {
  let oracle = fp"{fs.cwd()?}/dev/reference/oracle.sh"
  let all = table()?
  var answers: Map[Outcome] = {}
  if reuse {
    for row in recorded()? {
      answers = answers.set(
        key(row)?,
        {
          stdout: stored_bytes(row.stdout, row.stdout_b64)?,
          stderr: stored_bytes(row.stderr, row.stderr_b64)?,
          status: row.status,
        },
      )
    }
  }

  let todo = [case for case in all if answers.get(key(stored(case, empty_outcome()))?) is Err(_)]
  let fresh = todo |> par-map(jobs: 6) { |case| run_oracle(case, oracle)? } |> collect()
  let again = if stable { todo |> par-map(jobs: 6) { |case| run_oracle(case, oracle)? } |> collect() } else { fresh }
  var dropped: Map[Bool] = {}
  for index in range(todo.len()) {
    let case = todo[index]
    let first = fresh[index]
    assert first != null, f"oracle failed for {case.name}"
    if stable and first != again[index] {
      print f"unstable oracle result, case dropped from the matrix: {case.name}"
      dropped = dropped.set(case.name, true)
      continue
    }

    answers = answers.set(key(stored(case, empty_outcome()))?, first ?? empty_outcome())
  }

  let out: List[Stored] = collect {
    for case in all {
      continue when dropped.get(case.name) is Ok(_)
      yield stored(case, answers.get(key(stored(case, empty_outcome()))?)?)
    }
  }
  write_rows(fp"{data_dir()?}/cases.json", out)
  let _ = write_groups(out)?
  print f"wrote {out.len()} cases"
}

pure empty_outcome() -> Outcome {
  {stdout: b"", stderr: b"", status: 0}
}

proc stored_bytes(text: Str, packed: Str) [error] -> Result[Bytes] {
  if packed.is_empty() { Ok(bytes.from_text(text)) } else { Ok(packed.base64_decode()?) }
}

## Rewrites the native test's grouped fixture files from cases.json.
cli main groups() {
  let rows = recorded()?
  let count = write_groups(rows)?
  print f"wrote {count} AWK matrix groups for {rows.len()} fixtures"
}

## Verifies that the grouped fixture files match cases.json and that test-awk.xsh declares exactly one test for each
## shard of each group.
cli main check_groups() {
  let rows = recorded()?
  let grouped = groups_of(rows)?
  let directory = fp"{data_dir()?}/matrix"
  for index in range(families.len()) {
    let file = fp"{directory}/{families[index].family}.json"
    assert file.exists()?, f"missing AWK matrix group file: {file}"
    let actual: List[Stored] = json.decode(file.read_text()?)?.require()?
    assert actual == grouped[index], f"AWK matrix group {families[index].family} differs from cases.json"
  }

  let declaration = rx"""^test test_awk_matrix_(.+)_shard_([0-9]{3}) \{ \|ctx\| check_matrix_shard\(ctx, "([a-z0-9_]+)", ([0-9]+)\) \}$"""
  var declared: Map[List[Int]] = {}
  for line in fp"{fs.cwd()?}/core/tests/test-awk.xsh".read_text()?.split("\n") {
    continue unless declaration.matches(line)
    let parts = declaration.captures(line)
    let shard = decimal(parts[4])
    assert parts[1] == parts[3] and decimal(parts[2]) == shard, f"matrix test name and shard call disagree: {parts[1]}/{parts[2]}"
    declared = declared.set(parts[3], [@declared.get(parts[3]) ?? [], shard])
  }

  for index in range(families.len()) {
    let family = families[index].family
    let wanted = [shard for shard in range((grouped[index].len() + shard_size - 1) / shard_size)]
    assert declared.get(family) is Ok(_) and (declared.get(family) ?? []) == wanted, f"matrix test shards differ from fixture coverage: {family}"
  }

  for {key: family, ..} in declared {
    assert families |> any { |entry| entry.family == family }, f"matrix test shards differ from fixture coverage: {family}"
  }

  print f"verified {rows.len()} AWK matrix fixtures across exact shard coverage"
}
