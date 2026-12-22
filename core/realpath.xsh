#!/bin/xsh
use lib.fs_misc
use lib.gnu

type Options = {canonical: Bool, existing: Bool, missing: Bool, logical: Bool, physical: Bool, strip: Bool, quiet: Bool, zero: Bool, relative_to: Str?, relative_base: Str?, help: Bool, version: Bool, paths: List[Str]}

# The accepted relative options consume a following value even if it looks
# like a mode flag. Abbreviated names use the same unique prefixes as getopt.
pure mode_arguments(argv: List[Bytes]) -> List[Str] {
  var value_pending = false
  collect {
    for native in argv {
      if value_pending { value_pending = false; continue }
      guard let arg = native.utf8() else { |_| continue }
      break when arg == "--"
      if arg.starts_with("--relative-") and ("--relative-to".starts_with(arg) or "--relative-base".starts_with(arg)) {
        value_pending = true
      } else { yield arg }
    }
  }
}

pure path_components(name: Bytes) -> List[Bytes] {
  var begin = 0
  let parts = collect {
    for index in range(name.len()) {
      if name.byte_at(index) == 47 {
        yield name[begin..index] when index > begin
        begin = index + 1
      }
    }
    yield name[begin..] when name.len() > begin
  }
  parts
}

pure is_inside(target_path: Bytes, base: Bytes) -> Bool {
  return true when base == b"/"
  target_path == base or target_path.starts_with(bytes.concat([base, b"/"]))
}

pure relative_path(target: Bytes, base: Bytes) -> Bytes {
  let target_parts = path_components(target)
  let base_parts = path_components(base)
  var common = 0
  while common < target_parts.len() and common < base_parts.len() and target_parts[common] == base_parts[common] { common += 1 }
  var parts = [b".." for unused in range(base_parts.len() - common)]
  for index in range(common, target_parts.len()) { parts += [target_parts[index]] }
  return b"." when parts.is_empty()
  var output = parts[0]
  for index in range(1, parts.len()) { output = bytes.concat([output, b"/", parts[index]]) }
  output
}

proc main(...argv: List[Bytes]) [fs, process, env, error, io] {
  let prepared = gnu.prepare_arguments(argv)
  let opts: Options = cli.applet(prepared.text, {
    gnu: {status: 1},
    canonical: {form: "-E --canonicalize", default: false},
    existing: {form: "-e --canonicalize-existing", default: false},
    missing: {form: "-m --canonicalize-missing", default: false},
    logical: {form: "-L --logical", default: false},
    physical: {form: "-P --physical", default: false},
    strip: {form: "-s --strip --no-symlinks", default: false},
    quiet: {form: "-q --quiet", default: false},
    zero: {form: "-z --zero", default: false},
    relative_to: {form: "--relative-to DIR"},
    relative_base: {form: "--relative-base DIR"},
    help: {form: "--help", default: false, stop: true},
    version: {form: "--version", default: false, stop: true},
    paths: {form: "...FILE"},
  })?
  if opts.help { gnu.help("Usage: realpath [OPTION]... FILE...\nPrint resolved absolute file names.\n  -e, --canonicalize-existing\n  -m, --canonicalize-missing\n  -L, --logical\n  -P, --physical\n  -s, --strip, --no-symlinks\n  --relative-to=DIR\n  --relative-base=DIR\n  -q, --quiet\n  -z, --zero\n"); return }
  if opts.version { gnu.version("realpath"); return }
  if opts.paths.is_empty() { gnu.missing_operand() }
  var logical = opts.logical and ! opts.physical
  let ordered = mode_arguments(argv)
  for arg in ordered {
    if arg == "--logical" { logical = true } else if arg == "--physical" { logical = false } else if arg.starts_with("-") and ! arg.starts_with("--") {
      for flag in arg { if flag == "L" { logical = true } else if flag == "P" { logical = false } }
    }
  }
  let missing = fs_misc.canonical_mode(ordered, if opts.existing { "existing" } else if opts.missing { "missing" } else { "normal" })
  if opts.relative_base == "" or opts.relative_to == "" { gnu.error("No such file or directory"); exit 1 }
  let base_name = gnu.argument_bytes(opts.relative_base ?? "", prepared.raw)
  let to_name = gnu.argument_bytes(opts.relative_to ?? opts.relative_base ?? "", prepared.raw)
  var base = b""
  var to = b""
  if base_name != b"" {
    let result = fs_misc.canonical_bytes(base_name, missing, logical:, strip: opts.strip)
    if let Err(failure) = result { gnu.error(f"{gnu.quote_bytes(base_name, always: false)}: {gnu.strerror(failure)}"); exit 1 }
    base = result?
    if missing == "existing" and fs.stat(base as Path, follow_symlinks: true)?.kind != "dir" { gnu.error(f"{gnu.quote_bytes(base_name)}: Not a directory"); exit 1 }
  }
  if to_name != b"" {
    let result = fs_misc.canonical_bytes(to_name, missing, logical:, strip: opts.strip)
    if let Err(failure) = result { gnu.error(f"{gnu.quote_bytes(to_name, always: false)}: {gnu.strerror(failure)}"); exit 1 }
    to = result?
    if missing == "existing" and fs.stat(to as Path, follow_symlinks: true)?.kind != "dir" { gnu.error(f"{gnu.quote_bytes(to_name)}: Not a directory"); exit 1 }
  }
  var failed = false
  for operand in opts.paths {
    let name = gnu.argument_bytes(operand, prepared.raw)
    let result = fs_misc.canonical_bytes(name, missing, logical:, strip: opts.strip)
    if let Ok(resolved_bytes) = result {
      let inside_base = base == b"" or is_inside(resolved_bytes, base)
      let to_inside_base = base == b"" or is_inside(to, base)
      let value = if to != b"" and inside_base and to_inside_base { relative_path(resolved_bytes, to) } else { resolved_bytes }
      gnu.write_bytes(bytes.concat([value, if opts.zero { b"\0" } else { b"\n" }]))
    } else if let Err(failure) = result { failed = true; if ! opts.quiet { gnu.error(f"{gnu.quote_bytes(name, always: false)}: {gnu.strerror(failure)}") } }
  }
  if failed { exit 1 }
}
