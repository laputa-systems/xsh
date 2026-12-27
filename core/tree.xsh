#!/bin/xsh
use lib.gnu
use lib.search

const USAGE = """Usage: tree [OPTION]... [DIRECTORY]...
Show what is under each DIRECTORY, or under the current one, as a tree.

  -a, --all            hidden files too
  -d, --dirs-only      only directories
  -L, --level N        at most N levels down
  -I GLOB[|GLOB]...    leave out the names that match
  -P GLOB[|GLOB]...    of the files, show only the names that match
  --ignore-case        case doesn't matter for -I and -P
  --gitignore          leave out what a .gitignore names
  --prune              leave out directories with nothing to show
  --filelimit N        leave a directory with more than N entries closed
  -x                   stay on one file system
  -f                   print the path of each entry
  -i                   print no lines of the tree
  -F                   end directories with `/`, programs with `*`, and so on
  -p                   show the permissions
  -s                   show the size in bytes
  -h                   show the size in a short form, as in 4.0K
  --si                 the same in steps of 1000
  --du                 count what is in a directory to its size
  -u                   show the owner
  -g                   show the group
  -D                   show the time of the last change
  --timefmt FORMAT     show the time in this form, as date does
  --inodes             show the inode number
  -r                   sort backwards
  -t                   sort by the time of the last change
  -v                   sort numbers in names by their value
  --sort NAME          sort by name, version, size or mtime
  --dirsfirst          directories before files
  --filesfirst         files before directories
  -C, --color[=WHEN]   color the names; -n never does
  -Q                   put the names in double quotes
  -A, --charset NAME   draw with lines, or with ascii or utf-8, whatever the language is
  -J                   write JSON
  -o FILE              write to FILE
  --noreport           leave out the last line, with the counts
  --version            display the version
  --help               display this help
"""

type TreeOptions = {
  all: Bool, dirs_only: Bool, level: Int, ignore: List[Str], only: List[Str], ignore_case: Bool, prune: Bool, full: Bool, flat: Bool,
  classify: Bool, mode: Bool, size: Bool, human: Bool, reverse: Bool, by_time: Bool, dirs_first: Bool, colored: Bool, plain: Bool, color: Str,
  no_report: Bool, help: Bool, paths: List[Str],
  tracked: Bool, limit: Int, one_system: Bool, si: Bool, totals: Bool, user: Bool, group: Bool, dated: Bool, time_format: Str, inodes: Bool,
  sort: Str, files_first: Bool, quoted: Bool, drawn: Bool, charset: Str, json: Bool, output: Str, version: Bool, numbered: Bool,
}
type Counts = {dirs: Int, files: Int}
type Info = {kind: Str, mode: Int, size: Int, mtime_ns: Int, uid: Int, gid: Int, inode: Int, dev: Int}
type Entry = {name: Str, path: Path, info: Info}
type Listing = {lines: List[Str], counts: Counts, size: Int}
type Row = {entry: Entry, inner: Listing, failure: Str}

# How the lines of the tree are drawn: to an entry, to the last one, and past
# what is in one.
type Lines = {entry: Str, last: Str, beside: Str}

const ASCII: Lines = Lines(entry: "|-- ", last: "`-- ", beside: "|   ")
# The blanks beside a line are ones that nothing breaks, as tree has them.
const BOX: Lines = Lines(entry: "├── ", last: "└── ", beside: "│\u{a0}\u{a0} ")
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

pure short_size(size: Int, step = 1024) -> Str {
  return f"{size:>4}" when size < step
  var left = size
  var unit = 0
  while left >= step * step and unit < 3 { left /= step; unit += 1 }
  let letter = [if step == 1000 { "k" } else { "K" }, "M", "G", "T"][unit]
  return f"{(left + step / 2) / step:>3}{letter}" when left / step >= 10
  let tenths = (left * 10 + step / 2) / step
  f"{tenths / 10}.{tenths % 10}{letter}"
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

# When a file was changed: with the time of day in the last half year, and
# otherwise with the year.
proc date_text(opts: TreeOptions, info: Info) [time, error] -> Str {
  let half_year_ms = 15778476000
  let age = time.now() - info.mtime_ns / 1000000
  let form = if opts.time_format != "" { opts.time_format } else if age >= 0 and age < half_year_ms { "%b %e %H:%M" } else { "%b %e  %Y" }
  time.format(info.mtime_ns, form) ?? "?"
}

proc owner_name(uid: Int) [fs] -> Str { if let Ok(found) = user.by_uid(uid) { found.name } else { f"{uid}" } }

proc group_name(gid: Int) [fs] -> Str { if let Ok(found) = group.by_gid(gid) { found.name } else { f"{gid}" } }

# What stands in front of a name, as in `[-rw-r--r--    2]  `.
proc details(opts: TreeOptions, info: Info, size: Int) [fs, time, error] -> Str {
  let parts = collect {
    yield f"{info.inode:>7}" when opts.inodes
    yield mode_text(info) when opts.mode
    yield f"{owner_name(info.uid):<8}" when opts.user
    yield f"{group_name(info.gid):<8}" when opts.group
    if opts.si { yield short_size(size, step: 1000) } else if opts.human { yield short_size(size) } else if opts.size { yield f"{size:>11}" }
    yield date_text(opts, info) when opts.dated
  }
  if parts.is_empty() { "" } else { f"[{parts.join(" ")}]  " }
}

# The same as members of a JSON object, with a comma before each.
proc json_details(opts: TreeOptions, info: Info, size: Int) [fs, time, error] -> Str {
  let parts = collect {
    yield f"\"inode\":{info.inode}" when opts.inodes
    if opts.mode {
      let digits = f"{info.mode / 512 % 8}" + f"{info.mode / 64 % 8}" + f"{info.mode / 8 % 8}" + f"{info.mode % 8}"
      yield @[f"\"mode\":\"{digits}\"", f"\"prot\":\"{mode_text(info)}\""]
    }
    yield f"\"user\":{json.encode(owner_name(info.uid))?}" when opts.user
    yield f"\"group\":{json.encode(group_name(info.gid))?}" when opts.group
    yield f"\"size\":{size}" when opts.size or opts.human or opts.si
    yield f"\"time\":{json.encode(date_text(opts, info))?}" when opts.dated
  }
  [f",{part}" for part in parts].join("")
}

proc info_of(path: Path, followed = false) [fs, error] -> Result[Info, Error] {
  let info = fs.stat(path, follow_symlinks: followed)?
  Ok({kind: info.kind, mode: info.mode, size: info.size, mtime_ns: info.mtime_ns, uid: info.uid, gid: info.gid, inode: info.ino, dev: info.dev})
}

# A name whose numbers compare by their value: each is made as long as any.
pure version_key(name: Str) -> Str {
  [if rx"^[0-9]".matches(part.text) { ("0".repeat(20 - part.text.byte_len()) ?? "") + part.text } else { part.text } for part in rx"[0-9]+|[^0-9]+".find(name)].join("")
}

proc entries_of(directory: Path, opts: TreeOptions, tracked: Set[Str]?) [fs, error] -> Result[List[Entry], Error] {
  let kept: List[Entry] = collect {
    for child in fs.children(directory)? {
      let info = info_of(child.path)?
      continue when child.name.starts_with(".") and ! opts.all
      continue when opts.dirs_only and info.kind != "dir"
      # Git itself never lists its own directory.
      continue when tracked != null and child.name != ".git" and f"{child.path}" not in tracked
      continue when named_by(opts.ignore, child.name, opts.ignore_case)
      continue when ! opts.only.is_empty() and info.kind != "dir" and ! named_by(opts.only, child.name, opts.ignore_case)
      yield {name: child.name, path: child.path, info}
    }
  }
  var sorted = kept |> sort-by .name
  match opts.sort {
    "mtime" => { sorted = sorted |> sort-by .info.mtime_ns }
    "size" => { sorted = sorted |> sort-by(desc: true) .info.size }
    "version" => { sorted = sorted |> sort-by { |entry| version_key(entry.name) } }
    else => {}
  }
  if opts.reverse { sorted = [sorted[sorted.len() - 1 - at] for at in range(sorted.len())] }
  return Ok(sorted) unless opts.dirs_first or opts.files_first
  let dirs = [entry for entry in sorted if entry.info.kind == "dir"]
  let files = [entry for entry in sorted if entry.info.kind != "dir"]
  Ok(if opts.dirs_first { [@dirs, @files] } else { [@files, @dirs] })
}

# The lines for what is in DIRECTORY, which SHOWN names, DEPTH levels down. DEV
# is the file system that -x stays on, and TRACKED what --gitignore leaves.
proc listing(directory: Path, shown: Str, opts: TreeOptions, lines: Lines, depth: Int, dev: Int, tracked: Set[Str]?) [fs, time, error] -> Result[Listing, Error] {
  return {lines: [], counts: NOTHING, size: 0} when opts.level > 0 and depth > opts.level
  let entries = entries_of(directory, opts, tracked)?
  if opts.limit > 0 and entries.len() > opts.limit { return {lines: [], counts: Counts(dirs: 0, files: -entries.len()), size: 0} }

  # Below a directory that --prune leaves out there is nothing to draw, so each one is read first.
  let rows: List[Row] = collect {
    for entry in entries {
      let path = if shown.ends_with("/") { f"{shown}{entry.name}" } else { f"{shown}/{entry.name}" }
      var inner: Listing = Listing([], NOTHING, 0)
      var failure = ""
      if entry.info.kind == "dir" and ! (opts.one_system and entry.info.dev != dev) {
        if let Ok(found) = listing(entry.path, path, opts, lines, depth + 1, dev, tracked) {
          inner = found
          failure = closed(found)
          if failure != "" { inner = {...inner, counts: NOTHING} }
        } else {
          failure = "  [error opening dir]"
        }

        continue when opts.prune and inner.counts.files == 0
      }
      yield {entry, inner, failure}
    }
  }

  var counts = NOTHING
  var total = 0
  let drawn = collect {
    for index, row in rows {
      let {entry, inner, failure} = row
      let is_last = index + 1 == rows.len()
      let size = entry.info.size + (if opts.totals { inner.size } else { 0 })
      total += size
      let own = if entry.info.kind == "dir" { {dirs: 1, files: 0} } else { {dirs: 0, files: 1} }
      counts = {dirs: counts.dirs + own.dirs + inner.counts.dirs, files: counts.files + own.files + inner.counts.files}
      let path = if shown.ends_with("/") { f"{shown}{entry.name}" } else { f"{shown}/{entry.name}" }
      let name = if opts.full { path } else { entry.name }
      if opts.json {
        yield @json_lines(
          opts,
          entry.info,
          name,
          if entry.info.kind == "symlink" {
            entry.path.readlink()?.display()
          } else {
            null
          },
          size,
          inner.lines,
          if is_last {
            ""
          } else {
            ","
          },
        )
        continue
      }

      let connector = if opts.flat { "" } else if is_last { lines.last } else { lines.entry }
      var suffix = if opts.classify { mark_of(entry.info) } else { "" }
      if entry.info.kind == "symlink" {
        let there = info_of(entry.path, followed: true)
        let mark = if opts.classify and there is Ok(_) { mark_of(there?) } else { "" }
        suffix = f" -> {quoted_name(opts, entry.path.readlink()?.display())}{mark}"
      }

      yield f"{connector}{details(opts, entry.info, size)}{painted(opts, entry.info, quoted_name(opts, name))}{suffix}{failure}"
      let below = if opts.flat { "" } else if is_last { "    " } else { lines.beside }
      for line in inner.lines { yield f"{below}{line}" }
    }
  }
  Ok({lines: drawn, counts, size: total})
}

# What stands behind a directory with more entries than --filelimit allows.
pure closed(found: Listing) -> Str {
  if found.counts.files < 0 { f"  [{-found.counts.files} entries exceeds filelimit, not opening dir]" } else { "" }
}

pure quoted_name(opts: TreeOptions, name: Str) -> Str {
  if opts.quoted { "\"" + name.replace("\\", with: "\\\\").replace("\"", with: "\\\"") + "\"" } else { name }
}

# One file as JSON, and for a directory the lines of what is in it.
proc json_lines(opts: TreeOptions, info: Info, name: Str, target: Str?, size: Int, inner: List[Str], comma: Str) [fs, time, error] -> List[Str] {
  let kind = match info.kind { "dir" => "directory"; "symlink" => "link"; "file" | "fifo" | "socket" | "char" | "block" => info.kind; else => "unknown" }
  let to = if let there = target { f",\"target\":{json.encode(there)?}" } else { "" }
  let head = f"  {{\"type\":\"{kind}\",\"name\":{json.encode(name)?}{to}{json_details(opts, info, size)}"
  return [head + "}" + comma] when inner.is_empty()
  [f"{head},\"contents\":[", @[f"  {line}" for line in inner], "  ]}" + comma]
}

proc main(...argv: List[Str]) [fs, time, error, process, env, io] {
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
    numbered: {form: "-v", default: false},
    dirs_first: {form: "--dirsfirst", default: false},
    colored: {form: "-C", default: false},
    plain: {form: "-n", default: false},
    color: {form: "--color[=WHEN]", default: "never", present: "always"},
    no_report: {form: "--noreport", default: false},
    tracked: {form: "--gitignore", default: false},
    limit: {form: "--filelimit N", kind: "Int", default: 0},
    one_system: {form: "-x", default: false},
    si: {form: "--si", default: false},
    totals: {form: "--du", default: false},
    user: {form: "-u", default: false},
    group: {form: "-g", default: false},
    dated: {form: "-D", default: false},
    time_format: {form: "--timefmt FORMAT", default: ""},
    inodes: {form: "--inodes", default: false},
    sort: {form: "--sort NAME", default: "name"},
    files_first: {form: "--filesfirst", default: false},
    quoted: {form: "-Q", default: false},
    drawn: {form: "-A", default: false},
    charset: {form: "--charset NAME", default: ""},
    json: {form: "-J", default: false},
    output: {form: "-o FILE", default: ""},
    version: {form: "--version", default: false, stop: true},
    help: {form: "--help", default: false, stop: true},
    paths: {form: "...DIRECTORY"},
  })?
  if opts.help { io.write_stdout(USAGE); return }
  if opts.version { gnu.version("tree"); return }
  if opts.sort not in ["name", "version", "size", "mtime"] { gnu.usage_error(f"--sort takes name, version, size or mtime, not {gnu.quote(opts.sort)}", 1) }
  if opts.by_time { opts.sort = "mtime" }
  if opts.numbered { opts.sort = "version" }
  opts.dated = opts.dated or opts.time_format != ""
  # The sizes of whole directories are worth nothing when they aren't shown.
  if opts.totals and ! (opts.human or opts.si) { opts.size = true }
  opts.ignore = globs_of(opts.ignore)
  opts.only = globs_of(opts.only)
  opts.colored = ! opts.plain and (opts.colored or opts.color == "always" or (opts.color == "auto" and unix.isatty(1)))
  let charset = opts.charset.lower().replace("-", with: "")
  let lines = if opts.drawn or charset == "utf8" or (charset == "" and gnu.utf8_locale()) { BOX } else { ASCII }

  var totals = NOTHING
  var failed = false
  var size = 0
  var written = []
  let targets = if opts.paths.is_empty() { ["."] } else { opts.paths }
  for index, target in targets {
    let after = if index + 1 == targets.len() { "" } else { "," }
    let info = info_of(fp"{target}", followed: true)
    guard let root = info else {
      written += [if opts.json { f"  {{\"type\":\"file\",\"name\":{json.encode(target)?},\"error\":\"error opening dir\"}}{after}" } else { f"{target}  [error opening dir]" }]
      failed = true
      continue
    }
    var inner: Listing = Listing([], NOTHING, 0)
    var failure = ""
    if root.kind == "dir" {
      let tracked = if opts.tracked { set.from([f"{entry.path}" for entry in fs.walk(fp"{target}", gitignore: true, hidden: true, stat: false)?]) } else { null }
      match listing(fp"{target}", target, opts, lines, 1, root.dev, tracked) {
        Ok(found) => { inner = found }
        Err(failure) => { gnu.error(f"{target}: {gnu.strerror(failure)}"); failed = true }
      }
      failure = closed(inner)
      # An empty directory is none that anything is in, and doesn't count itself.
      if failure == "" and ! inner.lines.is_empty() { totals = {dirs: totals.dirs + 1 + inner.counts.dirs, files: totals.files + inner.counts.files} }
    } else { totals.files += 1 }
    let own = root.size + (if opts.totals { inner.size } else { 0 })
    size += own
    if opts.json { written += json_lines(opts, root, target, null, own, inner.lines, after); continue }
    let mark = if opts.classify and ! target.ends_with("/") { mark_of(root) } else { "" }
    written += [f"{details(opts, root, own)}{painted(opts, root, quoted_name(opts, target))}{mark}{failure}", @inner.lines]
  }
  if opts.json {
    let report = f"  {{\"type\":\"report\",\"directories\":{totals.dirs}{if opts.dirs_only { "" } else { f",\"files\":{totals.files}" }}}}"
    written = ["[", @written, @if opts.no_report { [] } else { [",", report] }, "]"]
  } else if ! opts.no_report {
    let files = if opts.dirs_only { "" } else { f", {plural(totals.files, "file", "files")}" }
    let used = if ! opts.totals { "" } else if opts.si or opts.human { f" {short_size(size, step: if opts.si { 1000 } else { 1024 })} used in " } else { f" {size:>11} bytes used in " }
    written += ["", f"{used}{plural(totals.dirs, "directory", "directories")}{files}"]
  }
  let text = written.join("\n") + "\n"
  if opts.output == "" { gnu.write_text(text) } else {
    fp"{opts.output}".write(text) ?? { |failure| gnu.error(f"{opts.output}: {gnu.strerror(failure)}"); exit 1 }
  }
  if failed { exit 2 }
}
