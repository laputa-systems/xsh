##! Observes the Git checkout that a gate selects and runs against.
##!
##! With no argument, prints a SHA-256 digest of the working tree: Git status,
##! the index entries, their persistent flags, whether an index exists, and the
##! content of every tracked or untracked file that Git does not ignore,
##! including symlinks, the directories they link to and submodules. It exits 2
##! when the source changes during the observation or cannot be observed
##! completely. `--changed`, `--common-dir`, `--commit` and `--tree` print what
##! the matching Git query prints. Git runs without inherited `GIT_*` variables,
##! replace refs, optional locks or user excludes.
##!
##! Keep this module free of imports: fixture repositories copy this one file.

## Source inspection found a state that it cannot observe completely.
export error SourceError = Failed

# Index entry flags that Git stores in the index file: name length, stage,
# extended, assume-valid, intent-to-add and skip-worktree. Other bits are kept
# only in memory, such as the "up to date" bit that `git status` refreshes.
const index_persistent_flags = 1610678271 # 0x6000FFFF
# Index entry flags that the digest cannot represent.
const index_unsupported_flags = 2147483648 # 0x80000000
# The metadata lines that `ls-files --debug -z` prints after each NUL-terminated
# name, then the next name.
const index_debug_record = rx"^  ctime: [^\n]*\n  mtime: [^\n]*\n  dev: [^\n]*\n  uid: [^\n]*\n  size: [^\n]*\tflags: ([0-9a-fA-F]+)\n((?s:.*))$"
# An empty, `.` or `..` component in NUL-separated paths, or an absolute path.
const unsafe_component = rx"(^|\x00|/)(\.|\.\.)?(/|\x00|$)"

type Fingerprint = {kind: Str, dev: Int, ino: Int, mode: Int, size: Int, mtime_ns: Int, ctime_ns: Int}

# Runs Git in `root` without the caller's `GIT_*` environment, replace refs,
# optional locks or user excludes, and returns its standard output.
proc git(root: Path, args: List[Str]) [process, env, error] -> Result[Bytes, Error] {
  # XSH cannot unset a variable for one child, so env(1) removes each one.
  let unset = collect {
    for entry in env.entries() {
      if entry.name.starts_with(b"GIT_") {
        yield "-u"
        yield entry.name as Str
      }
    }
  }
  let safe = f"safe.directory={root}"
  let result = run.capture --bytes env @unset GIT_OPTIONAL_LOCKS=0 GIT_NO_REPLACE_OBJECTS=1 git -C $root -c $safe -c \
    core.excludesFile=/dev/null @args
  let code = result.status.shell_code()?
  if code != 0 {
    let message = result.stderr.utf8() ?? "Git wrote a message that is not UTF-8"
    return Err(
      SourceError.Failed(f"git {args.join(" ")} exited with status {code}: {message.trim().replace("\n", with: "; ")}"),
    )
  }

  result.stdout
}

# Splits NUL-terminated Git output into its records.
pure records(data: Bytes) -> Result[List[Bytes], Error] {
  return [] when data.is_empty()
  return Err(SourceError.Failed("Git output is not NUL terminated")) when ! data.ends_with(b"\0")
  data.split(b"\0")[..-1]
}

# Splits NUL-terminated Git output that must be UTF-8 into its records.
pure text_records(data: Bytes) -> Result[List[Str], Error] {
  return [] when data.is_empty()
  return Err(SourceError.Failed("Git output is not NUL terminated")) when ! data.ends_with(b"\0")
  let text = data.utf8() ?? { |_| return Err(SourceError.Failed("Git returned a path that is not UTF-8")) }
  text.split("\0")[..-1]
}

# One length-prefixed field of the digest input.
pure field(value: Bytes) -> Bytes {
  bytes.concat([bytes.pack_be(value.len(), 8) ?? b"", value])
}

proc fingerprint(entry: Path) [fs, error] -> Result[Fingerprint, Error] {
  let info = fs.stat(entry, follow_symlinks: false)?
  {
    kind: info.kind,
    dev: info.dev,
    ino: info.ino,
    mode: info.mode,
    size: info.size,
    mtime_ns: info.mtime_ns,
    ctime_ns: info.ctime_ns,
  }
}

# Git status without the upstream lines, which change when another worktree
# advances the upstream branch.
proc status(root: Path) [process, env, error] -> Result[Bytes, Error] {
  let output = git(root, ["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"])?
  bytes.concat(
    [
      bytes.concat([record, b"\0"])
      for record in records(output)?
      if ! record.starts_with(b"# branch.upstream ") and ! record.starts_with(b"# branch.ab ")
    ],
  )
}

# Reports whether the index file exists, after reading it whole to check that
# it is a stable regular file.
proc index_presence(root: Path) [fs, process, env, error] -> Result[Bytes, Error] {
  let location = git(root, ["rev-parse", "--path-format=absolute", "--git-path", "index"])?
  return Err(SourceError.Failed("Git index path is not terminated")) when ! location.ends_with(b"\n")
  let index = location[..-1] as Path
  let before = fingerprint(index) ?? { |cause|
    return b"\0" when cause.errno == 2
    return Err(cause)
  }
  return Err(SourceError.Failed("Git index is not a regular file")) when before.kind != "file"
  let directory = fs.open_root(index.parent())?
  let opened = directory.read_regular(fp"{index.name()}".require()?, max_bytes: before.size + 1)?
  guard opened.dev == before.dev and opened.ino == before.ino and opened.mode == before.mode and opened.size == before.size
    and fingerprint(index)? == before else {
    return Err(SourceError.Failed("Git index changed during inspection"))
  }
  b"\x01"
}

# The persistent flags of every index entry, which `ls-files --stage` omits.
proc index_flags(root: Path) [process, env, error] -> Result[Str, Error] {
  index_flag_records(git(root, ["ls-files", "--debug", "-z", "--"])?)
}

## Projects `ls-files --debug -z` output to each entry's name and persistent
## flags, in a form where two outputs are equal exactly when those are.
export pure index_flag_records(data: Bytes) -> Result[Str, Error] {
  return "" when data.is_empty()
  let unavailable = SourceError.Failed("Git index flags are unavailable")
  let pieces = data.utf8()?.split("\0")
  var name = pieces[0]
  let projected = collect {
    for piece in pieces[1..] {
      let matched = index_debug_record.captures(piece)
      return Err(unavailable) when name.is_empty() or matched.len() != 3
      let value = f"0x{matched[1]}" as Int
      return Err(SourceError.Failed("unsupported persistent Git index flags")) when value.bit_and(
        index_unsupported_flags,
      ) != 0
      yield f"{name.byte_len()}:{name}{value.bit_and(index_persistent_flags)}\n"
      name = matched[2]
    }
  }
  return Err(SourceError.Failed("Git index path is not terminated")) when ! name.is_empty()
  projected.join("")
}

# Whether `target` is `root` or lies beneath it, comparing whole components.
pure contained(root: Bytes, target: Bytes) -> Bool {
  target == root or target.starts_with(if root.ends_with(b"/") { root } else { bytes.concat([root, b"/"]) })
}

# `target` relative to `root`; `target` must be contained in `root`.
pure relative(root: Bytes, target: Bytes) -> Bytes {
  return b"." when target == root
  let start = if root.ends_with(b"/") { root.len() } else { root.len() + 1 }
  target[start..]
}

# Whether Git listed `name`, which is not a source path unless it is UTF-8.
pure listed(names: Set[Str], name: Bytes) -> Bool {
  if let Ok(text) = name.utf8() {
    text in names
  } else {
    false
  }
}

type Pending = {name: Bytes, resolved_link: Bool}

# Stack entries that visit the components of `value` from first to last.
pure pending_parts(value: Bytes) -> List[Pending] {
  let parts = value.split(b"/")
  [{name: parts[parts.len() - 1 - index], resolved_link: false} for index in range(parts.len())]
}

# Resolves symlinks in an absolute path like Python's non-strict
# `os.path.realpath`: a missing component stays as written, and a symlink loop
# keeps the path of the link that closes it.
proc realpath(location: Path) [fs, error] -> Result[Bytes, Error] {
  if let Ok(resolved) = location.resolve() { return resolved.bytes() }
  var pending = pending_parts(location.bytes())
  var current = b"/"
  var seen: Map[Bytes, Bytes?] = {}
  while ! pending.is_empty() {
    let top = pending[-1]
    pending = pending[..-1]
    if top.resolved_link {
      seen = seen.set(top.name, current)
      continue
    }

    continue when top.name.is_empty() or top.name == b"."
    if top.name == b".." {
      let parts = current.split(b"/")
      current = if parts.len() <= 2 {
        b"/"
      } else {
        bytes.concat([bytes.concat([b"/", part]) for part in parts[1..-1]])
      }
      continue
    }

    let next = if current == b"/" { bytes.concat([b"/", top.name]) } else { bytes.concat([current, b"/", top.name]) }
    let next_path = next as Path
    let link = if let Ok(info) = fs.stat(next_path, follow_symlinks: false) {
      info.kind == "symlink"
    } else {
      false
    }
    if ! link {
      current = next
      continue
    }

    if next in seen {
      current = seen.get(next)? ?? next
      continue
    }

    let target = next_path.readlink()?.bytes()
    current = b"/" when target.starts_with(b"/")
    seen = seen.set(next, null)
    pending += [{name: next, resolved_link: true}]
    pending += pending_parts(target)
  }

  current
}

# Checks that a directory reached through a symlink holds only observed
# entries, and returns each directory below it with its mode for the digest.
proc observe_linked_directory(
  root: Bytes,
  directory: Path,
  source_names: Set[Str],
  gitlinks: Set[Str],
) [fs, error] -> Result[List[Str], Error] {
  let unobserved = SourceError.Failed("unobserved symlink target")
  let before = fingerprint(directory)?
  var observed = [f"directory {relative(root, directory.bytes()).base64()} {before.mode}\n"]
  let children: Set[Bytes] = set.from([entry.path.bytes() for entry in fs.children(directory, stat: false)?])
  let subdirectories: List[Path] = collect {
    for child_bytes in children {
      let child = child_bytes as Path
      let name = relative(root, child_bytes)
      if fs.stat(child, follow_symlinks: false)?.kind == "dir" {
        continue when listed(gitlinks, name)
        return Err(unobserved) when child.name() == ".git"
        yield child
      } else {
        return Err(unobserved) when ! listed(source_names, name)
      }
    }
  }
  return Err(SourceError.Failed("source changed during inspection")) when fingerprint(directory)? != before
  for child in subdirectories {
    observed += observe_linked_directory(root, child, source_names, gitlinks)?
  }

  observed
}

# Observes one symlink that Git lists and returns its digest input.
proc observe_link(
  root: Path,
  source: Path,
  source_names: Set[Str],
  gitlinks: Set[Str],
) [fs, error] -> Result[Str, Error] {
  let root_bytes = root.bytes()
  let target = realpath(source)?
  return Err(SourceError.Failed("source symlink escapes the repository")) when ! contained(root_bytes, target)
  let target_kind = if source.exists() { fs.stat(source, follow_symlinks: true)?.kind } else { null }
  if target_kind == "file" and ! listed(source_names, relative(root_bytes, target)) {
    return Err(SourceError.Failed("unobserved symlink target"))
  }

  var observed = []
  if target_kind == "dir" {
    observed = observe_linked_directory(root_bytes, target as Path, source_names, gitlinks)?
  } else if target_kind != null and target_kind != "file" {
    return Err(SourceError.Failed("unsupported symlink target"))
  }

  let link = source.readlink()?.bytes()
  return Err(SourceError.Failed("source symlink target changed during inspection")) when realpath(source)? != target
  f"{observed.join("")}link {link.base64()} {relative(root_bytes, target).base64()}"
}

## Returns the digest of the checkout at `requested`, which must be the top
## level of a Git worktree.
export proc capture(requested: Path) [fs, process, env, error] -> Result[Str, Error] {
  let root = requested.resolve()?
  let top = git(root, ["rev-parse", "--show-toplevel"])?
  guard top.ends_with(b"\n") and Path.parse_bytes(top[..-1])?.resolve()? == root else {
    return Err(SourceError.Failed("source repository root is unavailable"))
  }
  let state = status(root)?
  let index = git(root, ["ls-files", "--stage", "-z", "--"])?
  # Binding the list first works around XSH-395.
  let gitlink_names: List[Str] = collect {
    for entry in text_records(index)? {
      if entry.starts_with("160000 ") and "\t" in entry { yield entry.split("\t", maxsplit: 1)[1] }
    }
  }
  let gitlinks: Set[Str] = set.from(gitlink_names)
  let index_details = index_flags(root)?
  let presence = index_presence(root)?
  let names = git(root, ["ls-files", "--cached", "--others", "--exclude-standard", "-z", "--"])?
  let source_names: Set[Str] = set.from(text_records(names)?)
  if ! names.is_empty() and unsafe_component.matches(names[..-1] as Str) {
    return Err(SourceError.Failed("Git returned an invalid source path"))
  }

  var contained_ancestors: Set[Path] = set.empty()
  let entries = collect {
    for name in source_names {
      let source = fp"{root}/{name}"
      let ancestor = source.parent()
      if ancestor not in contained_ancestors {
        guard contained(root.bytes(), realpath(ancestor)?) else {
          return Err(SourceError.Failed("source ancestor escapes the repository"))
        }
        contained_ancestors = contained_ancestors.add(ancestor)
      }

      let before = fingerprint(source) ?? { |cause|
        return Err(cause) when cause.errno != 2
        return Err(SourceError.Failed("source submodule is unavailable")) when name in gitlinks
        yield f"{name.byte_len()}:{name} missing\n"
        continue
      }
      let observed = if name in gitlinks {
        return Err(SourceError.Failed("source submodule is not a directory")) when before.kind != "dir"
        let nested = capture(source)?
        f"submodule {nested}"
      } else if before.kind == "symlink" {
        observe_link(root, source, source_names, gitlinks)?
      } else if before.kind == "file" {
        f"file {hash.sha256(source)?.hex()}"
      } else {
        return Err(SourceError.Failed("unsupported source entry"))
      }
      return Err(SourceError.Failed("source changed during inspection")) when fingerprint(source)? != before
      yield f"{name.byte_len()}:{name} {before.mode} {observed}\n"
    }
  }
  guard state == status(root)? and index == git(root, ["ls-files", "--stage", "-z", "--"])?
    and index_details == index_flags(root)? and presence == index_presence(root)?
    and names == git(root, ["ls-files", "--cached", "--others", "--exclude-standard", "-z", "--"])? else {
    return Err(SourceError.Failed("Git state changed during inspection"))
  }
  let header = bytes.concat([field(state), field(index), field(bytes.from_text(index_details)), field(presence)])
  hash.sha256(bytes.concat([header, bytes.from_text(entries.join(""))])).hex()
}

## The paths that differ from HEAD, staged, unstaged or untracked, each
## terminated by NUL. Refuses an index whose entries hide worktree changes.
export proc changed_paths(requested: Path) [fs, process, env, error] -> Result[Bytes, Error] {
  let root = requested.resolve()?
  for entry in records(git(root, ["ls-files", "-v", "-z", "--"])?)? {
    guard entry.len() >= 3 and entry.byte_at(1) == 32 else {
      return Err(SourceError.Failed("Git returned an invalid index entry"))
    }
    let tag = entry.byte_at(0) ?? 0
    var flags = []
    flags += ["assume-unchanged"] when tag >= 97 and tag <= 122
    flags += ["skip-worktree"] when tag == 83 or tag == 115
    if ! flags.is_empty() {
      let shown = entry[2..] as Path
      return Err(SourceError.Failed(f"changed path discovery cannot inspect '{shown}': index has {flags.join(", ")}"))
    }
  }

  bytes.concat(
    [
      git(root, ["diff", "--cached", "--no-renames", "--name-only", "-z", "--"])?,
      git(root, ["diff", "--no-renames", "--name-only", "-z", "--"])?,
      git(root, ["ls-files", "--others", "--exclude-standard", "-z", "--"])?,
    ],
  )
}

## The output of `git rev-parse ARGS` in `requested`, with its final newline.
export proc rev_parse(requested: Path, args: List[Str]) [fs, process, env, error] -> Result[Bytes, Error] {
  git(requested.resolve()?, ["rev-parse", @args])
}

## The absolute Git common directory, which every linked worktree shares.
export proc common_dir(requested: Path) [fs, process, env, error] -> Result[Path, Error] {
  let output = rev_parse(requested, ["--path-format=absolute", "--git-common-dir"])?
  return Err(SourceError.Failed("Git common directory is not terminated")) when ! output.ends_with(b"\n")
  Path.parse_bytes(output[..-1])
}

## The full object ID of `name` (such as `HEAD` or `HEAD^{tree}`), which
## replace refs cannot change.
export proc object_id(requested: Path, name: Str) [fs, process, env, error] -> Result[Str, Error] {
  rev_parse(requested, [name])?.utf8()?.trim()
}

proc inspect(arguments: List[Str]) [fs, process, env, error, io] -> Result[Unit, Error] {
  let here = fs.cwd()?
  if arguments == ["--changed"] {
    io.write_stdout_bytes(changed_paths(here)?)
  } else if arguments == ["--common-dir"] {
    io.write_stdout_bytes(rev_parse(here, ["--path-format=absolute", "--git-common-dir"])?)
  } else if arguments == ["--commit"] {
    io.write_stdout_bytes(rev_parse(here, ["HEAD"])?)
  } else if arguments == ["--tree"] {
    io.write_stdout_bytes(rev_parse(here, ["HEAD^{tree}"])?)
  } else if arguments.is_empty() {
    print (capture(here)?)
  } else {
    return Err(SourceError.Failed("unsupported source inspection mode"))
  }
}

proc main(...arguments: List[Str]) [fs, process, env, error, io] {
  match inspect(arguments) {
    Ok(_) => {}
    Err(cause) => {
      eprint f"source inspection failed: {cause.message}"
      exit 2
    }
  }
}
