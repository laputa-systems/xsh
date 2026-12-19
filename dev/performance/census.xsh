##! The source census: inventories the tracked XSH sources of one or more Git
##! repositories. A candidate is a tracked `.xsh` file or a tracked file whose
##! first line is an `xsh` shebang. Each candidate gets a role from the first
##! matching rule in `ROLE_RULES`, a parse status from `xsht ast` (or
##! `excluded` when the repository's `xsht-config.ini` excludes it), its
##! SHA-256, its static imports resolved to census paths and its textual
##! dynamic loads. The report also groups files with equal digests.
##!
##!     xsh dev/performance/cli/census.xsh -- --repo . [--repo PATH ...] --json PATH

## One ordered role rule: its name, the role it assigns and what it matches.
export type RoleRule = {rule: Str, role: Str, matches: Str}

## A static import, with the census path of the module it names, or the
## absolute path of a module outside the repository, or null when unresolved.
export type Import = {module: Str, resolved: Str?}

## One candidate file. `status` is `parsed`, `parse-failed`, `excluded` or
## `unreadable`; an unreadable file has no digest.
export type FileRecord = {
  repo: Str,
  path: Str,
  role: Str,
  rule: Str,
  status: Str,
  sha256: Str?,
  imports: List[Import],
  dynamic_imports: List[Str],
}

## A scanned repository: its resolved root, `HEAD` commit and the `xsht` that
## parsed its files.
export type Repo = {root: Str, head: Str, xsht: Str}

## A file in a duplicate group.
export type FileRef = {repo: Str, path: Str}

## Files with equal SHA-256 digests.
export type Duplicate = {sha256: Str, files: List[FileRef]}

## The number of files of one role and status in one repository.
export type Count = {repo: Str, role: Str, status: Str, count: Int}

## Totals over the whole census.
export type Summary = {
  candidates: Int,
  classified: Int,
  unclassified: Int,
  unresolved_imports: Int,
  duplicate_groups: Int,
  counts: List[Count],
}

## The census report that `--json` writes.
export type Report = {
  tool_version: Int,
  repos: List[Repo],
  files: List[FileRecord],
  duplicates: List[Duplicate],
  summary: Summary,
}

## The role and the rule that matched one path.
export type Role = {role: Str, rule: Str}

## The command-line options of the entry script; `help` asks for the help text.
export type Options = {repos: List[Path], json: Path?, help: Bool}

## A census that cannot run: no parser for a repository.
export error CensusError = NoParser

## A refused command line; the message is the argparse-style error.
export error UsageError = Refused

## The role rules, in the order `classify` tries them; the first match wins.
export const ROLE_RULES: List[RoleRule] = [
  RoleRule(
    rule: "rejection",
    role: "rejection fixture",
    matches: "rejected, invalid, reject or error fixture names; checker fixtures",
  ),
  RoleRule(rule: "generated", role: "generated", matches: "generated directory or generated filename"),
  RoleRule(rule: "benchmark", role: "bench input", matches: "bench or dev/performance tree"),
  RoleRule(rule: "example", role: "example", matches: "examples, docs, or showcase tree"),
  RoleRule(rule: "test-support", role: "library", matches: "core/tests/support"),
  RoleRule(rule: "tests", role: "test", matches: "test directories or test declarations"),
  RoleRule(rule: "installed", role: "installed", matches: "package files or profile installation tree"),
  RoleRule(rule: "library", role: "library", matches: "lib or stdlib tree"),
  RoleRule(
    rule: "entry",
    role: "program",
    matches: "xsh shebang, main declaration, bin, boot, service or core entry",
  ),
  RoleRule(rule: "workspace-module", role: "library", matches: "known XSH or Laputa module directories"),
  RoleRule(rule: "workspace-script", role: "program", matches: "known top-level and tooling scripts"),
]

## The usage line of the entry script.
export const USAGE = "usage: census.xsh [-h] --repo REPO --json JSON"

## The help text of the entry script.
export const HELP = """usage: census.xsh [-h] --repo REPO --json JSON

options:
  -h, --help   show this help message and exit
  --repo REPO
  --json JSON
"""

const MODULE = rx"(?m)^\s*(?:use|import)\s+([A-Za-z_][\w]*(?:\.[A-Za-z_][\w]*)*)\b"
const DYNAMIC = rx"\bmodule\.load\s*\([^\n]*"
const TEST = rx"(?m)^\s*test\s+[\w-]+\s*\{"
const MAIN = rx"(?m)^\s*(?:cli\s+)?(?:proc\s+)?main(?:\s|\()"
const MODULE_DIRS = ["guest", "infra", "installer", "packages", "pm", "refresh", "seed", "system", "trust", "xinfra", "xinit", "dev"]
const REPLACEMENT = "\u{FFFD}"

# A candidate before parsing and import resolution.
type Candidate = {record: FileRecord, text: Str, parse: Bool}

proc is_file(file: Path) [fs, error] -> Result[Bool, Error] {
  Ok(file.exists()? and file.is_file()?)
}

# Keep the census's historical bytewise replacement: each byte that does not
# start a valid sequence becomes U+FFFD. Native decode_lossy() instead groups
# the valid prefix of an interrupted multibyte sequence into one replacement.
pure lossy_text(data: Bytes) -> Str {
  if let Ok(text) = data.utf8() { return text }
  var text = ""
  var index = 0
  while index < data.len() {
    let lead = data.byte_at(index) ?? 0
    let width = if lead < 128 { 1 } else if lead >= 240 { 4 } else if lead >= 224 { 3 } else { 2 }
    if let Ok(piece) = data[index..index + width].utf8() {
      text += piece
      index += width
    } else {
      text += REPLACEMENT
      index += 1
    }
  }

  text
}

# The last component of a path spelling, as Python's `PurePath.name`.
pure base_name(word: Str) -> Str {
  let parts = [part for part in word.split("/") |> where ! .is_empty() and . != "."]
  if parts.is_empty() { "" } else { parts[-1] }
}

## Splits a line into words as Python's `shlex.split` does: POSIX quotes and
## backslashes, no comments and no expansion. Returns null where `shlex.split`
## raises, for an unterminated quote or a trailing backslash.
export pure shell_words(line: Str) -> List[Str]? {
  var word = ""
  var started = false
  var quote = ""
  var escaped = false
  let words: List[Str] = collect {
    for ch in line {
      if escaped {
        # Inside double quotes a backslash escapes only `"` and `\`.
        if quote == "\"" and ch != "\"" and ch != "\\" { word += "\\" }
        word += ch
        escaped = false
      } else if quote == "'" {
        if ch == "'" { quote = "" } else { word += ch }
      } else if quote == "\"" {
        if ch == "\"" {
          quote = ""
        } else if ch == "\\" {
          escaped = true
        } else {
          word += ch
        }
      } else if ch == "'" or ch == "\"" {
        quote = ch
        started = true
      } else if ch == "\\" {
        escaped = true
        started = true
      } else if ch in [" ", "\t", "\r", "\n"] {
        yield word when started
        word = ""
        started = false
      } else {
        word += ch
        started = true
      }
    }

    return null when quote != "" or escaped
    yield word when started
  }
  words
}

## Whether the first line of `data` is a shebang that runs `xsh`, directly or
## through `env`.
export pure shebang(data: Bytes) -> Bool {
  let line = data.split(b"\n")[0]
  return false when ! line.starts_with(b"#!")
  guard let text = line[2..].utf8() else { return false }
  let words = shell_words(text)
  return false when words == null or words.is_empty()
  return true when base_name(words[0]) == "xsh"
  base_name(words[0]) == "env" and (words[1..] |> any { |word| base_name(word) == "xsh" })
}

## The role of a candidate and the rule that assigned it, from its path, its
## text and whether it has an `xsh` shebang.
export pure classify(rel: Str, text: Str, is_shebang: Bool) -> Role {
  let parts = rel.lower().split("/")
  let name = parts[-1]
  let checker = "tests/fixtures/" in rel and (parts |> any { |part| part in ["syntax", "sema", "checker", "check"] })
  let rejected = parts |> any { |part| part in ["invalid", "reject", "rejected", "errors"] }
  let fixture = "fixtures" in parts and (["invalid", "reject", "error"] |> any { |word| word in name })
  return Role(role: "rejection fixture", rule: "rejection") when checker or rejected or fixture
  return Role(role: "generated", rule: "generated") when "generated" in parts or name.ends_with(".generated.xsh")
  return Role(role: "bench input", rule: "benchmark") when parts[0] == "bench" or rel.starts_with("dev/performance/")
  if parts[0] in ["examples", "docs", "showcase"] or "examples" in parts or "docs" in parts {
    return Role(role: "example", rule: "example")
  }

  return Role(role: "library", rule: "test-support") when rel.starts_with("core/tests/support/")
  return Role(role: "test", rule: "tests") when "tests" in parts or ! TEST.find(text).is_empty()
  return Role(role: "installed", rule: "installed") when parts[0] == "profiles" or (parts[0] == "packages" and "files" in parts)
  return Role(role: "library", rule: "library") when "lib" in parts or parts[0] == "stdlib"
  let entry = is_shebang or ! MAIN.find(text).is_empty() or (parts |> any { |part| part in ["bin", "boot", "service"] })
  return Role(role: "program", rule: "entry") when entry or parts[0] == "core"
  return Role(role: "library", rule: "workspace-module") when parts[0] in MODULE_DIRS
  return Role(role: "program", rule: "workspace-script") when parts.len() == 1 or parts[0] in ["tools", "formal", "qualification"]
  Role(role: "unclassified", rule: "no-match")
}

pure is_space(line: Str) -> Bool {
  line.byte_slice(0, length: 1).trim().is_empty()
}

## The values of `key` in the top section of a `xsht-config.ini` text: the
## value on the key's line and each indented continuation line.
export pure config_entries(config: Str, key: Str) -> List[Str] {
  var active = false
  collect {
    for line in config.lines() {
      continue when line.trim().is_empty() or line.trim().starts_with("#")
      break when line.starts_with("[")
      if ! is_space(line) and "=" in line {
        let pair = line.split("=", maxsplit: 1)
        active = pair[0].trim() == key
        yield pair[1].trim() when active and ! pair[1].trim().is_empty()
      } else if active and is_space(line) {
        yield line.trim()
      }
    }
  }
}

## The values of `key` in `ROOT/xsht-config.ini`, or none without the file.
export proc config_values(root: Path, key: Str) [fs, error] -> Result[List[Str], Error] {
  let config = fp"{root}/xsht-config.ini"
  return Ok([]) when ! config.exists()
  config_entries(config.read_text()?, key)
}

# Whether `name` matches a glob segment whose only wildcard is `*`.
pure segment_matches(name: Str, pattern: Str) -> Bool {
  let pieces = pattern.split("*")
  return name == pattern when pieces.len() == 1
  let first = pieces[0]
  let last = pieces[-1]
  return false when name.byte_len() < first.byte_len() + last.byte_len()
  return false when ! name.starts_with(first) or ! name.ends_with(last)
  let end = name.byte_len() - last.byte_len()
  var position = first.byte_len()
  for piece in pieces[1..-1] {
    let found = name.find(piece, start: position)
    return false when found == null or found + piece.byte_len() > end
    position = found + piece.byte_len()
  }

  true
}

pure match_parts(parts: List[Str], patterns: List[Str]) -> Bool {
  return parts.is_empty() when patterns.is_empty()
  if patterns[0] == "**" {
    let skipped = match_parts(parts, patterns[1..])
    return skipped or (! parts.is_empty() and match_parts(parts[1..], patterns))
  }

  ! parts.is_empty() and segment_matches(parts[0], patterns[0]) and match_parts(parts[1..], patterns[1..])
}

## Whether a repository path matches an `exclude` glob: `**` matches any
## number of segments and `*` any text within one segment.
export pure matches(rel: Str, pattern: Str) -> Bool {
  match_parts(rel.split("/"), pattern.split("/"))
}

proc is_executable(file: Path) [fs, error] -> Result[Bool, Error] {
  Ok(is_file(file)? and fs.stat(file, follow_symlinks: true)?.mode.bit_and(73) != 0)
}

## The `xsht` that parses a repository's files: its verification build, then
## its debug build, then `xsht` on `PATH`.
export proc parser_path(root: Path) [fs, env, process, error] -> Result[Path, Error] {
  for candidate in [fp"{root}/target/verification/xsht", fp"{root}/target/debug/xsht"] {
    return Ok(candidate) when is_executable(candidate)
  }

  guard let found = process.which("xsht") else {
    return Err(CensusError.NoParser(f"xsht not found for {root}"))
  }

  found.resolve()
}

## The parse status of one file: `parsed` when `xsht ast` accepts it.
export proc parse(xsht: Path, root: Path, rel: Str) [fs, env, process, error] -> Result[Str, Error] {
  cd (root) {
    let status = run.status --timeout=30s $xsht ast fp"{root}/{rel}" > p"/dev/null" 2> p"/dev/null"
    return Ok(if status.ok { "parsed" } else { "parse-failed" })
  }
}

proc git_head(root: Path) [process, error] -> Result[Str, Error] {
  let out = run.text --timeout=30s git -C $root rev-parse HEAD
  out.trim()
}

proc tracked(root: Path) [process, error] -> Result[List[Str], Error] {
  let listing = run.bytes --timeout=30s git -C $root ls-files -z
  [lossy_text(raw) for raw in listing.split(b"\x00") |> where ! .is_empty()]
}

# The candidates of one repository, in `git ls-files` order, before parsing.
proc candidates(root: Path, exclusions: List[Str]) [fs, process, error] -> Result[List[Candidate], Error] {
  let repo = root.display()
  collect {
    for rel in tracked(root)? {
      let read = try { fp"{root}/{rel}".read_bytes()? }
      guard let data = read else {
        continue when ! rel.ends_with(".xsh")
        let role = classify(rel, "", false)
        let record = FileRecord(
          repo:,
          path: rel,
          ...role,
          status: "unreadable",
          sha256: null,
          imports: [],
          dynamic_imports: [],
        )
        yield Candidate(record:, text: "", parse: false)
        continue
      }

      let is_shebang = shebang(data)
      continue when ! rel.ends_with(".xsh") and ! is_shebang
      let text = lossy_text(data)
      let role = classify(rel, text, is_shebang)
      let excluded = exclusions |> any { |pattern| matches(rel, pattern) }
      let record = FileRecord(
        repo:,
        path: rel,
        ...role,
        status: if excluded { "excluded" } else { "" },
        sha256: data.sha256().hex(),
        imports: [],
        dynamic_imports: [],
      )
      yield Candidate(record:, text:, parse: ! excluded)
    }
  }
}

# The resolved form of a path for the import index: through the filesystem
# when it exists, otherwise as spelled.
proc resolved_key(file: Path) [fs, error] -> Result[Str, Error] {
  if file.exists() { file.resolve()?.display() } else { file.display() }
}

# The directory of the nearest `xsht-config.ini` at or above `dir`.
proc config_dir(dir: Path) [fs, error] -> Result[Path?, Error] {
  var current = dir
  while ! is_file(fp"{current}/xsht-config.ini") {
    return Ok(null) when current.parent() == current
    current = current.parent()
  }

  current
}

# Python's `base / entry`: an absolute entry replaces the base.
pure joined(base: Path, entry: Str) -> Path {
  if entry.starts_with("/") { fp"{entry}" } else { fp"{base}/{entry}" }
}

# The directories a file's static imports are searched in: its own directory,
# `XSH_MODULE_PATH` entries and the nearest configuration's `module_path`.
proc import_roots(root: Path, rel: Str) [fs, env, error] -> Result[List[Path], Error] {
  let dir = fp"{root}/{rel}".parent()
  let module_path = env.get_or("XSH_MODULE_PATH", "")?
  let from_env = [joined(root, entry) for entry in module_path.split(":") |> where ! .is_empty()]
  let config = config_dir(dir)?
  return Ok([dir, @from_env]) when config == null
  let configured = config_values(config, "module_path")?
  let entries = if configured.is_empty() { ["."] } else { configured }
  [dir, @from_env, @[joined(config, entry) for entry in entries]]
}

pure with_status(record: FileRecord, status: Str) -> FileRecord {
  FileRecord(
    repo: record.repo,
    path: record.path,
    role: record.role,
    rule: record.rule,
    status:,
    sha256: record.sha256,
    imports: record.imports,
    dynamic_imports: record.dynamic_imports,
  )
}

# Resolves each static import of a parsed file and lists its dynamic loads.
proc resolve_imports(record: FileRecord, text: Str, known: Map[FileRef]) [fs, env, error] -> Result[FileRecord, Error] {
  let root = fp"{record.repo}"
  let roots = import_roots(root, record.path)?
  let imports: List[Import] = collect {
    for found in MODULE.find(text) {
      let name = MODULE.captures(found.text)[1]
      let relative = name.replace(".", with: "/")
      var target: Str? = null
      for base in roots {
        let candidate = fp"{base}/{relative}.xsh"
        continue when ! is_file(candidate)
        let key = candidate.resolve()?.display()
        if key in known {
          let match_ref = known[key]
          target = if match_ref.repo == record.repo { match_ref.path } else { key }
        }

        break
      }

      yield Import(module: name, resolved: target)
    }
  }
  let dynamic_imports = [found.text for found in DYNAMIC.find(text)]
  FileRecord(
    repo: record.repo,
    path: record.path,
    role: record.role,
    rule: record.rule,
    status: record.status,
    sha256: record.sha256,
    imports:,
    dynamic_imports:,
  )
}

## Scans the repositories and builds the census report. `xsht` overrides the
## parser of every repository; by default each uses `parser_path`. Files are
## parsed on a worker pool, and the report keeps `git ls-files` order.
export proc census(roots: List[Path], xsht: Path? = null) [fs, env, process, error] -> Result[Report, Error] {
  var pending: List[Candidate] = []
  var parsers: Map[Path] = {}
  let repos: List[Repo] = collect {
    for given in roots {
      let root = given.resolve()?
      let head = git_head(root)?
      let parser = xsht ?? parser_path(root)?
      yield Repo(root: root.display(), head:, xsht: parser.display())
      parsers[root.display()] = parser
      pending += candidates(root, config_values(root, "exclude")?)?
    }
  }

  let parsed = pending |> par-map { |item|
    if item.parse {
      let status = parse(parsers[item.record.repo], fp"{item.record.repo}", item.record.path)?
      Candidate(with_status(item.record, status), item.text, true)
    } else {
      item
    }
  }
  var known: Map[FileRef] = {}
  for item in parsed {
    let key = resolved_key(fp"{item.record.repo}/{item.record.path}")?
    known[key] = FileRef(repo: item.record.repo, path: item.record.path)
  }

  let files: List[FileRecord] = collect {
    for item in parsed {
      yield if item.record.status == "parsed" { resolve_imports(item.record, item.text, known)? } else { item.record }
    }
  }

  Ok(report(repos, files))
}

## The duplicate groups and summary of a census over `files`.
export pure report(repos: List[Repo], files: List[FileRecord]) -> Report {
  var groups: Map[List[FileRef]] = {}
  var tallies: Map[Count] = {}
  for file in files {
    let key = [file.repo, file.role, file.status].join("\0")
    let previous = tallies.get(key) ?? Count(repo: file.repo, role: file.role, status: file.status, count: 0)
    tallies[key] = Count(repo: file.repo, role: file.role, status: file.status, count: previous.count + 1)
    if file.sha256 != null {
      groups[file.sha256] = (groups.get(file.sha256) ?? []) + [FileRef(repo: file.repo, path: file.path)]
    }
  }

  let duplicates = [Duplicate(digest, refs) for {key: digest, value: refs} in groups if refs.len() > 1]
  let counts = [count for {value: count} in tallies]
  let unresolved = files |> map { |file| file.imports |> where .resolved == null |> count() } |> sum()
  let summary = Summary(
    candidates: files.len(),
    classified: files |> where .role != "unclassified" |> count(),
    unclassified: files |> where .role == "unclassified" |> count(),
    unresolved_imports: unresolved,
    duplicate_groups: duplicates.len(),
    counts:,
  )
  Report(tool_version: 1, repos:, files:, duplicates:, summary:)
}

## The lines the entry script prints after writing the report.
export pure summary_lines(report: Report) -> List[Str] {
  let summary = report.summary
  [
    @[f"{count.repo} | {count.role} | {count.status}: {count.count}" for count in summary.counts],
    f"candidates: {summary.candidates}; classified: {summary.classified}; unclassified: {summary.unclassified}",
    f"duplicate groups: {summary.duplicate_groups}; unresolved imports: {summary.unresolved_imports}",
  ]
}

## Parses the arguments as the Python entry's argparse parser did: one or more
## `--repo PATH` and a required `--json PATH`.
export pure parse_args(argv: List[Str]) -> Result[Options, Error] {
  var repos = []
  var json_path = null
  var position = 0
  let unknown: List[Str] = collect {
    while position < argv.len() {
      let word = argv[position]
      position += 1
      return Ok(Options(repos:, json: json_path, help: true)) when word == "-h" or word == "--help"
      let flag = word.split("=", maxsplit: 1)[0]
      if flag == "--repo" or flag == "--json" {
        let value = if "=" in word {
          word.split("=", maxsplit: 1)[1]
        } else {
          if position >= argv.len() or (argv[position].starts_with("-") and argv[position] != "-") {
            return Err(UsageError.Refused(f"argument {flag}: expected one argument"))
          }

          position += 1
          argv[position - 1]
        }
        if flag == "--repo" { repos += [fp"{value}"] } else { json_path = fp"{value}" }
      } else {
        yield word
      }
    }
  }

  let missing: List[Str] = collect {
    yield "--repo" when repos.is_empty()
    yield "--json" when json_path == null
  }
  if ! missing.is_empty() {
    return Err(UsageError.Refused(f"the following arguments are required: {missing.join(", ")}"))
  }

  if ! unknown.is_empty() { return Err(UsageError.Refused(f"unrecognized arguments: {unknown.join(" ")}")) }
  Options(repos:, json: json_path, help: false)
}
