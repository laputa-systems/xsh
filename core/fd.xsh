#!/bin/xsh
use core.lib.find_match as match_name

error AppletError = Usage : Usage

enum Selection { AllEntries, Files, Directories, Links, Executables }

type WalkEntry = {path: Path, kind: Str, ext: Str}

pure selection(kind: Str) -> Result[Selection, Error] {
  match kind {
    "" => Ok(AllEntries)
    "f" | "file" => Ok(Files)
    "d" | "dir" | "directory" => Ok(Directories)
    "l" | "symlink" => Ok(Links)
    "x" | "executable" => Ok(Executables)
    else => Err(AppletError.Usage(f"fd: unsupported file type {kind}"))
  }
}

type FdOptions = {
  prune: Bool,
  case_sensitive: Bool,
  hidden: Bool,
  no_ignore: Bool,
  no_ignore_vcs: Bool,
  glob: Bool,
  ignore_case: Bool,
  absolute: Bool,
  print0: Bool,
  max_depth: List[Int],
  threads: List[Int],
  kind: Str,
  ext: Str,
  excludes: List[Str],
  operands: List[Str],
}

proc emit(prefix: Path?, relative: Path, directory: Bool, nul: Bool) [io, error] {
  let pathname = if prefix != null {
    prefix / relative
  } else if nul or relative.bytes().starts_with(b"-") {
    p"." / relative
  } else {
    relative
  }
  let suffix = if directory { b"/" } else { b"" }
  let delimiter = if nul { b"\0" } else { b"\n" }
  io.write_stdout_bytes(bytes.concat([pathname.bytes(), suffix, delimiter]))
}

pure directory_excludes(excludes: List[Str]) -> Result[List[Str], Error] {
  collect {
    for exclude in excludes {
      guard exclude.ends_with("/") else { fail "fd: --no-ignore-vcs exclusions must be directory names ending in /" }
      yield exclude.byte_slice(0, exclude.byte_len() - 1)
    }
  }
}

stream candidates(base: Path, opts: FdOptions) [fs, error] -> Stream[WalkEntry] {
  if opts.no_ignore_vcs and !opts.no_ignore {
    let directories = directory_excludes(opts.excludes)?
    let found = fs.discover(base, ["*"], one_file_system: false, ignore_files: true,
      gitignore: false, hidden: opts.hidden, exclude_dirs: directories, prune: false)?
    for entry in found {
      continue when entry.error != null
      yield WalkEntry(path: entry.path, kind: entry.kind, ext: entry.path.ext_or(""))
    }
  } else {
    for entry in fs.walk(base, gitignore: !opts.no_ignore, hidden: opts.hidden, stat: false)? |> sort-by .path {
      yield WalkEntry(path: entry.path, kind: entry.kind, ext: entry.ext)
    }
  }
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
      no_ignore_vcs: {form: "--no-ignore-vcs", default: false},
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
        repeated: true,
      },
      threads: {form: "-j --threads N", kind: "Int", repeated: true},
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
  let match_pattern = bytes.from_text(if fold { pattern.lower() } else { pattern })
  let excluded = [bytes.from_text(glob) for glob in excludes]
  let extension = ext.lower()
  let expression = if opts.glob or pattern == "" { "" } else if fold { "(?i)" + pattern } else { pattern }
  let selected = selection(kind)?
  # Only a matching directory can prune descendants. Non-directory searches must enter matching parents.
  let prune = opts.prune and (selected == .AllEntries or selected == .Directories)
  let re = if prune or expression == "" { rx".*" } else { regex.compile(expression)? }
  if opts.max_depth.len() > 1 or (opts.max_depth |> any . < 0) {
    return Err(AppletError.Usage("fd: expected one non-negative depth"))
  }
  let depth = opts.max_depth.get(0)
  if !opts.threads.is_empty() and (opts.threads != [1] or prune) {
    return Err(AppletError.Usage("fd: explicit threads require a single-threaded walk (-j 1)"))
  }
  for root in roots {
    let base = path.absolute(root)?
    let prefix = if opts.absolute { base } else if operands.len() > 1 { root } else { null }
    if prune {
      if ext != "" or (opts.glob and fold and pattern.upper() != pattern.lower()) {
        return Err(AppletError.Usage("fd: directory pruning requires a regex or case-sensitive glob without extension filters"))
      }
      let directories = collect {
        for exclude in excludes {
          guard exclude.ends_with("/") else { return Err(AppletError.Usage("fd: --prune exclusions must be directory names ending in /")) }
          yield exclude.byte_slice(0, exclude.byte_len() - 1)
        }
      }
      let names = if expression != "" { [] } else { [if pattern == "" { "*" } else { pattern }] }
      for entry in fs.discover(base, names, one_file_system: false, ignore_files: !opts.no_ignore,
        gitignore: !opts.no_ignore and !opts.no_ignore_vcs, hidden: opts.hidden, exclude_dirs: directories, pattern: expression)? {
        # fd skips inaccessible child directories unless --show-errors is requested.
        continue when entry.error != null
        continue when selected == .Directories and entry.kind != "dir"
        let relative = entry.path.relative_to(base)
        if let Ok(limit) = depth { continue when relative.bytes().split(b"/").len() > limit }
        emit(prefix, relative, entry.kind == "dir", opts.print0)
      }
      continue
    }
    for entry in candidates(base, opts) {
      let rel = entry.path.relative_to(base)
      continue when rel == p"."
      if let Ok(limit) = depth { continue when rel.bytes().split(b"/").len() > limit }
      continue when selected == .Files and entry.kind != "file"
      continue when selected == .Directories and entry.kind != "dir"
      continue when selected == .Links and entry.kind != "symlink"
      continue when selected == .Executables and (entry.kind != "file" or ! entry.path.executable())
      continue when extension != "" and entry.ext.lower() != extension
      let name = match_name.basename(rel.bytes())
      continue when excluded |> any match_name.glob_bytes(., name)
      if opts.glob and pattern != "" {
        let candidate = if fold {
          if let Ok(text) = name.utf8() { bytes.from_text(text.lower()) } else { name }
        } else { name }
        continue unless match_name.glob_bytes(match_pattern, candidate, insensitive: fold)
      }
      continue when !opts.glob and pattern != "" and !re.matches(entry.path.name())
      emit(prefix, rel, entry.kind == "dir", opts.print0)
    }
  }
}
