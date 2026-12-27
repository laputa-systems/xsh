#!/bin/xsh
use lib.search
use lib.textio_a1 as tio

const USAGE = """Usage: rg [OPTION]... PATTERN [PATH]...
       rg [OPTION]... -e PATTERN... [PATH]...
       rg [OPTION]... --files [PATH]...
       COMMAND | rg [OPTION]... PATTERN
Print the lines that match PATTERN, a regular expression, in each PATH, in what
a pipe brings, or below the current directory. Below a directory, hidden files,
binary files and the ones that a .gitignore names are left out.

Matching:
  -e, --regexp PATTERN         a pattern; more than one can be given
  -f, --file FILE              patterns from FILE, one on each line
  -i, --ignore-case            case doesn't matter
  -S, --smart-case             case matters only for an upper case letter
  -s, --case-sensitive         case matters (the default)
  -F, --fixed-strings          PATTERN is plain text
  -w, --word-regexp            only whole words
  -x, --line-regexp            only whole lines
  -v, --invert-match           the lines that don't match
  -m, --max-count N            at most N lines of each file
  -U, --multiline              a match can go on to the next line
  -a, --text                   search binary files as text

Files:
  -g, --glob GLOB              only files that match GLOB, or not with !GLOB
      --iglob GLOB             the same, but case doesn't matter
  -t, --type TYPE              only files of TYPE, such as py or rust
  -T, --type-not TYPE          no files of TYPE
      --type-list              list the types and their globs
  -., --hidden                 hidden files too
      --no-ignore              files that a .gitignore names too
  -u, --unrestricted           --no-ignore; twice: also --hidden; thrice:
                               also binary files
  -d, --max-depth N            at most N levels down
  -L, --follow                 follow symbolic links
      --sort KEY, --sortr KEY  by path or modified time, or in reverse

Output:
  -n, --line-number            line numbers (the default on a terminal)
  -N, --no-line-number         no line numbers
  -H, --with-filename          the file's name with each line
  -I, --no-filename            never the file's name
      --heading, --no-heading  the name above its lines, or in each line
  -A, --after-context N        N lines after each match
  -B, --before-context N       N lines before it
  -C, --context N              N lines on both sides
  -o, --only-matching          only what matched
  -r, --replace TEXT           TEXT in place of what matched; $1 is a group
  -c, --count                  how many lines match
      --count-matches          how many matches there are
      --include-zero           files without a match too, with -c
  -l, --files-with-matches     only the names of the files
      --files-without-match    only the names of the others
      --files                  the files that would be searched
  -0, --null                   end each file name with a NUL byte
  -q, --quiet                  print nothing; the status tells
  -b, --byte-offset            where each line starts in its file
      --column, --no-column    the column of the first match
      --vimgrep                a line with file, line and column for each match
      --passthru               the lines that don't match too
  -M, --max-columns N          leave out lines of N bytes or more
      --trim                   without the space at the start of a line
  -p, --pretty                 --color always --heading -n
      --color WHEN             never, auto or always
      --no-messages            no word about files that can't be read
      --help                   display this help
"""

const WORD_START = r"\b{start-half}"
const WORD_END = r"\b{end-half}"

type FileType = {name: Str, globs: List[Str]}
const TYPES: List[FileType] = [
  {name: "asm", globs: ["*.S", "*.asm", "*.s"]}, {name: "awk", globs: ["*.awk"]}, {name: "bat", globs: ["*.bat"]},
  {name: "c", globs: ["*.[chH]", "*.[chH].in", "*.cats"]}, {name: "cmake", globs: ["*.cmake", "CMakeLists.txt"]},
  {name: "config", globs: ["*.cfg", "*.conf", "*.config", "*.ini"]},
  {name: "cpp", globs: ["*.[ChH]", "*.[ChH].in", "*.[ch]pp", "*.[ch]pp.in", "*.[ch]xx", "*.[ch]xx.in", "*.cc", "*.cc.in", "*.hh", "*.hh.in", "*.inl"]},
  {name: "cs", globs: ["*.cs"]}, {name: "css", globs: ["*.css", "*.scss"]}, {name: "csv", globs: ["*.csv"]}, {name: "dart", globs: ["*.dart"]},
  {name: "diff", globs: ["*.diff", "*.patch"]}, {name: "docker", globs: ["*Dockerfile*"]}, {name: "elixir", globs: ["*.eex", "*.ex", "*.exs", "*.heex", "*.leex", "*.livemd"]},
  {name: "erlang", globs: ["*.erl", "*.hrl"]}, {name: "fish", globs: ["*.fish"]}, {name: "go", globs: ["*.go"]}, {name: "gradle", globs: ["*.gradle", "*.gradle.kts", "gradle.properties", "gradlew"]},
  {name: "h", globs: ["*.h", "*.hh", "*.hpp"]}, {name: "haskell", globs: ["*.c2hs", "*.cpphs", "*.hs", "*.hsc", "*.lhs"]}, {name: "html", globs: ["*.ejs", "*.htm", "*.html"]},
  {name: "java", globs: ["*.java", "*.jsp", "*.jspx", "*.properties"]}, {name: "js", globs: ["*.cjs", "*.js", "*.jsx", "*.mjs", "*.vue"]},
  {name: "json", globs: ["*.json", "*.sarif", "composer.lock"]}, {name: "kotlin", globs: ["*.kt", "*.kts"]}, {name: "less", globs: ["*.less"]},
  {name: "lisp", globs: ["*.el", "*.jl", "*.lisp", "*.lsp", "*.sc", "*.scm"]}, {name: "lock", globs: ["*.lock", "package-lock.json"]}, {name: "log", globs: ["*.log"]},
  {name: "lua", globs: ["*.lua"]}, {name: "m4", globs: ["*.ac", "*.m4"]},
  {name: "make", globs: ["*.mak", "*.mk", "[Gg][Nn][Uu]makefile", "[Gg][Nn][Uu]makefile.am", "[Gg][Nn][Uu]makefile.in", "[Mm]akefile", "[Mm]akefile.am", "[Mm]akefile.in"]},
  {name: "man", globs: ["*.[0-9][cEFMmpSx]", "*.[0-9lnpx]"]}, {name: "markdown", globs: ["*.markdown", "*.md", "*.mdown", "*.mdwn", "*.mdx", "*.mkd", "*.mkdn"]},
  {name: "md", globs: ["*.markdown", "*.md", "*.mdown", "*.mdwn", "*.mdx", "*.mkd", "*.mkdn"]}, {name: "meson", globs: ["meson.build", "meson.options", "meson_options.txt"]},
  {name: "nix", globs: ["*.nix"]}, {name: "objc", globs: ["*.h", "*.m"]}, {name: "ocaml", globs: ["*.ml", "*.mli", "*.mll", "*.mly"]}, {name: "org", globs: ["*.org", "*.org_archive"]},
  {name: "perl", globs: ["*.PL", "*.perl", "*.pl", "*.plh", "*.plx", "*.pm", "*.t"]}, {name: "php", globs: ["*.php", "*.php3", "*.php4", "*.php5", "*.php7", "*.php8", "*.pht", "*.phtml"]},
  {name: "protobuf", globs: ["*.proto"]}, {name: "py", globs: ["*.py", "*.pyi"]}, {name: "python", globs: ["*.py", "*.pyi"]}, {name: "r", globs: ["*.R", "*.Rmd", "*.Rnw", "*.r"]},
  {name: "rst", globs: ["*.rst"]}, {name: "ruby", globs: ["*.gemspec", "*.rb", "*.rbw", ".irbrc", "Gemfile", "Rakefile", "config.ru"]}, {name: "rust", globs: ["*.rs"]},
  {name: "sass", globs: ["*.sass", "*.scss"]}, {name: "scala", globs: ["*.sbt", "*.scala"]},
  {name: "sh", globs: ["*.bash", "*.bashrc", "*.csh", "*.cshrc", "*.ksh", "*.kshrc", "*.sh", "*.tcsh", "*.zsh", ".bash_login", ".bash_logout", ".bash_profile", ".bashrc", ".cshrc", ".kshrc", ".login", ".logout", ".profile", ".tcshrc", ".zlogin", ".zlogout", ".zprofile", ".zshenv", ".zshrc", "bash_login", "bash_logout", "bash_profile", "bashrc", "profile", "zlogin", "zlogout", "zprofile", "zshenv", "zshrc"]},
  {name: "sql", globs: ["*.psql", "*.sql"]}, {name: "svelte", globs: ["*.svelte"]}, {name: "svg", globs: ["*.svg"]}, {name: "swift", globs: ["*.swift"]},
  {name: "systemd", globs: ["*.automount", "*.conf", "*.device", "*.link", "*.mount", "*.path", "*.scope", "*.service", "*.slice", "*.socket", "*.swap", "*.target", "*.timer"]},
  {name: "tcl", globs: ["*.tcl"]}, {name: "tex", globs: ["*.bib", "*.cls", "*.dtx", "*.ins", "*.ltx", "*.sty", "*.tex"]},
  {name: "tf", globs: ["*.auto.tfvars", "*.auto.tfvars.json", "*.terraform.lock.hcl", "*.terraformrc", "*.tf", "*.tf.json", "*.tfrc", "terraform.rc", "terraform.tfvars", "terraform.tfvars.json"]},
  {name: "toml", globs: ["*.toml", "Cargo.lock"]}, {name: "ts", globs: ["*.cts", "*.mts", "*.ts", "*.tsx"]}, {name: "txt", globs: ["*.txt"]}, {name: "typescript", globs: ["*.cts", "*.mts", "*.ts", "*.tsx"]},
  {name: "vim", globs: ["*.vim", ".gvimrc", ".vimrc", "_gvimrc", "_vimrc", "gvimrc", "vimrc"]}, {name: "xml", globs: ["*.dtd", "*.rng", "*.sch", "*.xhtml", "*.xjb", "*.xml", "*.xml.dist", "*.xsd", "*.xsl", "*.xslt"]},
  {name: "xsh", globs: ["*.xsh"]}, {name: "yaml", globs: ["*.yaml", "*.yml"]}, {name: "zig", globs: ["*.zig"]},
  {name: "zsh", globs: ["*.zsh", ".zlogin", ".zlogout", ".zprofile", ".zshenv", ".zshrc", "zlogin", "zlogout", "zprofile", "zshenv", "zshrc"]},
]

type RgOptions = {
  patterns: List[Str], pattern_files: List[Str], ignore_case: Bool, smart_case: Bool, case_sensitive: Bool, fixed: Bool, word: Bool, line_match: Bool,
  invert: Bool, max_count: Int, multiline: Bool, as_text: Bool, globs: List[Str], iglobs: List[Str], types: List[Str], types_not: List[Str], type_list: Bool,
  hidden: Bool, no_ignore: Bool, unrestricted: Bool, max_depth: Int, follow: Bool, sort: Str, sortr: Str, line_numbers: Bool, no_line_numbers: Bool,
  with_filename: Bool, no_filename: Bool, short_h: Bool, heading: Bool, no_heading: Bool, after: Int, before: Int, context: Int, only_matching: Bool, replacement: Str?,
  count: Bool, count_matches: Bool, include_zero: Bool, list_files: Bool, list_others: Bool, files: Bool, null_names: Bool, quiet: Bool, byte_offset: Bool, column: Bool,
  no_column: Bool, vimgrep: Bool, passthru: Bool, max_columns: Int, trim: Bool, pretty: Bool, color: Str, no_messages: Bool, help: Bool, operands: List[Str],
}

type Target = {path: Path?, label: Str, found: Bool}
type GlobRule = {expression: Regex, keeps: Bool, whole: Bool}
type Selection = {globs: List[GlobRule], types: List[Regex], types_not: List[Regex], hidden: Bool, tracked: Bool, max_depth: Int, follow: Bool}
type Query = {expression: Regex, everywhere: Bool, crosses: Bool, folds: Bool}
type Span = {start: Int, end: Int, text: Str}
type Hits = {lines: List[Str], numbers: List[Int]}

# TEXT without the slashes at its end, so that `d/` and `d` name one directory.
pure bare_path(text: Str) -> Str {
  var end = text.byte_len()
  while end > 1 and text.byte_at(end - 1) == 47 { end -= 1 }
  text.byte_slice(0, length: end)
}

pure glob_rule(pattern: Str, insensitive: Bool) -> Result[GlobRule, Error] {
  let keeps = ! pattern.starts_with("!")
  let named = bare_path(if keeps { pattern } else { pattern.byte_slice(1) })
  let whole = "/" in named
  let expression = search.glob_expression(if named.starts_with("/") { named.byte_slice(1) } else { named })
  {expression: regex.compile(if insensitive { f"(?i){expression}" } else { expression })?, keeps, whole}
}

pure type_globs(names: List[Str]) -> Result[List[Regex], Error] {
  Ok(collect {
    for name in names {
      let known = [kind for kind in TYPES if kind.name == name]
      fail f"unrecognized file type: {name}" when known.is_empty()
      for glob in known[0].globs { yield regex.compile(search.glob_expression(glob))? }
    }
  })
}

# What the last glob that matches REL says of it, or null when none does.
pure glob_verdict(rules: List[GlobRule], rel: Str, shown: Str) -> Bool? {
  let name = rel.split("/")[-1]
  var verdict = null
  for rule in rules {
    let fits = if rule.whole { rule.expression.matches(shown) } else { rule.expression.matches(name) }
    verdict = rule.keeps when fits
  }
  verdict
}

pure is_selected(rel: Str, shown: Str, choice: Selection) -> Bool {
  let parts = rel.split("/")
  let name = parts[-1]
  return false when choice.max_depth >= 0 and parts.len() > choice.max_depth
  var named = false
  if ! choice.globs.is_empty() {
    let front = shown.byte_slice(0, length: shown.byte_len() - rel.byte_len())
    for count in range(1, parts.len()) {
      let above = parts[..count].join("/")
      return false when glob_verdict(choice.globs, above, f"{front}{above}") == false
    }
    let verdict = glob_verdict(choice.globs, rel, shown)
    return false when verdict == false or (verdict == null and ! (choice.globs |> where .keeps |> collect()).is_empty())
    named = verdict == true
  }
  # A hidden file is searched when a glob names it, but nothing below a hidden directory is.
  if ! choice.hidden {
    for index, part in parts { return false when part.starts_with(".") and ! (named and index == parts.len() - 1) }
  }
  for expression in choice.types_not { return false when expression.matches(name) }
  return true when choice.types.is_empty()
  for expression in choice.types { return true when expression.matches(name) }
  false
}

# Whether the directory REL, which a link leads to, is one to look into. What
# leaves out a directory above it leaves out the link as well.
pure is_entered(rel: Str, front: Str, choice: Selection) -> Bool {
  let parts = rel.split("/")
  return false when choice.max_depth >= 0 and parts.len() >= choice.max_depth
  return false when ! choice.hidden and (parts |> any { |part| part.starts_with(".") })
  for count in range(1, parts.len() + 1) {
    let above = parts[..count].join("/")
    return false when glob_verdict(choice.globs, above, f"{front}{above}") == false
  }
  true
}

# The files below ROOT, whose names start with FRONT. ABOVE leads from the directory that was named to ROOT, when links led there, and CHAIN
# holds the directories on that way, so that a link back to one of them isn't followed.
proc files_below(root: Path, front: Str, above: Str, choice: Selection, chain: List[Path]) [fs, error] -> List[Target] {
  let looks_hidden = choice.hidden or ! (choice.globs |> where .keeps |> collect()).is_empty()
  let entries = fs.walk(root, gitignore: choice.tracked, hidden: looks_hidden, stat: false)? |> sort-by .path
  # The walk names each entry below the directory's own whole path.
  let base = if entries.is_empty() { "" } else { bare_path(entries[0].path.display()) }
  let skip = if base == "/" { 1 } else { base.byte_len() + 1 }
  # A glob with a slash is matched from the current directory.
  let here = f"{fs.cwd()?}/"
  let start = if front.starts_with("./") { front.byte_slice(2) } else if front.starts_with(here) { front.byte_slice(here.byte_len()) } else { front }
  collect {
    for entry in entries {
      let raw = entry.path.display()
      continue when raw.byte_len() <= skip
      let below = raw.byte_slice(skip)
      let rel = f"{above}{below}"
      var kind = entry.kind
      if kind == "symlink" and choice.follow {
        guard let info = fs.stat(entry.path, follow_symlinks: true) else { continue }
        if info.kind == "dir" and is_entered(rel, start, choice) {
          var holder = root.resolve()?
          var holders = chain.push(holder)
          for part in below.split("/")[..-1] {
            holder = holder / part
            holders += [holder]
          }
          if entry.path.resolve()? not in holders { yield @files_below(entry.path, front, f"{rel}/", choice, holders) }
        }
        kind = info.kind
      }
      yield Target(path: entry.path, label: f"{front}{rel}", found: true) when kind == "file" and is_selected(rel, f"{start}{rel}", choice)
    }
  }
}

# PATTERN with its letters outside ASCII in lower case, and with every escape as it was.
pure lowered(pattern: Str, folds: Bool) -> Str {
  return pattern unless folds
  [if letter.byte_len() > 1 { letter.lower() } else { letter } for letter in pattern].join("")
}

pure subject(query: Query, text: Str) -> Str {
  let low = if query.folds { text.lower() } else { text }
  if low.byte_len() == text.byte_len() { low } else { text }
}

pure is_hit(query: Query, line: Str) -> Bool { query.expression.matches(subject(query, line)) }

pure spans_in(query: Query, text: Str) -> List[Span] {
  [Span(start: found.start, end: found.end, text: text.byte_slice(found.start, length: found.end - found.start)) for found in query.expression.find(subject(query, text))]
}

pure literal(text: Str) -> Str { rx"[^A-Za-z0-9_ ]".replace(text, with: r"\$0") }

pure query_of(patterns: List[Str], opts: RgOptions) -> Result[Query, Error] {
  let plain = rx"\\.".replace(patterns.join(""), with: "")
  let smart = opts.smart_case and ! opts.case_sensitive and plain.lower() == plain
  let insensitive = smart or (opts.ignore_case and ! opts.case_sensitive)
  # The engine folds only ASCII letters, so other letters are compared in lower case.
  let folds = insensitive and rx"[^\x00-\x7f]".matches(patterns.join(""))
  let parts = [lowered(if opts.fixed { literal(pattern) } else { pattern }, folds) for pattern in patterns]
  for index, part in parts {
    if let Err(failure) = regex.compile(part) { fail f"regex parse error: {failure.message.replace("regex-compile: ", with: "")}" }
    # An escaped backslash before the `n` is no newline.
    fail f"the literal \"\\n\" is not allowed in a regex\n\nConsider enabling multiline mode with the --multiline flag (or -U for short)." when ! opts.multiline and ((! opts.fixed and rx"(?:^|[^\\])(?:\\\\)*\\n".matches(part)) or "\n" in patterns[index])
  }
  let either = [f"(?:{part})" for part in parts].join("|")
  let bounded = if opts.line_match { f"^(?:{either})$" } else if opts.word { f"{WORD_START}(?:{either}){WORD_END}" } else { either }
  let flags = if insensitive { "(?mi)" } else { "(?m)" }
  # These can match a line's end in the text of a whole file, so each line is looked at again by itself.
  let crosses = ! opts.fixed and rx"\\[sWDxuUpPAzafetvr0]|\[\^|\[:|\(\?[a-zA-Z-]*s".matches(either)
  Ok({expression: regex.compile(f"{flags}{bounded}")?, everywhere: ! opts.fixed and rx"\\[Az]".matches(either), crosses, folds})
}

pure newlines(text: Str) -> Int { text.count_lines() - (if text == "" or text.ends_with("\n") { 0 } else { 1 }) }

# The numbers of the lines of TEXT that match, counted from 1.
pure hits_in(text: Str, query: Query, opts: RgOptions) -> Hits {
  let nothing = Hits(lines: [], numbers: [])
  let wants_all = opts.invert or opts.passthru
  return nothing when text == "" or (! wants_all and ! query.everywhere and ! is_hit(query, text))
  var lines = text.split("\n")
  if text.ends_with("\n") { lines = lines[..lines.len() - 1] }
  let limit = if opts.max_count < 0 { lines.len() } else { opts.max_count }
  var numbers = []
  if query.everywhere and ! opts.multiline {
    numbers = collect { for index, line in lines { yield index + 1 when is_hit(query, line) } }
  } else {
    var last = 0
    var line = 1
    var from = 0
    for found in spans_in(query, text) {
      break when ! opts.invert and numbers.len() >= limit
      line += newlines(text.byte_slice(from, length: found.start - from))
      from = found.start
      let reach = line + newlines(found.text) - (if found.text.ends_with("\n") { 1 } else { 0 })
      for number in range(if line > last { line } else { last + 1 }, reach + 1) {
        last = number
        numbers += [number] when number <= lines.len() and (opts.multiline or ! query.crosses or is_hit(query, lines[number - 1]))
      }
    }
  }
  if opts.invert {
    var at = 0
    numbers = collect {
      for number in range(1, lines.len() + 1) {
        if at < numbers.len() and numbers[at] == number { at += 1 } else { yield number }
      }
    }
  }
  if numbers.len() > limit { numbers = numbers[..limit] }
  Hits(lines:, numbers:)
}

type Look = {
  color: Bool, heading: Bool, numbers: Bool, column: Bool, names: Bool, before: Int, after: Int, contexts: Bool,
  # How many lines and bytes of the input came before these lines.
  lines_above: Int, bytes_above: Int,
}

pure painted(text: Str, code: Str, look: Look) -> Str {
  if look.color { f"\x1b[0m{code}{text}\x1b[0m" } else { text }
}

# LINE with its matches in color or replaced.
pure marked(line: Str, query: Query, opts: RgOptions, look: Look) -> Str {
  return line when opts.invert or (! look.color and opts.replacement == null)
  var out = ""
  var at = 0
  for found in spans_in(query, line) {
    let shown = if let text = opts.replacement { query.expression.replace(found.text, with: text) } else { found.text }
    out += line.byte_slice(at, length: found.start - at)
    out += if shown == "" { "" } else { painted(shown, "\x1b[1m\x1b[31m", look) }
    at = found.end
  }
  out + line.byte_slice(at)
}

# What stands before a line: the file's name, the line's number, the column and the offset, each with SIGN behind it.
pure line_front(path: Str, number: Int, column: Int?, offset: Int?, sign: Str, look: Look) -> Str {
  let parts = collect {
    yield path when look.names and ! look.heading
    yield painted(f"{number + look.lines_above}", "\x1b[32m", look) when look.numbers
    if let at = column { yield painted(f"{at}", "", look) when look.column }
    if let at = offset { yield painted(f"{at}", "", look) }
  }
  [f"{part}{sign}" for part in parts].join("")
}

pure body(text: Str, matched: Bool, query: Query, opts: RgOptions, look: Look) -> Str {
  let kept = if opts.trim { rx"^[ \t\r\x0b\x0c]+".replace(text, with: "") } else { text }
  if opts.max_columns > 0 and kept.byte_len() >= opts.max_columns {
    if matched { "[Omitted long matching line]" } else { "[Omitted long context line]" }
  } else if matched {
    marked(kept, query, opts, look)
  } else {
    kept
  }
}

pure offset_of(starts: Map[Int, Int], number: Int) -> Int? {
  if number in starts { starts[number] } else { null }
}

# The output for one file, as `rg` prints it.
pure report(label: Str, hits: Hits, query: Query, opts: RgOptions, look: Look) -> Str {
  let {lines, numbers, ..} = hits
  let path = painted(label, "\x1b[35m", look)
  var starts: Map[Int, Int] = {}
  if opts.byte_offset {
    var offset = look.bytes_above
    for index, line in lines { starts[index + 1] = offset; offset += line.byte_len() + 1 }
  }
  var last = 0
  let rows = collect {
    for index, number in numbers {
      let first = if opts.passthru { 1 } else { number - look.before }
      let begin = if first > last { first } else { last + 1 }
      yield "--" when look.contexts and last > 0 and begin > last + 1 and ! opts.passthru
      for near in range(begin, number) { yield f"{line_front(path, near, null, offset_of(starts, near), "-", look)}{body(lines[near - 1], false, query, opts, look)}" }
      let line = lines[number - 1]
      let offset: Int? = offset_of(starts, number)
      let spans = if opts.invert or ! (opts.only_matching or opts.vimgrep or look.column) { [] } else { spans_in(query, line) }
      if opts.only_matching and ! opts.invert {
        for found in spans {
          let shown = if let text = opts.replacement { query.expression.replace(found.text, with: text) } else { found.text }
          yield f"{line_front(path, number, found.start + 1, if let base = offset { base + found.start } else { null }, ":", look)}{painted(shown, "\x1b[1m\x1b[31m", look)}" when found.text != ""
        }
      } else if opts.vimgrep and ! spans.is_empty() {
        for found in spans { yield f"{line_front(path, number, found.start + 1, offset, ":", look)}{body(line, true, query, opts, look)}" }
      } else {
        yield f"{line_front(path, number, if spans.is_empty() { null } else { spans[0].start + 1 }, offset, ":", look)}{body(line, true, query, opts, look)}"
      }
      last = number
      let next = if index + 1 < numbers.len() { numbers[index + 1] } else { lines.len() + 1 }
      let reach = if opts.passthru or number + look.after >= next { next - 1 } else { number + look.after }
      for near in range(number + 1, reach + 1) { yield f"{line_front(path, near, null, offset_of(starts, near), "-", look)}{body(lines[near - 1], false, query, opts, look)}"; last = near }
    }
    if opts.passthru { for near in range(last + 1, lines.len() + 1) { yield f"{line_front(path, near, null, offset_of(starts, near), "-", look)}{body(lines[near - 1], false, query, opts, look)}" } }
  }
  [f"{row}\n" for row in rows].join("")
}

proc options_of(argv: List[Str]) [process, env, error, io] -> RgOptions {
  cli.applet(argv, {
    gnu: {status: 2},
    patterns: {form: "-e --regexp PATTERN", repeated: true},
    pattern_files: {form: "-f --file FILE", repeated: true},
    ignore_case: {form: "-i --ignore-case", default: false},
    smart_case: {form: "-S --smart-case", default: false},
    case_sensitive: {form: "-s --case-sensitive", default: false},
    fixed: {form: "-F --fixed-strings", default: false},
    word: {form: "-w --word-regexp", default: false},
    line_match: {form: "-x --line-regexp", default: false},
    invert: {form: "-v --invert-match", default: false},
    max_count: {form: "-m --max-count N", kind: "Int", default: -1},
    multiline: {form: "-U --multiline", default: false},
    as_text: {form: "-a --text", default: false},
    globs: {form: "-g --glob GLOB", repeated: true},
    iglobs: {form: "--iglob GLOB", repeated: true},
    types: {form: "-t --type TYPE", repeated: true},
    types_not: {form: "-T --type-not TYPE", repeated: true},
    type_list: {form: "--type-list", default: false},
    hidden: {form: "-. --hidden", default: false},
    no_ignore: {form: "--no-ignore", default: false},
    unrestricted: {form: "-u --unrestricted", default: false},
    max_depth: {form: "-d --max-depth N", kind: "Int", default: -1},
    follow: {form: "-L --follow", default: false},
    sort: {form: "--sort KEY", default: ""},
    sortr: {form: "--sortr KEY", default: ""},
    line_numbers: {form: "-n --line-number", default: false},
    no_line_numbers: {form: "-N --no-line-number", default: false},
    with_filename: {form: "-H --with-filename", default: false},
    no_filename: {form: "-I --no-filename", default: false},
    short_h: {form: "-h", default: false},
    heading: {form: "--heading", default: false},
    no_heading: {form: "--no-heading", default: false},
    after: {form: "-A --after-context N", kind: "Int", default: -1},
    before: {form: "-B --before-context N", kind: "Int", default: -1},
    context: {form: "-C --context N", kind: "Int", default: 0},
    only_matching: {form: "-o --only-matching", default: false},
    replacement: {form: "-r --replace TEXT"},
    count: {form: "-c --count", default: false},
    count_matches: {form: "--count-matches", default: false},
    include_zero: {form: "--include-zero", default: false},
    list_files: {form: "-l --files-with-matches", default: false},
    list_others: {form: "--files-without-match", default: false},
    files: {form: "--files", default: false},
    null_names: {form: "-0 --null", default: false},
    quiet: {form: "-q --quiet", default: false},
    byte_offset: {form: "-b --byte-offset", default: false},
    column: {form: "--column", default: false},
    no_column: {form: "--no-column", default: false},
    vimgrep: {form: "--vimgrep", default: false},
    passthru: {form: "--passthru", default: false},
    max_columns: {form: "-M --max-columns N", kind: "Int", default: 0},
    trim: {form: "--trim", default: false},
    pretty: {form: "-p --pretty", default: false},
    color: {form: "--color WHEN", default: "auto"},
    no_messages: {form: "--no-messages", default: false},
    help: {form: "--help", default: false, stop: true},
    operands: {form: "...ARG"},
  })?
}

# Writes TEXT, and ends without a word when nobody reads it any more.
proc put(text: Str) [io, error] {
  let written = io.write_stdout(text)
  let outcome = if written is Ok(_) { io.flush_stdout() } else { written }
  if let Err(failure) = outcome {
    if failure.errno == 32 { exit 141 }
    fail failure.message
  }
}

type Searched = {matched: Bool, printed: Bool}

# Searches standard input part by part, and stops reading once the answer is known.
proc search_stream(name: Str, query: Query, opts: RgOptions, look: Look, names: Bool, spaced: Bool) [fs, error, io] -> Searched {
  let label = painted(name, "\x1b[35m", look)
  let name_end = if opts.null_names { "\0" } else { "\n" }
  let only_counts = opts.count or opts.count_matches
  let one_is_enough = opts.quiet or opts.list_files or opts.list_others
  var feed = tio.open_feed(b"-")?
  var view = look
  var left = opts.max_count
  var total = 0
  var some = false
  var printed = spaced
  var ended = left == 0
  while ! ended {
    let step = tio.next_records(feed)?
    feed = step.feed
    ended = step.ended
    let zero = if opts.as_text { null } else { step.data.find(b"\0") }
    let text = step.data.utf8() ?? step.data.decode_lossy()
    let hits = hits_in(text, query, {...opts, max_count: if one_is_enough { 1 } else { left }})
    if ! hits.numbers.is_empty() {
      some = true
      break when one_is_enough
      if left > 0 { left -= hits.numbers.len(); ended = true when left <= 0 }
      if only_counts {
        if opts.count_matches and ! opts.invert {
          for number in hits.numbers { total += spans_in(query, hits.lines[number - 1]).len() }
        } else {
          total += hits.numbers.len()
        }
      } else if let position = zero {
        put(f"{if names { f"{label}: " } else { "" }}binary file matches (found \"\\0\" byte around offset {position + view.bytes_above})\n")
        break
      } else {
        if look.heading and ! printed { put(f"{label}\n") }
        put(report(name, hits, query, opts, view))
        printed = true
      }
    }
    view.lines_above += newlines(text)
    view.bytes_above += step.data.len()
  }
  if ! opts.quiet {
    if opts.list_files or opts.list_others {
      put(f"{label}{name_end}") when some != opts.list_others
    } else if only_counts and (total > 0 or opts.include_zero) {
      put(if names { f"{label}{if opts.null_names { "\0" } else { ":" }}{total}\n" } else { f"{total}\n" })
    }
  }
  {matched: some != opts.list_others, printed: printed}
}

proc search_all(argv: List[Str]) [fs, process, env, error, io] {
  let opts = options_of(argv)
  let asks_help = opts.help or (opts.short_h and opts.operands.is_empty() and opts.patterns.is_empty() and ! opts.files)
  if asks_help { put(USAGE); return }
  if opts.type_list {
    for kind in TYPES { print f"{kind.name}: {kind.globs.join(", ")}" }
    return
  }

  # `-uu` is more than `-u`.
  var loose = 0
  for word in argv { break when word == "--"; loose += word.byte_len() - 1 when rx"^-u+$".matches(word); loose += 1 when word == "--unrestricted" }
  if opts.unrestricted and loose == 0 { loose = 1 }
  let given = opts.patterns.extend(collect {
    for name in opts.pattern_files { yield @(if name == "-" { io.stdin_text()? } else { fp"{name}".read_text()? }).lines() }
  })
  let from_operand = given.is_empty() and opts.pattern_files.is_empty() and ! opts.files
  if from_operand and opts.operands.is_empty() { fail "ripgrep requires at least one pattern to execute a search" }
  let patterns = if from_operand { [opts.operands[0]] } else { given }
  let operands = if from_operand { opts.operands[1..] } else { opts.operands }
  let query = query_of(if patterns.is_empty() { ["[^\\s\\S]"] } else { patterns }, opts)?

  let choice = Selection(
    globs: [glob_rule(glob, false)? for glob in opts.globs].extend([glob_rule(glob, true)? for glob in opts.iglobs]),
    types: type_globs(opts.types)?,
    types_not: type_globs(opts.types_not)?,
    hidden: opts.hidden or loose >= 2,
    tracked: ! (opts.no_ignore or loose >= 1),
    max_depth: opts.max_depth,
    follow: opts.follow,
  )

  # Without a path, what a pipe or a file brings is searched, and otherwise the current directory.
  let piped = operands.is_empty() and ! opts.files and "-" not in opts.pattern_files and (if let Ok(info) = fs.stat(p"/dev/stdin", follow_symlinks: true) {
    info.kind in ["fifo", "file", "socket"]
  } else {
    false
  })
  let roots = if ! operands.is_empty() { operands } else if piped { ["-"] } else { [""] }
  var failed = false
  var several = roots.len() > 1
  var targets = []
  for root in roots {
    if root == "-" { targets += [Target(path: null, label: "<stdin>", found: false)]; continue }
    let path = if root == "" { p"." } else { fp"{root}" }
    let info = fs.stat(path, follow_symlinks: true) ?? { |failure|
      eprint f"rg: {root}: {gnu_text(failure)}" unless opts.no_messages
      failed = true
      continue
    }
    if info.kind != "dir" { targets += [Target(path:, label: root, found: false)]; continue }
    several = true
    let front = if root == "" { "" } else if root.ends_with("/") { root } else { f"{root}/" }
    targets += files_below(path, front, "", choice, [])
  }
  let key = if opts.sortr != "" { opts.sortr } else { opts.sort }
  if key not in ["", "none", "path", "modified"] { fail f"'{key}' is not a key to sort by: use path or modified" }
  if key == "modified" {
    let dated = [{target, time: if let path = target.path { fs.stat(path)?.mtime_ns } else { 0 }} for target in targets] |> sort-by .time |> collect()
    targets = [item.target for item in dated]
  }
  if opts.sortr != "" { targets = [targets[targets.len() - 1 - index] for index in range(targets.len())] }

  let terminal = unix.isatty(1)
  if opts.color not in ["never", "auto", "always", "ansi"] { fail f"'{opts.color}' is not a choice for --color: use never, auto or always" }
  let term = env.get("TERM") ?? ""
  let colored = opts.color in ["always", "ansi"] or (opts.color == "auto" and (opts.pretty or (terminal and term != "" and term != "dumb" and (env.get("NO_COLOR") ?? "") == "")))
  let names = ! opts.no_filename and ! opts.short_h and (opts.with_filename or opts.vimgrep or several)
  let around = if opts.context > 0 { opts.context } else { 0 }
  let look = Look(
    color: colored,
    heading: names and ! opts.vimgrep and ! opts.no_heading and (opts.heading or opts.pretty or terminal),
    numbers: ! opts.no_line_numbers and (opts.line_numbers or opts.vimgrep or opts.column or opts.pretty or (terminal and ! piped)),
    column: (opts.column or opts.vimgrep) and ! opts.no_column,
    names:,
    before: if opts.before >= 0 { opts.before } else { around },
    after: if opts.after >= 0 { opts.after } else { around },
    contexts: opts.before > 0 or opts.after > 0 or around > 0,
    lines_above: 0,
    bytes_above: 0,
  )
  let name_end = if opts.null_names { "\0" } else { "\n" }

  if opts.files {
    for target in targets {
      return when opts.quiet
      put(f"{painted(target.label, "\x1b[35m", look)}{name_end}")
    }
    if failed { exit 2 }
    if targets.is_empty() { exit 1 }
    return
  }

  let only_names = opts.list_files or opts.list_others
  let only_counts = opts.count or opts.count_matches
  # What a pipe brings is searched as it comes, if each line can be looked at by itself.
  let by_line = ! opts.multiline and ! opts.passthru and ! look.contexts
  var matched = false
  var printed = false
  for target in targets {
    if target.path == null and by_line {
      let done = search_stream(target.label, query, opts, look, names, printed)
      matched = true when done.matched
      printed = true when done.printed
      return when opts.quiet and matched
      continue
    }
    let source = if let path = target.path { path.read_bytes() } else { io.stdin_bytes() }
    let raw = source ?? { |failure|
      eprint f"rg: {target.label}: {gnu_text(failure)}" unless opts.no_messages
      failed = true
      continue
    }
    let zero = if opts.as_text { null } else { raw.find(b"\0") }
    # A directory holds many binary files that nobody means; one that was named is searched.
    continue when zero != null and target.found and loose < 3
    let text = raw.utf8() ?? raw.decode_lossy()
    let hits = hits_in(text, query, if only_names or opts.quiet { {...opts, max_count: if opts.max_count == 0 { 0 } else { 1 }} } else { opts })
    let some = ! hits.numbers.is_empty()
    matched = true when some != opts.list_others
    let label = painted(target.label, "\x1b[35m", look)
    if opts.quiet {
      return when matched
    } else if only_names {
      put(f"{label}{name_end}") when some != opts.list_others
    } else if only_counts {
      var total = hits.numbers.len()
      if opts.multiline and ! opts.invert {
        total = spans_in(query, text).len()
      } else if opts.count_matches and ! opts.invert {
        total = 0
        for number in hits.numbers { total += spans_in(query, hits.lines[number - 1]).len() }
      }
      if total > 0 or opts.include_zero { put(if names { f"{label}{if opts.null_names { "\0" } else { ":" }}{total}\n" } else { f"{total}\n" }) }
    } else if let position = zero {
      if some { put(f"{if names { f"{label}: " } else { "" }}binary file matches (found \"\\0\" byte around offset {position})\n") }
    } else if some or opts.passthru {
      let block = report(target.label, hits, query, opts, look)
      let gap = if ! printed { "" } else if look.heading { "\n" } else if look.contexts { "--\n" } else { "" }
      put(f"{gap}{if look.heading { f"{label}\n" } else { "" }}{block}")
      printed = true
    }
  }
  if failed { exit 2 }
  if ! matched { exit 1 }
}

# What the system says went wrong, without the name of the call that failed.
pure gnu_text(failure: Error) -> Str { failure.message.split(": ")[-1] }

proc main(...argv: List[Str]) [fs, process, env, error, io] {
  if let Err(failure) = search_all(argv) {
    eprint f"rg: {failure.message}"
    exit 2
  }
}
