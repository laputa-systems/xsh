##! Measures how many inventory annotation sites a compiler lets a source tree
##! drop. Run it from anywhere:
##!
##!     xsh dev/performance/corpus/erase_sites.xsh -- INVENTORY --root PROJECT=DIR --xsht XSHT --scratch SCRATCH [--jobs N] [--timeout SECONDS] [--kind KIND]
##!
##! Each site is erased alone, then every site that passed alone is erased
##! together. Nothing is recorded: the summary goes to standard output and the
##! scratch trees, built from hard links, are removed on exit. It exits 1 with
##! the reason on standard error when a run cannot finish and 2 for a refused
##! command line.

use pycompat

const COMMAND = pycompat.CommandLine(
  program: "erase_sites.xsh",
  usage: "usage: erase_sites.xsh [-h] --root PROJECT=DIR --xsht XSHT --scratch SCRATCH\n                       [--jobs JOBS] [--timeout TIMEOUT] [--kind KIND]\n                       inventory",
  help: "usage: erase_sites.xsh [-h] --root PROJECT=DIR --xsht XSHT --scratch SCRATCH\n                       [--jobs JOBS] [--timeout TIMEOUT] [--kind KIND]\n                       inventory\n\nMeasure how many inventory annotation sites a compiler lets a source tree\ndrop. Each site is erased alone, then every site that passed alone is erased\ntogether. Nothing is recorded: the summary goes to standard output and the\nscratch trees, built from hard links, are removed on exit.\n\npositional arguments:\n  inventory\n\noptions:\n  -h, --help          show this help message and exit\n  --root PROJECT=DIR\n  --xsht XSHT\n  --scratch SCRATCH\n  --jobs JOBS\n  --timeout TIMEOUT\n  --kind KIND         measure only these site kinds",
  positionals: ["inventory"],
  flags: [
    pycompat.Flag(name: "--root", number: false, repeat: true),
    pycompat.Flag(name: "--xsht", number: false, repeat: false),
    pycompat.Flag(name: "--scratch", number: false, repeat: false),
    pycompat.Flag(name: "--jobs", number: true, repeat: false),
    pycompat.Flag(name: "--timeout", number: true, repeat: false),
    pycompat.Flag(name: "--kind", number: false, repeat: true),
  ],
  required: ["--root", "--xsht", "--scratch"],
)

# The diagnostic codes whose message is part of the failure cause, and the
# codes whose cause is the method that the diagnostic names.
const DETAILED = ["check.local-inference", "compact.indexed-build"]
const NAMED_METHOD = ["check.ambiguous-overload"]
const DIAGNOSTIC = rx"^err\[([a-z.-]+)\]: (.*)$"
const CALLED_METHOD = rx"\.(\w+)\("

# How one check of a source tree ended.
enum Verdict { Pass, Fail, Timeout }

# One inventory site: where it is and the byte span that erases it.
type Site = {
  project: Str,
  path: Str,
  kind: Str,
  declaration_kind: Str,
  visibility: Str,
  start: Int,
  end: Int,
}

# The outcome of checking one tree: its status and the cause of each error.
type Outcome = {status: Verdict, codes: List[Str]}

# A site erased alone, with the outcome of the check.
type Single = {site: Site, outcome: Outcome}

# The sites of one file that passed alone, erased together.
type Joint = {project: Str, path: Str, count: Int, outcome: Outcome}

pure verdict_text(status: Verdict) -> Str {
  match status {
    Pass => "pass"
    Fail => "fail"
    Timeout => "timeout"
  }
}

# The cause that one `err[CODE]` block names: the code, with the message of a
# detailed code or the called method of a named-method code.
pure describe(code: Str, message: Str, source_line: Str, caret_line: Str) -> Str {
  return f"{code}: {message[..90]}" when code in DETAILED
  return code when code not in NAMED_METHOD
  let start = caret_line.find("^")
  guard let at = start else { return code }
  let first = caret_line.byte_slice(0, at).count_chars()
  let width = caret_line.split("^").len() - 1
  let called = CALLED_METHOD.captures(source_line[first..first + width])
  if called.is_empty() { code } else { f"{code}: {called[1]}" }
}

# The causes of the `err[CODE]: MESSAGE` blocks of a check's standard error:
# the header line, and when three indented lines follow, the source line and the
# caret line among them.
pure diagnostics(stderr: Str) -> List[Str] {
  let lines = stderr.split("\n")
  var index = 0
  let causes: List[Str] = collect {
    while index < lines.len() {
      let header = DIAGNOSTIC.captures(lines[index])
      if header.is_empty() {
        index += 1
        continue
      }

      let wrapped = index + 3 < lines.len() and lines[index + 1].starts_with("  ")
        and lines[index + 2].starts_with("  ") and lines[index + 3].starts_with("  ")
      if wrapped {
        yield describe(header[1], header[2], lines[index + 2], lines[index + 3])
        index += 4
      } else {
        yield describe(header[1], header[2], "", "")
        index += 1
      }
    }
  }

  causes
}

# The text of standard error, each undecodable byte standing for U+FFFD.
pure lossy(data: Bytes) -> Str {
  if let Ok(text) = data.utf8() {
    text
  } else {
    var text = ""
    for index in range(data.len()) {
      let value = data.byte_at(index) ?? 255
      if value < 128 {
        text += (bytes.from_ints([value]) ?? b"").utf8() ?? ""
      } else {
        text += "�"
      }
    }

    text
  }
}

# The file bytes after the edits, last span first.
pure erased(data: Bytes, edits: List[Site]) -> Bytes {
  var result = data
  for edit in edits |> sort-by(desc: true) { |e| {a: e.start, b: e.end} } {
    result = bytes.concat([result[..edit.start], result[edit.end..]])
  }

  result
}

# Replaces the file at `location` without writing through a hard link.
proc replace_file(location: Path, data: Bytes) [fs, error] {
  location.remove(missing_ok: false)
  location.write(data)
}

# Builds `destination` as a tree of hard links to the files below `source`.
proc link_tree(source: Path, destination: Path) [fs, error] {
  destination.mkdir()
  for entry in fs.walk(source, gitignore: false, hidden: true)? {
    let relative = entry.path.relative_to(source)
    continue when relative.display() in [".", ""]
    let target = fp"{destination}/{relative}"
    match entry.kind {
      "dir" => target.mkdir()
      "symlink" => target.symlink(to: entry.path.readlink()?)
      "file" => fs.link(entry.path, target)
      else => fail f"cannot link {entry.path}: unsupported file kind"
    }
  }

  Ok()
}

# Checks `relative` below `root` with `xsht` and classifies the outcome.
proc check(xsht: Str, root: Path, relative: Str, seconds: Int) [fs, process, env, error] -> Result[Outcome, Error] {
  let limit = 1s * seconds
  let argv = [xsht, "check", relative]
  let ran = cd (root) { try run.capture --bytes --timeout=limit @argv }?
  match ran {
    Ok(result) => {
      let status = if result.status.ok { Pass } else { Fail }
      Ok(Outcome(status:, codes: diagnostics(lossy(result.stderr))))
    }
    Err(ProcessError.Timeout {..}) => Ok(Outcome(Timeout, []))
    Err(failure) => Err(failure)
  }
}

# Erases one site alone in a free worker's tree and checks it. A worker is free
# while no other site holds the lock of its directory.
proc single(
  site: Site,
  originals: Map[Bytes],
  scratch: Path,
  jobs: Int,
  xsht: Str,
  seconds: Int,
) [fs, process, env, time, error] -> Result[Single, Error] {
  while true {
    for index in range(jobs) {
      match fs.lock(fp"{scratch}/worker-{index}", nonblocking: true) {
        Ok(_) => {
          let file = fp"{scratch}/worker-{index}/{site.project}/{site.path}"
          let data = originals.get(f"{site.project}\t{site.path}")?
          replace_file(file, erased(data, [site]))
          let checked = check(xsht, fp"{scratch}/worker-{index}/{site.project}", site.path, seconds)
          let restored = replace_file(file, data)
          restored?
          return Ok(Single(site:, outcome: checked?))
        }
        Err(_) => {}
      }
    }

    time.sleep(10ms)
  }

  fail "no worker became free"
}

# The sites of the inventory as records.
pure site_of(row: Map[Str]) -> Result[Site, Error] {
  let start = row.get("edit_start")?.trim() as Int
  let end = row.get("edit_end")?.trim() as Int
  Ok(
    Site(
      project: row.get("project")?,
      path: row.get("path")?,
      kind: row.get("kind")?,
      declaration_kind: row.get("declaration_kind")?,
      visibility: row.get("visibility")?,
      start:,
      end:,
    ),
  )
}

# Whether the site passed alone.
pure passed(one: Single) -> Bool {
  one.outcome.status is Pass
}

# The count of each key, in key order.
pure counted(keys: List[Str]) -> Map[Int] {
  var counts: Map[Int] = {}
  for key in keys {
    counts[key] = (counts.get(key) ?? 0) + 1
  }

  counts
}

# The lines of the summary of a measurement.
pure summarize(singles: List[Single], joint: List[Joint]) -> List[Str] {
  let keys = [f"{one.site.kind}\t{one.site.declaration_kind}\t{one.site.visibility}" for one in singles]
  let passing = [
    f"{one.site.kind}\t{one.site.declaration_kind}\t{one.site.visibility}"
    for one in singles
    if passed(one)
  ]
  let totals = counted(keys)
  let passes = counted(passing)
  let causes = counted(
    [
      f"{one.site.kind}\t{one.outcome.codes.get(0) ?? verdict_text(one.outcome.status)}"
      for one in singles
      if ! passed(one)
    ],
  )
  var lines = [f"single-site erasure: {passing.len()}/{keys.len()} pass"]
  for key in totals.keys() |> sort {
    lines += [f"  {passes.get(key) ?? 0}/{totals.get(key) ?? 0} {key.replace("\t", with: " ")}"]
  }

  lines += ["failing causes:"]
  let ranked = causes.keys() |> sort-by { |key| {a: 0 - (causes.get(key) ?? 0), b: key} }
  for key in ranked {
    lines += [f"  {causes.get(key) ?? 0} {key.replace("\t", with: " ")}"]
  }

  lines += ["joint erasure of every site that passed alone:"]
  for entry in joint |> sort-by { |item| {a: item.project, b: item.path} } {
    var detail = ""
    if ! entry.outcome.codes.is_empty() {
      let counts = counted(entry.outcome.codes)
      var order = []
      for code in entry.outcome.codes {
        if code not in order { order += [code] }
      }

      detail = " {" + [f"{pycompat.repr(code)}: {counts.get(code) ?? 0}" for code in order].join(", ") + "}"
    }

    lines += [f"  {entry.project}/{entry.path}: {entry.count} sites, {verdict_text(entry.outcome.status)}{detail}"]
  }

  lines
}

# Erases each site alone, then the sites that passed alone together, in
# throwaway trees below `scratch`.
proc measure(
  sites: List[Site],
  roots: Map[Path],
  xsht: Str,
  scratch: Path,
  jobs: Int,
  seconds: Int,
) [fs, process, env, time, error] -> Result[List[Str], Error] {
  var originals: Map[Bytes] = {}
  for site in sites {
    let key = f"{site.project}\t{site.path}"
    if key not in originals.keys() {
      originals[key] = fp"{roots.get(site.project)?}/{site.path}".read_bytes()?
    }
  }

  for index in range(jobs) {
    for {key: project, value: root} in roots {
      link_tree(root, fp"{scratch}/worker-{index}/{project}")
    }
  }

  fail "max_workers must be greater than 0" when jobs <= 0
  let attempts = sites |> par-map(jobs:) { |site| single(site, originals, scratch, jobs, xsht, seconds) }
  var singles: List[Single] = [attempt? for attempt in attempts]
  let passing = [one.site for one in singles if passed(one)]
  var files = []
  for site in passing {
    let key = f"{site.project}\t{site.path}"
    if key not in files { files += [key] }
  }

  let joint: List[Joint] = collect {
    for key in files |> sort {
      let parts = key.split("\t")
      let edits = passing |> where { |site| site.project == parts[0] and site.path == parts[1] }
      let root = fp"{scratch}/worker-0/{parts[0]}"
      let file = fp"{root}/{parts[1]}"
      let data = originals.get(key)?
      replace_file(file, erased(data, edits))
      let checked = check(xsht, root, parts[1], seconds)
      let restored = replace_file(file, data)
      restored?
      yield Joint(project: parts[0], path: parts[1], count: edits.len(), outcome: checked?)
    }
  }

  Ok(summarize(singles, joint))
}

# Reads the inventory, measures the sites and prints the summary.
proc erase(argv: List[Str]) [fs, process, env, time, error, io] {
  let parsed = pycompat.parse(COMMAND, argv)?
  var roots: Map[Path] = {}
  for entry in parsed.repeated.get("--root") ?? [] {
    let at = entry.find("=")
    let project = if let split = at { entry.byte_slice(0, split) } else { entry }
    let directory = if let split = at { entry.byte_slice(split + 1) } else { "" }
    roots[project] = pycompat.resolve(fp"{if directory == "" { "." } else { directory }}")?
  }

  let table = pycompat.read_table(fp"{parsed.positionals[0]}")?
  let kinds = parsed.repeated.get("--kind") ?? []
  let sites: List[Site] = collect {
    for row in table.rows {
      continue when ! kinds.is_empty() and row.get("kind")? not in kinds
      yield site_of(row)?
    }
  }

  let scratch = fp"{parsed.single.get("--scratch")?}"
  scratch.mkdir()
  let work = fp"{scratch}/erase-sites-{process.current_pid()?}-{time.monotonic()?}"
  work.mkdir()
  work.chmod(0o700)
  defer {
    let _ = work.remove()
  }

  let jobs = (parsed.single.get("--jobs") ?? "4").trim() as Int
  let seconds = (parsed.single.get("--timeout") ?? "120").trim() as Int
  let lines = measure(sites, roots, parsed.single.get("--xsht")?, work, jobs, seconds)?
  for line in lines {
    print $line
  }
}

let outcome = erase(args)
exit pycompat.finish(outcome)
