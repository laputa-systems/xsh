#!/bin/xsh
use lib.gnu

type RmdirOptions = {parents: Bool, ignore_nonempty: Bool, verbose: Bool, help: Bool, version: Bool, targets: List[Str]}

# The kernel can report permission or mount errors before checking emptiness.
# Ignore those only when directory enumeration proves a retained child exists.
proc ignored_nonempty(target: Path, failure: Error) [fs, error] -> Bool {
  let code = gnu.errno(failure)
  return true when code in [17, 39, 66]
  return false unless code in [1, 13, 16, 30]
  if let Ok(children) = fs.children(target, stat: false, ordered: false) {
    for _ in children { return true }
  }
  false
}

# A trailing slash asks the kernel for a directory, so ENOTDIR can hide
# a symbolic link. Explain that the link was left untouched.
proc removal_reason(target: Path, failure: Error) [fs, error] -> Str {
  let name = target.bytes()
  if gnu.errno(failure) == 20 and name.ends_with(b"/") {
    var end = name.len()
    while end > 0 and name.byte_at(end - 1) == 47 { end -= 1 }
    let trimmed = name[..end] as Path
    if let Ok(meta) = fs.stat(trimmed) {
      if meta.kind == "symlink" {
        if let Ok(referent) = fs.stat(trimmed, follow_symlinks: true) {
          return "Symbolic link not followed" when referent.kind == "dir"
        } else {
          return "Symbolic link not followed"
        }
      }
    }
  }
  gnu.strerror(failure)
}

proc trailing_symlink_reason(name: Bytes) [fs, error] -> Str? {
  var end = name.len()
  return null when end == 0 or name.byte_at(end - 1) != 47
  while end > 0 and name.byte_at(end - 1) == 47 { end -= 1 }
  return null when end == 0
  let target = name[..end] as Path
  if let Ok(meta) = fs.stat(target) {
    if meta.kind == "symlink" {
      match fs.stat(target, follow_symlinks: true) {
        Ok(referent) => return "Symbolic link not followed" when referent.kind == "dir"
        Err(failure) => { return gnu.strerror(failure) }
      }
    }
  }
  null
}

# The next operand of the -p walk, computed on the operand text as GNU does
# rather than with Path.parent(): trailing slashes are dropped, then the last
# component and the slashes before it are cut. A name with no slash left ends
# the walk, so "dir/" removes only "dir" and never "." or "".
pure parent_operand(name: Bytes) -> Bytes? {
  var end = name.len()
  while end > 0 and name.byte_at(end - 1) == 47 { end -= 1 }
  var at = end
  while at > 0 and name.byte_at(at - 1) != 47 { at -= 1 }
  return null when at == 0
  var slash = at - 1
  while slash > 0 and name.byte_at(slash) == 47 { slash -= 1 }
  name[..slash + 1]
}

proc main(...argv: List[Bytes]) [fs, process, env, error, io] {
  let prepared = gnu.prepare_arguments(argv)
  let opts: RmdirOptions = cli.applet(prepared.text, {
    gnu: {status: 1},
    parents: {form: "-p --parents", default: false},
    ignore_nonempty: {form: "--ignore-fail-on-non-empty", default: false},
    verbose: {form: "-v --verbose", default: false},
    help: {form: "--help", default: false, stop: true},
    version: {form: "--version", default: false, stop: true},
    targets: {form: "...DIRECTORY"},
  })?
  if opts.help {
    gnu.help("Usage: rmdir [OPTION]... DIRECTORY...\nRemove empty directories.\n  -p, --parents  remove DIRECTORY and its ancestors\n  -v, --verbose  report each removal\n      --ignore-fail-on-non-empty  ignore nonempty directories\n")
    return
  }
  if opts.version { gnu.version("rmdir")
    return }
  if opts.targets.is_empty() { gnu.missing_operand() }
  let darwin = system.uname()?.sysname == "Darwin"
  var failed = false
  for name in opts.targets {
    var current = gnu.argument_bytes(name, prepared.raw)
    var ancestor = false
    loop {
      let directory = current as Path
      if opts.verbose { gnu.write_text(f"rmdir: removing directory, {gnu.quote_bytes(current)}\n") }
      if darwin {
        if let reason = trailing_symlink_reason(current) {
          gnu.error(f"failed to remove {gnu.quote_bytes(current)}: {reason}")
          failed = true
          break
        }
      }
      var remove_name = current
      if darwin {
        var end = remove_name.len()
        while end > 1 and remove_name.byte_at(end - 1) == 47 { end -= 1 }
        remove_name = remove_name[..end]
      }
      match (remove_name as Path).remove_dir() {
        Ok(_) => {}
        Err(failure) => {
          if ! (opts.ignore_nonempty and ignored_nonempty(directory, failure)) {
            if ! ancestor {
              gnu.error(f"failed to remove {gnu.quote_bytes(current)}: {removal_reason(directory, failure)}")
            } else if gnu.errno(failure) == 20 {
              gnu.error(f"failed to remove {gnu.quote_bytes(current)}: {gnu.strerror(failure)}")
            } else {
              gnu.error(f"failed to remove directory {gnu.quote_bytes(current)}: {gnu.strerror(failure)}")
            }
            failed = true
          }
          break
        }
      }
      break when ! opts.parents
      guard let next = parent_operand(current) else { break }
      ancestor = true
      current = next
    }
  }
  if failed { exit 1 }
}
