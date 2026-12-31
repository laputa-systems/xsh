#!/bin/xsh
use core.lib.find_match as match_name
use stdlib.search

type RgOptions = {
  ignore_case: Bool,
  smart_case: Bool,
  case_sensitive: Bool,
  fixed: Bool,
  word: Bool,
  line_match: Bool,
  invert: Bool,
  line_numbers: Bool,
  column: Bool,
  no_line_number: Bool,
  with_filename: Bool,
  no_filename: Bool,
  list_files: Bool,
  files: Bool,
  type_add: Str,
  file_type: Str,
  count: Bool,
  quiet: Bool,
  hidden: Bool,
  no_ignore: Bool,
  globs: List[Str],
  color: Str,
  pattern_option: List[Str],
  text: Bool,
  no_config: Bool,
  null_output: Bool,
  encoding: Str,
  operands: List[Str],
}

pure selected_name(globs: List[Str], name: Bytes, ancestor: Bool) -> Bool {
  var selected = true
  var matched = false
  for glob in globs {
    let exclude = glob.starts_with("!")
    let pattern = if exclude { glob.byte_slice(1) } else { glob }
    if match_name.glob_bytes(bytes.from_text(pattern), name) {
      matched = true
      selected = !exclude
    } else if !ancestor and !matched and !exclude { selected = false }
  }
  selected
}

pure selected_by_glob(globs: List[Str], relative: Path, type_glob: Bytes?) -> Bool {
  if type_glob != null and !match_name.glob_bytes(type_glob, match_name.basename(relative.bytes())) { return false }
  return true when globs.is_empty()
  let parts = relative.bytes().split(b"/")
  for index in range(parts.len()) {
    return false unless selected_name(globs, parts[index], ancestor: index + 1 < parts.len())
  }
  true
}

stream stdin_chunks() [io, error] -> Stream[Bytes] {
  loop {
    let chunk = io.stdin_read(65536)?
    return when chunk.is_empty()
    yield chunk
  }
}

stream file_chunks(file_path: Path) [fs, error] -> Stream[Bytes] {
  let resolved = file_path.resolve()?
  let root = fs.open_root(resolved.parent())?
  let name = resolved.strip_prefix(resolved.parent())?
  yield @root.read_chunks(name)?
}

proc search_file(input: Input, matcher: search.Matcher, show_file: Bool, options: RgOptions, highlight: Bool) [fs, error, io] -> Result[Bool] {
  let file_path = input.path
  let name = if let file = file_path { file.bytes() } else { b"<stdin>" }
  let separator = if options.null_output { b"\0" } else { b":" }
  let chunks = if let file = file_path { file_chunks(file) } else { stdin_chunks() }
  var count_matches = 0
  for item in search.matches(chunks, matcher, text: true, invert: options.invert, first_only: !highlight) {
    break when ! options.text and input.discovered and item.first_nul != null
    count_matches += 1
    return true when options.quiet
    if options.list_files {
      io.write_stdout_bytes(bytes.concat([name, if options.null_output { b"\0" } else { b"\n" }]))
      return true
    }
    if !options.count {
      if !options.text and item.first_nul != null {
        if show_file { io.write_stdout_bytes(bytes.concat([name, b": "])) }
        io.write_stdout(f"binary file matches (found \"\\0\" byte around offset {item.first_nul})\n")
        return true
      }
      if show_file { io.write_stdout_bytes(bytes.concat([name, separator])) }
      if (options.line_numbers or options.column) and !options.no_line_number { io.write_stdout(f"{item.line_number}:") }
      if options.column and !item.spans.is_empty() { io.write_stdout(f"{item.spans[0].start + 1}:") }
      if highlight and !options.invert {
        var last = 0
        for span in item.spans {
          io.write_stdout_bytes(item.line[last..span.start])
          io.write_stdout_bytes(b"\x1b[1;31m")
          io.write_stdout_bytes(item.line[span.start..span.end])
          io.write_stdout_bytes(b"\x1b[0m")
          last = span.end
        }
        io.write_stdout_bytes(item.line[last..])
      } else {
        io.write_stdout_bytes(item.line)
      }
      if !item.line.ends_with(b"\n") { io.write_stdout("\n") }
    }
  }
  if options.count and count_matches > 0 {
    if show_file { io.write_stdout_bytes(bytes.concat([name, separator])) }
    print $count_matches
  }
  count_matches > 0
}

proc main(...argv: List[Str]) [fs, error, io] {
  let opts: RgOptions = cli.applet(argv, {
    ignore_case: {form: "-i --ignore-case", default: false, conflicts: ["smart_case", "case_sensitive"]},
    smart_case: {form: "-S --smart-case", default: false, conflicts: ["ignore_case", "case_sensitive"]},
    case_sensitive: {form: "-s --case-sensitive", default: false, conflicts: ["ignore_case", "smart_case"]},
    fixed: {form: "-F --fixed-strings", default: false},
    word: {form: "-w --word-regexp", default: false},
    line_match: {form: "-x --line-regexp", default: false},
    invert: {form: "-v --invert-match", default: false},
    line_numbers: {form: "-n --line-number", default: false},
    column: {form: "--column", default: false},
    no_line_number: {form: "--no-line-number", default: false},
    with_filename: {form: "-H --with-filename", default: false},
    no_filename: {form: "-h -I --no-filename", default: false},
    list_files: {form: "-l --files-with-matches", default: false},
    files: {form: "--files", default: false},
    type_add: {form: "--type-add DEFINITION", default: ""},
    file_type: {form: "-t --type TYPE", default: ""},
    count: {form: "-c --count", default: false},
    quiet: {form: "-q --quiet", default: false},
    hidden: {form: "--hidden", default: false},
    no_ignore: {form: "--no-ignore", default: false},
    globs: {form: "-g --glob GLOB", repeated: true},
    color: {form: "--color WHEN", default: "auto", choices: ["auto", "never", "always"]},
    pattern_option: {form: "-e --regexp PATTERN", repeated: true},
    text: {form: "-a --text", default: false},
    no_config: {form: "--no-config", default: false},
    null_output: {form: "-0 --null", default: false},
    encoding: {form: "--encoding ENCODING", default: "none", choices: ["none"]},
    operands: {form: "...ARG"},
  })?
  let highlight = opts.color == "always"
  match execute(opts, highlight) {
    Ok(found) => { guard found else { exit 1 } }
    Err(failure) => { eprint f"rg: {failure.message}"; exit 2 }
  }
}

proc execute(opts: RgOptions, highlight: Bool) [fs, error, io] -> Result[Bool] {
  let has_patterns = !opts.pattern_option.is_empty()
  if !opts.files and !has_patterns and opts.operands.is_empty() { fail "missing pattern" }
  var type_glob = null
  if opts.type_add != "" or opts.file_type != "" {
    let parts = opts.type_add.split(":")
    if opts.file_type == "" or parts.len() != 2 or parts[0] != opts.file_type or parts[1] == "" or "/" in parts[1] {
      fail "expected --type-add NAME:GLOB and --type NAME with a basename glob"
    }
    type_glob = bytes.from_text(parts[1])
  }
  if opts.globs |> any "/" in . { fail "only basename globs are supported" }
  let path_args = if opts.files or has_patterns { opts.operands } else { opts.operands |> drop(1) }
  var paths = path_args
  if paths.is_empty() { paths = if opts.files or unix.isatty(0) { ["."] } else { ["-"] } }
  let files = inputs(paths, path_args.is_empty(), opts, type_glob)
  if opts.files {
    var found = false
    for file in files {
      if let path = file.path {
        found = true
        io.write_stdout_bytes(bytes.concat([path.bytes(), if opts.null_output { b"\0" } else { b"\n" }]))
      }
    }
    return found
  }
  let patterns = if has_patterns { opts.pattern_option } else { [opts.operands[0]] }
  let insensitive = if opts.smart_case { search.smart_fold(patterns, fixed: opts.fixed)? } else { opts.ignore_case }
  let matcher = search.compile(patterns, fixed: opts.fixed, insensitive:, word: opts.word, whole: opts.line_match)?
  var any_match = false
  for file in files {
    let show_file = !opts.no_filename and (opts.with_filename or paths.len() > 1 or file.discovered)
    if search_file(file, matcher, show_file, opts, highlight) {
      any_match = true
      return true when opts.quiet
    }
  }
  any_match
}

type Input = {path: Path?, discovered: Bool}

proc directory(file: Path) [fs, error] -> Result[Bool] {
  match file.metadata()?.kind {
    "dir" => true
    "file" => false
    else => { fail "only regular files and stdin are supported" }
  }
}

stream inputs(paths: List[Str], implicit_root: Bool, opts: RgOptions, type_glob: Bytes?) [fs, error] -> Stream[Input] {
  for target in paths {
    if target == "-" and !opts.files {
      yield Input(null, false)
      continue
    }
    let file = fp"{target}"
    if directory(file) {
      let base = path.absolute(file)?
      for entry in fs.walk(base, gitignore: !opts.no_ignore, hidden: opts.hidden, stat: false, ignore_names: [".rgignore"])? {
        continue when entry.kind != "file"
        let relative = entry.path.relative_to(base)
        continue when !selected_by_glob(opts.globs, relative, type_glob)
        yield Input(if implicit_root { relative } else { file / relative }, true)
      }
    } else {
      yield Input(file, false)
    }
  }
}
