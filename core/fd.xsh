#!/bin/xsh
error AppletError = Usage : Usage

type FdOptions = {
  prune: Bool,
  case_sensitive: Bool,
  hidden: Bool,
  no_ignore: Bool,
  glob: Bool,
  ignore_case: Bool,
  absolute: Bool,
  print0: Bool,
  max_depth: Int,
  kind: Str,
  ext: Str,
  excludes: List[Str],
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

proc emit(prefix: Path?, relative: Path, directory: Bool, nul: Bool) [io, error] {
  let pathname = if prefix == null { relative } else { prefix / relative }
  let suffix = if directory { b"/" } else { b"" }
  let delimiter = if nul { b"\0" } else { b"\n" }
  io.write_stdout_bytes(bytes.concat([pathname.bytes(), suffix, delimiter]))
}

proc main(...argv: List[Str]) [fs, error, io] {
  let opts: FdOptions = cli.applet(
    argv,
    {
      prune: {form: "--prune", default: false},
      case_sensitive: {form: "-s --case-sensitive", default: false},
      hidden: {
        form: "-H --hidden",
        default: false,
      },
      no_ignore: {
        form: "-I --no-ignore",
        default: false,
      },
      glob: {
        form: "-g --glob",
        default: false,
      },
      ignore_case: {
        form: "-i --ignore-case",
        default: false,
      },
      absolute: {
        form: "-a --absolute-path",
        default: false,
      },
      print0: {
        form: "-0 --print0",
        default: false,
      },
      max_depth: {
        form: "-d --max-depth N",
        kind: "Int",
        default: 0,
      },
      kind: {
        form: "-t --type TYPE",
        default: "",
      },
      ext: {
        form: "-e --extension EXT",
        default: "",
      },
      excludes: {
        form: "-E --exclude PATTERN",
        repeated: true,
      },
      color: {
        form: "--color WHEN",
        default: "",
      },
      operands: {
        form: "...ARG",
      },
    },
  )?
  let operands = opts.operands
  let pattern = operands.get(0) ?? ""
  let {kind, ext, excludes, ..} = opts
  var roots = []

  if operands.len() > 1 {
    for operand in operands |> drop(1) {
      roots += [fp"{operand}"]
    }
  }

  if roots.is_empty() {
    roots = [p"."]
  }

  let fold = opts.ignore_case or (!opts.case_sensitive and pattern.lower() == pattern)
  let match_pattern = if fold { pattern.lower() } else { pattern }
  let extension = ext.lower()
  let re = if opts.glob or pattern == "" { rx".*" } else { regex.compile(if fold { "(?i)" + pattern } else { pattern })? }

  for root in roots {
    let base = path.absolute(root)?
    let prefix = if opts.absolute { base } else if operands.len() > 1 { root } else { null }
    if opts.prune {
      if !opts.no_ignore or !opts.hidden or kind != "" or ext != "" or !excludes.is_empty() or opts.max_depth != 0
        or (pattern != "" and (!opts.glob or (fold and pattern.upper() != pattern.lower()))) {
        return Err(AppletError.Usage("fd: --prune currently supports -H -I with no pattern or a case-sensitive glob, without filters"))
      }
      let names = [if pattern == "" { "*" } else { pattern }]
      for entry in fs.discover(base, names, one_file_system: false)? {
        # fd skips inaccessible child directories unless --show-errors is requested.
        continue when entry.error != null
        emit(prefix, entry.path.relative_to(base), entry.kind == "dir", opts.print0)
      }
      continue
    }
    for entry in fs.walk(base, gitignore: !opts.no_ignore, hidden: opts.hidden, stat: false)? |> sort-by .path {
      let rel = entry.path.relative_to(base)
      continue when rel == p"."
      continue when opts.max_depth > 0 and rel.bytes().split(b"/").len() > opts.max_depth
      continue when (kind == "f" or kind == "file") and entry.kind != "file"
      continue when (kind == "d" or kind == "dir" or kind == "directory") and entry.kind != "dir"
      continue when (kind == "l" or kind == "symlink") and entry.kind != "symlink"
      continue when (kind == "x" or kind == "executable") and (entry.kind != "file" or ! entry.path.executable())
      continue when extension != "" and entry.ext.lower() != extension
      let name = entry.path.name()
      continue when excludes |> any glob_match(., name)
      continue when opts.glob and ! glob_match(match_pattern, if fold { name.lower() } else { name })
      continue when ! opts.glob and ! re.matches(name)
      emit(prefix, rel, entry.kind == "dir", opts.print0)
    }
  }
}
