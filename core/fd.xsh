#!/bin/xsh
use lib.search

const USAGE = """Usage: fd [OPTION]... [PATTERN [PATH]...]
List the files under each PATH, or under the current directory, whose name
matches PATTERN, a regular expression. Hidden files and the ones that a
.gitignore names are left out.

  -H, --hidden                 hidden files too
  -I, --no-ignore              files that a .gitignore names too
  -u, --unrestricted           both of these
  -s, --case-sensitive         case matters (default: only for an upper case letter)
  -i, --ignore-case            case doesn't matter
  -g, --glob                   PATTERN is a glob, for the whole name
  -F, --fixed-strings          PATTERN is plain text
  -p, --full-path              PATTERN is for the whole path
  -d, --max-depth N            at most N levels down
      --min-depth N            at least N levels down
      --exact-depth N          just N levels down
  -E, --exclude GLOB           leave out what GLOB matches
  -t, --type TYPE              f file, d directory, l symlink, x executable,
                               e empty, s socket, p pipe
  -e, --extension EXT          names that end in .EXT
  -S, --size {+|-}N{b|k|m|g|ki|mi|gi}
                               at least, at most or just this size
      --changed-within TIME    changed since, as in 2h, 10min or 3d
      --changed-before TIME    changed before that
  -a, --absolute-path          print whole paths
  -0, --print0                 end each path with a NUL byte
  -l, --list-details           show the results as `ls -l` does
  -1, --max-results N          stop after one result, or after N
  -q, --quiet                  print nothing; the status tells
  -x, --exec COMMAND [ARG]...  run COMMAND for each result
  -X, --exec-batch COMMAND...  run COMMAND once with every result
                               ({}, {/}, {//}, {.} and {/.} stand for the path)
  -h, --help                   display this help
"""

type FdOptions = {
  hidden: Bool, no_ignore: Bool, unrestricted: Bool, case_sensitive: Bool, ignore_case: Bool, glob: Bool, fixed: Bool, full_path: Bool,
  max_depth: Int, min_depth: Int, exact_depth: Int, excludes: List[Str], kinds: List[Str], exts: List[Str], size: Str?, within: Str?, before: Str?,
  absolute: Bool, print0: Bool, details: Bool, one: Bool, max_results: Int, quiet: Bool, color: Str, help: Bool, operands: List[Str],
}
type Found = {shown: Str, path: Path, kind: Str}
type SizeRule = {sign: Str, bytes: Int}

const KINDS = [
  {letter: "f", name: "file"}, {letter: "d", name: "directory"}, {letter: "l", name: "symlink"}, {letter: "x", name: "executable"},
  {letter: "e", name: "empty"}, {letter: "s", name: "socket"}, {letter: "p", name: "pipe"},
]
const UNITS = [
  {name: "b", bytes: 1}, {name: "k", bytes: 1000}, {name: "m", bytes: 1000000}, {name: "g", bytes: 1000000000}, {name: "t", bytes: 1000000000000},
  {name: "ki", bytes: 1024}, {name: "mi", bytes: 1048576}, {name: "gi", bytes: 1073741824}, {name: "ti", bytes: 1099511627776},
]
const SPANS = [{name: "s", seconds: 1}, {name: "min", seconds: 60}, {name: "m", seconds: 60}, {name: "h", seconds: 3600}, {name: "d", seconds: 86400}, {name: "w", seconds: 604800}]

# TEXT without the slashes at its end, so that `d/` and `d` name one directory.
pure bare_path(text: Str) -> Str {
  var end = text.byte_len()
  while end > 1 and text.byte_at(end - 1) == 47 { end -= 1 }
  text.byte_slice(0, length: end)
}

# The path of REL below ROOT.
pure below(root: Str, rel: Str) -> Str {
  if root.ends_with("/") { f"{root}{rel}" } else { f"{root}/{rel}" }
}

pure kind_letter(word: Str) -> Result[Str, Error] {
  for kind in KINDS {
    return kind.letter when word == kind.letter or word == kind.name or (word == "dir" and kind.letter == "d")
  }
  fail f"'{word}' is not a type: use f, d, l, x, e, s or p"
}

pure size_rule(word: Str) -> Result[SizeRule, Error] {
  let parts = rx"^([+-]?)([0-9]+)([a-zA-Z]*)$".captures(word)
  if ! parts.is_empty() {
    for unit in UNITS {
      return {sign: parts[1], bytes: parts[2] as Int * unit.bytes} when parts[3].lower() in [unit.name, f"{unit.name}b"]
    }
  }
  fail f"'{word}' is not a valid size, such as +10k or -1mi"
}

pure span_seconds(word: Str) -> Result[Int, Error] {
  let parts = rx"^([0-9]+) *([a-z]+)$".captures(word)
  if ! parts.is_empty() {
    for span in SPANS {
      let unit = parts[2]
      return parts[1] as Int * span.seconds when unit == span.name or (span.name != "m" and span.name != "min" and unit.starts_with(span.name) and unit in ["sec", "secs", "second", "seconds", "hour", "hours", "day", "days", "week", "weeks"]) or (span.name == "min" and unit in ["mins", "minute", "minutes"])
    }
  }
  fail f"'{word}' is not a valid duration, such as 2h or 3d"
}

pure size_fits(size: Int, rule: SizeRule) -> Bool {
  if rule.sign == "+" { size >= rule.bytes } else if rule.sign == "-" { size <= rule.bytes } else { size == rule.bytes }
}

proc is_empty_directory(path: Path) [fs, error] -> Bool {
  for _ in fs.children(path)? { return false }
  true
}

proc is_kind(entry: FsEntry, letter: Str) [fs, error] -> Bool {
  match letter {
    "f" => entry.kind == "file"
    "d" => entry.kind == "dir"
    "l" => entry.kind == "symlink"
    "s" => entry.kind == "socket"
    "p" => entry.kind == "fifo"
    "x" => entry.kind == "file" and (entry.path.executable() ?? false)
    else => (entry.kind == "file" and entry.size == 0) or (entry.kind == "dir" and is_empty_directory(entry.path))
  }
}

# The globs that `*.{md,txt}` stands for.
pure spread(pattern: Str) -> List[Str] {
  let parts = rx"^(.*?)\{([^{}]*,[^{}]*)\}(.*)$".captures(pattern)
  return [pattern] when parts.is_empty()
  collect { for choice in parts[2].split(",") { yield @spread(f"{parts[1]}{choice}{parts[3]}") } }
}

pure glob_fits(globs: List[Str], text: Str) -> Bool {
  let raw = bytes.from_text(text)
  for pattern in globs { return true when search.glob(pattern, raw) }
  false
}

# Whether one of GLOBS matches REL, a directory above it, or the end of its path.
pure excluded(rel: Str, globs: List[Str]) -> Bool {
  return false when globs.is_empty()
  let parts = rel.split("/")
  for pattern in globs {
    let wanted = bare_path(pattern)
    for count in range(1, parts.len() + 1) {
      let above = parts[..count].join("/")
      return true when search.glob(wanted, bytes.from_text(if "/" in wanted { above } else { parts[count - 1] }))
      return true when wanted.starts_with("/") and search.glob(wanted.byte_slice(1), bytes.from_text(above))
    }
  }
  false
}

# ARGUMENT with the marks for the path, its name, its directory and both without an extension filled in.
pure filled(argument: Str, shown: Str) -> Str {
  let target = bare_path(shown)
  let name = target.split("/")[-1]
  let parent = if "/" in target { target.byte_slice(0, target.byte_len() - name.byte_len() - 1) } else { "." }
  let dot = name.split(".")
  let bare = if dot.len() > 1 and dot[..dot.len() - 1].join(".") != "" { dot[..dot.len() - 1].join(".") } else { name }
  let whole = if "/" in target { f"{parent}/{bare}" } else { bare }
  argument.replace("{//}", with: parent).replace("{/.}", with: bare).replace("{/}", with: name).replace("{.}", with: whole).replace("{}", with: target)
}

pure has_mark(argument: Str) -> Bool {
  for mark in ["{}", "{/}", "{//}", "{.}", "{/.}"] { return true when mark in argument }
  false
}

proc run_command(argv: List[Str]) [process, error] -> Bool {
  let program = argv[0]
  let rest = argv[1..]
  let status = run.status $program @rest
  eprint f"[fd error]: Command not found: {program}" when status.kind == "exec"
  status.ok
}

proc search_all(argv: List[Str]) [fs, process, time, error, io] {
  # `-x` and `-X` take the words up to a `;` as their command.
  var words = argv
  var command = []
  var batch = false
  for index, word in argv {
    break when word == "--"
    if word in ["-x", "--exec", "-X", "--exec-batch"] {
      batch = word in ["-X", "--exec-batch"]
      let rest = argv[index + 1..]
      var end = rest.len()
      for at, part in rest { if part == ";" and at < end { end = at } }
      command = rest[..end]
      if command.is_empty() { fail f"option '{word}' requires a command" }
      words = argv[..index].extend(if end < rest.len() { rest[end + 1..] } else { [] })
      break
    }
  }

  let opts: FdOptions = cli.applet(words, {
    gnu: {status: 1},
    hidden: {form: "-H --hidden", default: false},
    no_ignore: {form: "-I --no-ignore", default: false},
    unrestricted: {form: "-u --unrestricted", default: false},
    case_sensitive: {form: "-s --case-sensitive", default: false},
    ignore_case: {form: "-i --ignore-case", default: false},
    glob: {form: "-g --glob", default: false},
    fixed: {form: "-F --fixed-strings", default: false},
    full_path: {form: "-p --full-path", default: false},
    max_depth: {form: "-d --max-depth N", kind: "Int", default: 0},
    min_depth: {form: "--min-depth N", kind: "Int", default: 0},
    exact_depth: {form: "--exact-depth N", kind: "Int", default: 0},
    excludes: {form: "-E --exclude GLOB", repeated: true},
    kinds: {form: "-t --type TYPE", repeated: true},
    exts: {form: "-e --extension EXT", repeated: true},
    size: {form: "-S --size SIZE"},
    within: {form: "--changed-within TIME"},
    before: {form: "--changed-before TIME"},
    absolute: {form: "-a --absolute-path", default: false},
    print0: {form: "-0 --print0", default: false},
    details: {form: "-l --list-details", default: false},
    one: {form: "-1", default: false},
    max_results: {form: "--max-results N", kind: "Int", default: 0},
    quiet: {form: "-q --quiet", default: false},
    color: {form: "--color WHEN", default: ""},
    help: {form: "-h --help", default: false, stop: true},
    operands: {form: "...ARG"},
  })?
  if opts.help { io.write_stdout(USAGE); return }

  let pattern = opts.operands.get(0) ?? ""
  let ignores_case = opts.ignore_case or (! opts.case_sensitive and pattern.lower() == pattern)
  let tracked = ! (opts.no_ignore or opts.unrestricted)
  # Git's own directory is of no more interest than what a .gitignore names.
  let named = if tracked { opts.excludes.push(".git/") } else { opts.excludes }
  let wanted = if ignores_case { pattern.lower() } else { pattern }
  let expression = if opts.glob or opts.fixed { rx"" } else { regex.compile(if ignores_case { f"(?i){pattern}" } else { pattern })? }
  let globs = spread(wanted)
  let excludes = collect { for pattern_text in named { yield @spread(pattern_text) } }
  let kinds = [kind_letter(kind)? for kind in opts.kinds]
  let exts = [(if ext.starts_with(".") { ext.byte_slice(1) } else { ext }).lower() for ext in opts.exts]
  let size = if let word = opts.size { size_rule(word)? } else { null }
  let now = time.now() * 1000000
  let newest = if let word = opts.before { now - span_seconds(word)? * 1000000000 } else { null }
  let oldest = if let word = opts.within { now - span_seconds(word)? * 1000000000 } else { null }
  let limit = if opts.one or opts.quiet { 1 } else { opts.max_results }
  let least = if opts.exact_depth > 0 { opts.exact_depth } else { opts.min_depth }
  let deepest = if opts.exact_depth > 0 { opts.exact_depth } else { opts.max_depth }

  if ! command.is_empty() and ! has_mark(command.join(" ")) { command += ["{}"] }
  if opts.details { command = ["ls", "-lhd", "--", "{}"]; batch = true }

  let given = if opts.operands.len() > 1 { opts.operands[1..] } else { ["."] }
  let roots = collect {
    for root in given {
      let info = fs.stat(fp"{root}", follow_symlinks: true)
      if info is Ok(_) and info?.kind == "dir" { yield root } else { eprint f"[fd error]: Search path '{root}' is not a directory." }
    }
  }
  if roots.is_empty() { fail "no valid search path given" }

  var found: List[Found] = []
  var failed = false
  for root in roots {
    break when limit > 0 and found.len() >= limit
    let target = fp"{root}"
    let entries = fs.walk(target, gitignore: tracked, hidden: opts.hidden or opts.unrestricted)? |> sort-by .path
    # The walk names each entry below the directory's own whole path.
    let base = if entries.is_empty() { "" } else { bare_path(entries[0].path.display()) }
    let whole = target.resolve()?.display()
    let front = if opts.absolute { whole } else if opts.operands.len() < 2 { "." } else { bare_path(root) }
    let plain = front == "." and opts.operands.len() < 2 and command.is_empty() and ! opts.print0
    for entry in entries {
      continue when entry.path.display().byte_len() <= base.byte_len() + (if base.ends_with("/") { 0 } else { 1 })
      let rel = entry.path.display().byte_slice(if base == "/" { 1 } else { base.byte_len() + 1 })
      let depth = rel.split("/").len()
      continue when depth < least or (deepest > 0 and depth > deepest) or excluded(rel, excludes)
      let name = entry.path.name()
      let subject = if opts.full_path { below(whole, rel) } else { name }
      let fits = if opts.glob {
        pattern == "" or glob_fits(globs, if ignores_case { subject.lower() } else { subject })
      } else if opts.fixed {
        wanted in (if ignores_case { subject.lower() } else { subject })
      } else {
        pattern == "" or expression.matches(subject)
      }
      continue unless fits
      continue when ! exts.is_empty() and ! (exts |> any name.lower().ends_with(f".{.}"))
      if ! kinds.is_empty() {
        # Of the plain types one has to fit; `x` and `e` narrow them further.
        let chosen = [kind for kind in kinds if kind not in ["x", "e"]]
        let narrow = [kind for kind in kinds if kind in ["x", "e"]]
        continue when ! chosen.is_empty() and [kind for kind in chosen if is_kind(entry, kind)].is_empty()
        continue when ! narrow.is_empty() and [kind for kind in narrow if is_kind(entry, kind)].len() < narrow.len()
      }
      if let rule = size { continue when entry.kind == "dir" or ! size_fits(entry.size, rule) }
      if newest != null or oldest != null {
        let changed = fs.stat(entry.path)?.mtime_ns
        continue when (newest != null and changed > newest) or (oldest != null and changed < oldest)
      }
      let shown = if plain { rel } else { below(front, rel) }
      found += [{shown, path: entry.path, kind: entry.kind}]
      if ! opts.quiet and ! batch {
        if command.is_empty() {
          let printed = if entry.kind == "dir" { f"{shown}/" } else { shown }
          io.write_stdout(if opts.print0 { f"{printed}\0" } else { f"{printed}\n" })
        } else {
          failed = ! run_command([filled(word, shown) for word in command]) or failed
        }
      }
      break when limit > 0 and found.len() >= limit
    }
  }
  if batch and ! found.is_empty() and ! opts.quiet {
    let line: List[Str] = collect {
      for word in command {
        if has_mark(word) { for item in found { yield filled(word, item.shown) } } else { yield word }
      }
    }
    failed = ! run_command(line)
  }
  if failed or (opts.quiet and found.is_empty()) { exit 1 }
}

proc main(...argv: List[Str]) [fs, process, time, error, io] {
  if let Err(failure) = search_all(argv) {
    eprint f"[fd error]: {failure.message}"
    exit 1
  }
}
