##! Measures how many inventory annotation sites a compiler lets a source tree drop.
##!
##! Each site is erased alone, then every site that passed alone is erased together. Nothing is
##! recorded: the summary goes to standard output and the scratch trees, built from hard links,
##! are removed on exit.
##!
##!     xsh dev/performance/corpus/erase_sites.xsh -- SITES.tsv --root xsh=XSH_TREE \
##!       --root laputa=LAPUTA_TREE --xsht XSHT --scratch .work/tmp/erase [--jobs 4] \
##!       [--timeout 120] [--kind parameter]...

use pycompat

## The outcome of erasing one site alone: `pass`, `fail` or `timeout`, and the described first
## lines of each diagnostic the check printed.
export type Single = {site: Map[Str], status: Str, codes: List[Str]}

## The outcome of erasing, together, every site of one file that passed alone.
export type Joint = {project: Str, path: Str, count: Int, status: Str, codes: List[Str]}

## The single-site outcomes in inventory order and the joint outcomes in file order.
export type Measured = {singles: List[Single], joint: List[Joint]}

type Checked = {status: Str, codes: List[Str]}

type Worker = {index: Int, roots: Map[Path]}

type Edit = {start: Int, end: Int}

const DETAILED = ["check.local-inference", "compact.indexed-build"]
const NAMED_METHOD = ["check.ambiguous-overload"]

pure parser() -> pycompat.Parser {
  let usage = """
    usage: erase_sites.xsh [-h] --root PROJECT=DIR --xsht XSHT --scratch SCRATCH
                           [--jobs JOBS] [--timeout TIMEOUT] [--kind KIND]
                           inventory
    """
  let help = """
    usage: erase_sites.xsh [-h] --root PROJECT=DIR --xsht XSHT --scratch SCRATCH
                           [--jobs JOBS] [--timeout TIMEOUT] [--kind KIND]
                           inventory

    Measure how many inventory annotation sites a compiler lets a source tree
    drop. Each site is erased alone, then every site that passed alone is erased
    together. Nothing is recorded: the summary goes to standard output and the
    scratch trees, built from hard links, are removed on exit.

    positional arguments:
      inventory

    options:
      -h, --help          show this help message and exit
      --root PROJECT=DIR
      --xsht XSHT
      --scratch SCRATCH
      --jobs JOBS
      --timeout TIMEOUT
      --kind KIND         measure only these site kinds
    """
  pycompat.Parser(
    prog: "erase_sites.xsh",
    options: [
      pycompat.appended("--root", required: true),
      pycompat.valued("--xsht", required: true),
      pycompat.valued("--scratch", required: true),
      pycompat.valued("--jobs", int: true),
      pycompat.valued("--timeout", int: true),
      pycompat.appended("--kind"),
    ],
    positionals: ["inventory"],
    order: ["inventory", "--root", "--xsht", "--scratch", "--jobs", "--timeout", "--kind"],
    usage:,
    help:,
  )
}

## The inventory rows, each mapping its header's column names to its fields.
export proc read_sites(inventory: Path) [fs, error] -> Result[List[Map[Str]], Error] {
  pycompat.tsv_records(pycompat.read_text_as_given(inventory)?)
}

proc grant_directories(directory: Path) [fs, error] {
  directory.chmod(0o700)
  for entry in fs.children(directory, stat: false)? {
    if entry.kind == "dir" {
      grant_directories(entry.path)
    }
  }
}

# Removes a scratch tree even where a copied source tree holds read-only directories.
proc remove_scratch(scratch: Path) [fs, error] {
  grant_directories(scratch)
  scratch.remove(missing_ok: false)
}

# Replaces a hard-linked file with a new one, leaving the linked original untouched.
proc replace_file(file: Path, data: Bytes) [fs, error] {
  file.unlink()
  file.write(data)
}

# Standard error as Python decoded it with `errors="replace"`: a line that is not UTF-8 keeps
# its ASCII bytes and replaces the others.
pure decode_lines(data: Bytes) -> List[Str] {
  collect {
    for line in data.split(bytes.from_text("\n")) {
      if let Ok(text) = line.utf8() {
        yield text
      } else {
        let kept = collect {
          for index in range(line.len()) {
            let code = line.byte_at(index) ?? 0
            yield if code < 128 { bytes.from_ints([code]) ?? bytes.from_text("?") } else { bytes.from_text("�") }
          }
        }
        yield bytes.concat(kept).utf8() ?? ""
      }
    }
  }
}

## The first-line description of each `err[CODE]: MESSAGE` block in `stderr`: the code, with the
## first 90 characters of the message for local-inference and indexed-build failures, and with
## the called method for ambiguous overloads.
export pure diagnostics(lines: List[Str]) -> Result[List[Str], Error] {
  let head = rx"^err\[([a-z.-]+)\]: (.*)$"
  var index = 0
  let found: List[Str] = collect {
    while index < lines.len() {
      let line = lines[index]
      index += 1
      let groups = head.captures(line)
      continue when groups.len() < 3

      var source_line = ""
      var caret_line = ""
      if index + 2 < lines.len() and lines[index].starts_with("  ") and lines[index + 1].starts_with("  ") and lines[index + 2].starts_with(
        "  ",
      ) {
        source_line = lines[index + 1]
        caret_line = lines[index + 2]
        index += 3
      }

      yield describe(groups[1], groups[2], source_line, caret_line)?
    }
  }

  Ok(found)
}

pure describe(code: Str, message: Str, source_line: Str, caret_line: Str) -> Result[Str, Error] {
  return Ok(f"{code}: {message[0..90]}") when code in DETAILED

  if code in NAMED_METHOD {
    let called_method = rx"\.([A-Za-z0-9_]+)\("
    guard let at = caret_line.find("^") else { return Ok(code) }
    let start = caret_line.byte_slice(0, length: at).count_chars()
    let carets = caret_line.split("^").len() - 1
    let window = source_line[start..start + carets]
    let called = called_method.captures(window)
    return Ok(if called.len() > 1 { f"{code}: {called[1]}" } else { code })
  }

  Ok(code)
}

proc check(
  xsht: Str,
  root: Path,
  relative: Str,
  timeout: Int,
) [fs, process, env, time, error] -> Result[Checked, Error] {
  let attempt = cd (root) {
    try run.capture --bytes --timeout=time.seconds(timeout) $xsht check $relative
  }?
  match attempt {
    Ok(done) => {
      let codes = decode_lines(done.stderr) |> diagnostics(_)?
      Ok(Checked(status: if done.status.ok { "pass" } else { "fail" }, codes:))
    }
    Err(failure) => if failure is Timeout { Ok(Checked("timeout", [])) } else { Err(failure) }
  }
}

pure edit_of(site: Map[Str]) -> Result[Edit, Error] {
  Ok(Edit(start: pycompat.field(site, "edit_start") as Int, end: pycompat.field(site, "edit_end") as Int))
}

## `data` without the byte spans of `edits`, removed from the last to the first.
export pure erase(data: Bytes, edits: List[Edit]) -> Bytes {
  var result = data
  for edit in edits |> sort-by(desc: true) { |e| {a: e.start, b: e.end} } {
    result = bytes.concat([result[0..edit.start], result[edit.end..]])
  }

  result
}

pure key(project: Str, relative: Str) -> Str {
  f"{project}\0{relative}"
}

proc measure_worker(
  worker: Worker,
  sites: List[Map[Str]],
  originals: Map[Bytes],
  xsht: Str,
  jobs: Int,
  timeout: Int,
) [fs, process, env, time, error] -> Result[List[Single], Error] {
  var position = worker.index
  let done: List[Single] = collect {
    while position < sites.len() {
      let site = sites[position]
      position += jobs
      let project = pycompat.field(site, "project")
      let relative = pycompat.field(site, "path")
      let root = worker.roots.get(project)?
      let file = fp"{root}/{relative}"
      let data = originals.get(key(project, relative))?
      replace_file(file, erase(data, [edit_of(site)?]))
      let checked = check(xsht, root, relative, timeout)
      replace_file(file, data)
      let outcome = checked?
      yield Single(site:, ...outcome)
    }
  }

  Ok(done)
}

## Erases each site alone in `jobs` hard-linked copies of the source roots, then every site of a
## file that passed alone together, and checks each erased file with `xsht check`.
export proc measure(
  sites: List[Map[Str]],
  roots: Map[Path],
  xsht: Str,
  scratch: Path,
  jobs: Int,
  timeout: Int,
) [fs, process, env, time, error] -> Result[Measured, Error] {
  var originals: Map[Bytes] = {}
  for site in sites {
    let project = pycompat.field(site, "project")
    let relative = pycompat.field(site, "path")
    if key(project, relative) not in originals {
      originals[key(project, relative)] = fp"{roots.get(project)?}/{relative}".read_bytes()?
    }
  }

  let workers: List[Worker] = collect {
    for index in range(jobs) {
      var copies: Map[Path] = {}
      for {key: project, value: root} in roots {
        let copy = fp"{scratch}/worker-{index}/{project}"
        copy.parent().mkdir()
        run cp -al $root $copy
        copies[project] = copy
      }

      yield Worker(index:, roots: copies)
    }
  }

  return Err(pycompat.ScriptError.Value("max_workers must be greater than 0")) when jobs <= 0
  let batches = workers |> par-map(jobs:) { |worker| measure_worker(worker, sites, originals, xsht, jobs, timeout)? }
  var singles: List[Single] = [batches[position % jobs][position / jobs] for position in range(sites.len())]
  let passing = [single.site for single in singles if single.status == "pass"]
  var files: Map[List[Edit]] = {}
  for site in passing {
    let name = key(pycompat.field(site, "project"), pycompat.field(site, "path"))
    let known = files.get(name) ?? []
    files[name] = [@known, edit_of(site)?]
  }

  let joint: List[Joint] = collect {
    for {key: name, value: edits} in files {
      let parts = name.split("\0")
      let project = parts[0]
      let relative = parts[1]
      let root = workers[0].roots.get(project)?
      let file = fp"{root}/{relative}"
      let data = originals.get(name)?
      replace_file(file, erase(data, edits))
      let checked = check(xsht, root, relative, timeout)
      replace_file(file, data)
      let outcome = checked?
      yield Joint(project:, path: relative, count: edits.len(), ...outcome)
    }
  }

  Ok(Measured(singles:, joint:))
}

type Count = {key: Str, count: Int}

# Counts of `keys` in first-appearance order, as `collections.Counter` keeps them.
pure tally(keys: List[Str]) -> List[Count] {
  var counts: Map[Int] = {}
  let order: List[Str] = collect {
    for item in keys {
      yield item when item not in counts

      counts[item] = (counts.get(item) ?? 0) + 1
    }
  }

  [Count(item, counts.get(item) ?? 0) for item in order]
}

## The summary the measurement prints: single-site pass counts by kind, declaration kind and
## visibility, the failing causes by count, and the joint erasure of each file.
export pure summarize(measured: Measured) -> Str {
  var totals: Map[Int] = {}
  var passed: Map[Int] = {}
  var causes: Map[Int] = {}
  for single in measured.singles {
    let site = single.site
    let triple = [
      pycompat.field(site, "kind"),
      pycompat.field(site, "declaration_kind"),
      pycompat.field(site, "visibility"),
    ].join("\0")
    totals[triple] = (totals.get(triple) ?? 0) + 1
    if single.status == "pass" {
      passed[triple] = (passed.get(triple) ?? 0) + 1
    } else {
      let code = if single.codes.is_empty() { single.status } else { single.codes[0] }
      let cause = f"{pycompat.field(site, "kind")}\0{code}"
      causes[cause] = (causes.get(cause) ?? 0) + 1
    }
  }

  let passed_total = passed.values() |> sum
  let total = totals.values() |> sum
  var lines = [f"single-site erasure: {passed_total}/{total} pass"]
  for {key: triple, value: count} in totals {
    lines += [f"  {passed.get(triple) ?? 0}/{count} {triple.replace("\0", with: " ")}"]
  }

  lines += ["failing causes:"]
  let ranked = [Count(key: cause, count:) for {key: cause, value: count} in causes] |> sort-by(desc: true) .count
  for cause in ranked {
    lines += [f"  {cause.count} {cause.key.replace("\0", with: " ")}"]
  }

  lines += ["joint erasure of every site that passed alone:"]
  for file in measured.joint {
    let detail = if file.codes.is_empty() {
      ""
    } else {
      let entries = [f"{pycompat.repr(entry.key)}: {entry.count}" for entry in tally(file.codes)]
      "{" + entries.join(", ") + "}"
    }
    lines += [pycompat.rstrip(f"  {file.project}/{file.path}: {file.count} sites, {file.status} {detail}")]
  }

  lines.join("\n") + "\n"
}

proc execute(parsed: pycompat.Parsed) [fs, process, env, time, error, io] {
  var roots: Map[Path] = {}
  for entry in pycompat.all(parsed, "--root") {
    let split = entry.find("=")
    let project = if let at = split { entry.byte_slice(0, length: at) } else { entry }
    let directory = if let at = split { entry.byte_slice(at + 1) } else { "" }
    roots[project] = pycompat.resolve(fp"{directory}")?
  }

  var sites = read_sites(fp"{pycompat.one(parsed, "inventory")}")?
  let kinds = pycompat.all(parsed, "--kind")
  if ! kinds.is_empty() {
    sites = [site for site in sites if pycompat.field(site, "kind") in kinds]
  }

  let jobs = pycompat.int_value(pycompat.last(parsed, "--jobs") ?? "4")?
  let timeout = pycompat.int_value(pycompat.last(parsed, "--timeout") ?? "120")?
  let parent = fp"{pycompat.one(parsed, "--scratch")}"
  parent.mkdir()
  let scratch = pycompat.make_temp_dir(parent, "erase-sites-")?
  let measured = measure(sites, roots, pycompat.one(parsed, "--xsht"), scratch, jobs, timeout)
  remove_scratch(scratch)
  io.write_stdout(summarize(measured?))
}

proc run_main(argv: List[Str]) [fs, process, env, time, error, io] -> Result[Int, Error] {
  let parsed = pycompat.parse(parser(), argv) ?? { |refused| return pycompat.report(refused) }
  pycompat.finish(execute(parsed))
}

proc main(...argv: List[Str]) [fs, process, env, time, error, io] {
  exit run_main(argv)?
}
