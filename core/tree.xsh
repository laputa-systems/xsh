#!/bin/xsh
use lib.search

const USAGE = """Usage: tree [OPTION]... [DIRECTORY]...
Show what is under each DIRECTORY, or under the current one, as a tree.

  -a, --all            hidden files too
  -d, --dirs-only      only directories
  -L, --level N        at most N levels down
  -I GLOB[|GLOB]...    leave out the names that match
  -P GLOB[|GLOB]...    of the files, show only the names that match
  --ignore-case        case doesn't matter for -I and -P
  --prune              leave out directories with nothing to show
  -f                   print the path of each entry
  -i                   print no lines of the tree
  -F                   end directories with `/`, programs with `*`, and so on
  -p                   show the permissions
  -s                   show the size in bytes
  -h                   show the size in a short form, as in 4.0K
  -r                   sort backwards
  -t                   sort by the time of the last change
  --dirsfirst          directories before files
  -C, --color[=WHEN]   color the names; -n never does
  --noreport           leave out the last line, with the counts
  --help               display this help
"""

type TreeOptions = {
  all: Bool, dirs_only: Bool, level: Int, ignore: List[Str], only: List[Str], ignore_case: Bool, prune: Bool, full: Bool, flat: Bool,
  classify: Bool, mode: Bool, size: Bool, human: Bool, reverse: Bool, by_time: Bool, dirs_first: Bool, colored: Bool, plain: Bool, color: Str,
  no_report: Bool, help: Bool, paths: List[Str],
}
type Counts = {dirs: Int, files: Int}
type Info = {kind: Str, mode: Int, size: Int, mtime_ns: Int}
type Entry = {name: Str, path: Path, info: Info}
type Listing = {lines: List[Str], counts: Counts}
type Row = {entry: Entry, inner: Listing, failure: Str}

const NOTHING: Counts = Counts(dirs: 0, files: 0)

pure plural(count: Int, singular: Str, multiple: Str) -> Str {
  f"{count} {if count == 1 { singular } else { multiple }}"
}

pure globs_of(words: List[Str]) -> List[Str] {
  collect { for word in words { yield @word.split("|") } }
}

pure named_by(globs: List[Str], name: Str, insensitive: Bool) -> Bool {
  let text = bytes.from_text(name)
  for pattern in globs { return true when search.glob(pattern, text, insensitive) }
  false
}

pure short_size(size: Int) -> Str {
  return f"{size:>4}" when size < 1024
  var tenths = size * 10 / 1024
  for unit in ["K", "M", "G", "T"] {
    guard tenths >= 100 else { return f"{tenths / 10}.{tenths % 10}{unit}" }
    return f"{(tenths + 5) / 10:>3}{unit}" when tenths < 10240 or unit == "T"
    tenths /= 1024
  }
  ""
}

pure mode_text(info: Info) -> Str {
  let kind = match info.kind { "dir" => "d"; "symlink" => "l"; "fifo" => "p"; "socket" => "s"; "char" => "c"; "block" => "b"; else => "-" }
  let bits = collect {
    for place in range(9) {
      let on = info.mode.bit_and([256, 128, 64, 32, 16, 8, 4, 2, 1][place]) != 0
      let special = info.mode.bit_and([0, 0, 2048, 0, 0, 1024, 0, 0, 512][place]) != 0
      let letter = "rwxrwxrwx".byte_slice(place, 1)
      let marked = if place == 8 { "t" } else { "s" }
      yield if special and on { marked } else if special { marked.upper() } else if on { letter } else { "-" }
    }
  }
  kind + bits.join("")
}

pure mark_of(info: Info) -> Str {
  match info.kind {
    "dir" => "/"
    "fifo" => "|"
    "socket" => "="
    "file" => if info.mode.bit_and(73) != 0 { "*" } else { "" }
    else => ""
  }
}

pure painted(opts: TreeOptions, info: Info, text: Str) -> Str {
  return text unless opts.colored
  let code = match info.kind {
    "dir" => "01;34"
    "symlink" => "01;36"
    "fifo" => "33"
    "socket" => "01;35"
    "char" | "block" => "01;33"
    else => if info.mode.bit_and(73) != 0 { "01;32" } else { "" }
  }
  if code == "" { text } else { f"\x1b[{code}m{text}\x1b[0m" }
}

# The permissions and size in front of a name, as in `[-rw-r--r--    2]  `.
pure details(opts: TreeOptions, info: Info) -> Str {
  let parts = collect {
    yield mode_text(info) when opts.mode
    if opts.human { yield short_size(info.size) } else if opts.size { yield f"{info.size:>11}" }
  }
  if parts.is_empty() { "" } else { f"[{parts.join(" ")}]  " }
}

proc info_of(path: Path, followed = false) [fs, error] -> Result[Info, Error] {
  let info = fs.stat(path, follow_symlinks: followed)?
  Ok({kind: info.kind, mode: info.mode, size: info.size, mtime_ns: info.mtime_ns})
}

proc entries_of(directory: Path, opts: TreeOptions) [fs, error] -> Result[List[Entry], Error] {
  let kept: List[Entry] = collect {
    for child in fs.children(directory)? {
      let info = info_of(child.path)?
      continue when child.name.starts_with(".") and ! opts.all
      continue when opts.dirs_only and info.kind != "dir"
      continue when named_by(opts.ignore, child.name, opts.ignore_case)
      continue when ! opts.only.is_empty() and info.kind != "dir" and ! named_by(opts.only, child.name, opts.ignore_case)
      yield {name: child.name, path: child.path, info}
    }
  }
  var sorted = kept |> sort-by .name
  if opts.by_time { sorted = sorted |> sort-by .info.mtime_ns }
  if opts.reverse { sorted = [sorted[sorted.len() - 1 - at] for at in range(sorted.len())] }
  Ok(if opts.dirs_first { [entry for entry in sorted if entry.info.kind == "dir"].extend([entry for entry in sorted if entry.info.kind != "dir"]) } else { sorted })
}

# The lines for what is in DIRECTORY, which SHOWN names, DEPTH levels down.
proc listing(directory: Path, shown: Str, opts: TreeOptions, depth: Int) [fs, error] -> Result[Listing, Error] {
  return {lines: [], counts: NOTHING} when opts.level > 0 and depth > opts.level

  # Below a directory that --prune leaves out there is nothing to draw, so each one is read first.
  let rows: List[Row] = collect {
    for entry in entries_of(directory, opts)? {
      let path = if shown.ends_with("/") { f"{shown}{entry.name}" } else { f"{shown}/{entry.name}" }
      var inner: Listing = Listing([], NOTHING)
      var failure = ""
      if entry.info.kind == "dir" {
        if let Ok(found) = listing(entry.path, path, opts, depth + 1) {
          inner = found
        } else {
          failure = "  [error opening dir]"
        }

        continue when opts.prune and inner.counts.files == 0
      }
      yield {entry, inner, failure}
    }
  }

  var lines = []
  var counts = NOTHING
  for index, row in rows {
    let {entry, inner, failure} = row
    let is_last = index + 1 == rows.len()
    let connector = if opts.flat { "" } else if is_last { "`-- " } else { "|-- " }
    let name = if opts.full { if shown.ends_with("/") { f"{shown}{entry.name}" } else { f"{shown}/{entry.name}" } } else { entry.name }
    var suffix = if opts.classify { mark_of(entry.info) } else { "" }
    if entry.info.kind == "symlink" {
      let there = info_of(entry.path, followed: true)
      let mark = if opts.classify and there is Ok(_) { mark_of(there?) } else { "" }
      suffix = f" -> {entry.path.readlink()?.display()}{mark}"
    }
    lines += [f"{connector}{details(opts, entry.info)}{painted(opts, entry.info, name)}{suffix}{failure}"]
    let below = if opts.flat { "" } else if is_last { "    " } else { "|   " }
    for line in inner.lines { lines += [f"{below}{line}"] }
    let own = if entry.info.kind == "dir" { {dirs: 1, files: 0} } else { {dirs: 0, files: 1} }
    counts = {dirs: counts.dirs + own.dirs + inner.counts.dirs, files: counts.files + own.files + inner.counts.files}
  }
  Ok({lines, counts})
}

proc main(...argv: List[Str]) [fs, error, process, env, io] {
  var opts: TreeOptions = cli.applet(argv, {
    gnu: {status: 1},
    all: {form: "-a --all", default: false},
    dirs_only: {form: "-d --dirs-only", default: false},
    level: {form: "-L --level N", kind: "Int", default: 0},
    ignore: {form: "-I GLOB", repeated: true},
    only: {form: "-P GLOB", repeated: true},
    ignore_case: {form: "--ignore-case", default: false},
    prune: {form: "--prune", default: false},
    full: {form: "-f", default: false},
    flat: {form: "-i", default: false},
    classify: {form: "-F", default: false},
    mode: {form: "-p", default: false},
    size: {form: "-s", default: false},
    human: {form: "-h", default: false},
    reverse: {form: "-r", default: false},
    by_time: {form: "-t", default: false},
    dirs_first: {form: "--dirsfirst", default: false},
    colored: {form: "-C", default: false},
    plain: {form: "-n", default: false},
    color: {form: "--color[=WHEN]", default: "never", present: "always"},
    no_report: {form: "--noreport", default: false},
    help: {form: "--help", default: false, stop: true},
    paths: {form: "...DIRECTORY"},
  })?
  if opts.help { io.write_stdout(USAGE); return }
  opts.ignore = globs_of(opts.ignore)
  opts.only = globs_of(opts.only)
  opts.colored = ! opts.plain and (opts.colored or opts.color == "always" or (opts.color == "auto" and unix.isatty(1)))

  var totals = NOTHING
  var failed = false
  for index, target in if opts.paths.is_empty() { ["."] } else { opts.paths } {
    print "" when index > 0
    let info = info_of(fp"{target}", followed: true)
    guard let root = info else { print f"{target}  [error opening dir]"; failed = true; continue }
    let mark = if opts.classify and ! target.ends_with("/") { mark_of(root) } else { "" }
    print f"{details(opts, root)}{painted(opts, root, target)}{mark}"
    if root.kind != "dir" { totals.files += 1; continue }
    match listing(fp"{target}", target, opts, 1) {
      Ok(found) => {
        io.write_stdout([f"{line}\n" for line in found.lines].join(""))
        totals = {dirs: totals.dirs + found.counts.dirs, files: totals.files + found.counts.files}
      }
      Err(failure) => { eprint f"tree: {target}: {failure.message}"; failed = true }
    }
  }
  if ! opts.no_report {
    print ""
    let files = if opts.dirs_only { "" } else { f", {plural(totals.files, "file", "files")}" }
    print f"{plural(totals.dirs, "directory", "directories")}{files}"
  }
  if failed { exit 2 }
}
