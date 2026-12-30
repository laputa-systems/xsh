#!/bin/xsh
use stdlib.search

type RgOptions = {
  ignore_case: Bool,
  fixed: Bool,
  word: Bool,
  line_match: Bool,
  invert: Bool,
  line_numbers: Bool,
  no_line_number: Bool,
  with_filename: Bool,
  no_filename: Bool,
  list_files: Bool,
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

pure glob_match(pattern: Str, text: Str) -> Bool {
  return true when pattern == "*"
  let parts = pattern.split("*")
  return text == pattern when parts.len() == 1
  return parts[1] in text when pattern.starts_with("*") and pattern.ends_with("*")
  return text.ends_with(parts[1]) when pattern.starts_with("*")
  return text.starts_with(parts[0]) when pattern.ends_with("*")
  text.starts_with(parts[0]) and text.ends_with(parts[1])
}

pure selected_by_glob_at(globs: List[Str], text: Str, index: Int, selected: Bool) -> Bool {
  return selected when index >= globs.len()
  let glob = globs[index]
  return false when glob.starts_with("!") and glob_match(glob.replace("!", with: ""), text)
  let next_selected = selected or (!glob.starts_with("!") and glob_match(glob, text))
  selected_by_glob_at(globs, text, index + 1, next_selected)
}

pure selected_by_glob(globs: List[Str], file_path: Path) -> Bool {
  return true when globs.is_empty()
  selected_by_glob_at(globs, file_path.display(), 0, false)
}

stream stdin_chunks() [io, error] -> Stream[Bytes] {
  loop {
    let chunk = io.stdin_read(65536)?
    if chunk.is_empty() { return }
    yield chunk
  }
}

stream file_chunks(file_path: Path) [fs, error] -> Stream[Bytes] {
  let resolved = file_path.resolve()?
  let root = fs.open_root(resolved.parent())?
  let name = resolved.strip_prefix(resolved.parent())?
  yield @root.read_chunks(name)?
}

proc search_file(file_path: Path?, matcher: search.Matcher, show_file: Bool, options: RgOptions) [fs, error, io] -> Result[Bool] {
  let name = if let file = file_path { file.display() } else { "<stdin>" }
  let chunks = if let file = file_path { file_chunks(file) } else { stdin_chunks() }
  var count_matches = 0
  for item in search.matches(chunks, matcher, text: true, invert: options.invert, first_only: options.color != "always") {
    count_matches += 1
    return true when options.quiet
    if options.list_files {
      let raw = if let file = file_path { file.bytes() } else { bytes.from_text(name) }
      io.write_stdout_bytes(bytes.concat([raw, if options.null_output { b"\0" } else { b"\n" }]))?
      return true
    }
    if !options.count {
      if show_file { io.write_stdout(f"{name}:")? }
      if options.line_numbers and !options.no_line_number { io.write_stdout(f"{item.line_number}:")? }
      if options.color == "always" and !options.invert {
        var last = 0
        for span in item.spans {
          io.write_stdout_bytes(item.line[last..span.start])?
          io.write_stdout_bytes(b"\x1b[1;31m")?
          io.write_stdout_bytes(item.line[span.start..span.end])?
          io.write_stdout_bytes(b"\x1b[0m")?
          last = span.end
        }
        io.write_stdout_bytes(item.line[last..])?
      } else {
        io.write_stdout_bytes(item.line)?
      }
      if !item.line.ends_with(b"\n") { io.write_stdout("\n")? }
    }
  }
  if options.count and (count_matches > 0 or show_file) {
    if show_file { print f"{name}:{count_matches}" } else { print $count_matches }
  }
  count_matches > 0
}

proc main(...argv: List[Str]) [fs, error, io] {
  let opts: RgOptions = cli.applet(argv, {
    ignore_case: {form: "-i --ignore-case", default: false},
    fixed: {form: "-F --fixed-strings", default: false},
    word: {form: "-w --word-regexp", default: false},
    line_match: {form: "-x --line-regexp", default: false},
    invert: {form: "-v --invert-match", default: false},
    line_numbers: {form: "-n --line-number", default: false},
    no_line_number: {form: "--no-line-number", default: false},
    with_filename: {form: "-H --with-filename", default: false},
    no_filename: {form: "-h -I --no-filename", default: false},
    list_files: {form: "-l --files-with-matches", default: false},
    count: {form: "-c --count", default: false},
    quiet: {form: "-q --quiet", default: false},
    hidden: {form: "--hidden", default: false},
    no_ignore: {form: "--no-ignore", default: false},
    globs: {form: "-g --glob GLOB", repeated: true},
    color: {form: "--color WHEN", default: "auto"},
    pattern_option: {form: "-e --regexp PATTERN", repeated: true},
    text: {form: "-a --text", default: false},
    no_config: {form: "--no-config", default: false},
    null_output: {form: "-0 --null", default: false},
    encoding: {form: "--encoding ENCODING", default: "none"},
    operands: {form: "...ARG"},
  })?
  let has_patterns = !opts.pattern_option.is_empty()
  if !has_patterns and opts.operands.is_empty() { eprint "rg: missing pattern"; exit 2 }
  if opts.color not in ["never", "auto", "always"] { eprint "rg: unsupported color mode"; exit 2 }
  if opts.encoding != "none" { eprint "rg: only --encoding none is supported"; exit 2 }
  let patterns = if has_patterns { opts.pattern_option } else { [opts.operands[0]] }
  let path_args = if has_patterns { opts.operands } else { opts.operands |> drop(1) }
  let compiled = search.compile(patterns, fixed: opts.fixed, insensitive: opts.ignore_case, word: opts.word, whole: opts.line_match)
  let matcher = match compiled {
    Ok(value) => value
    Err(failure) => { eprint f"rg: {failure.message}"; exit 2 }
  }
  var paths = path_args
  if paths.is_empty() { paths = if unix.isatty(0) { ["."] } else { ["-"] } }
  let files: List[Path?] = collect {
    for target in paths {
      if target == "-" {
        yield null
      } else {
        let file = Path(target)
        let meta = match file.metadata() {
          Ok(value) => value
          Err(failure) => { eprint f"rg: {failure.message}"; exit 2 }
        }
        if meta.kind == "dir" {
          for entry in fs.walk(file, gitignore: !opts.no_ignore)? |> sort-by .path {
            continue when entry.kind != "file"
            continue when !opts.hidden and entry.path.name().starts_with(".")
            continue when !selected_by_glob(opts.globs, entry.path)
            yield entry.path
          }
        } else if meta.kind == "file" {
          yield file
        } else {
          eprint "rg: only regular files and stdin are supported"
          exit 2
        }
      }
    }
  }
  let show_file = if opts.no_filename { false } else if opts.with_filename { true } else { files.len() > 1 }
  var any_match = false
  for file in files {
    let outcome = match search_file(file, matcher, show_file, opts) {
      Ok(value) => value
      Err(failure) => { eprint f"rg: {failure.message}"; exit 2 }
    }
    if outcome {
      any_match = true
      return when opts.quiet
    }
  }
  if !any_match { exit 1 }
}
