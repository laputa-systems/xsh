#!/bin/xsh
use lib.gnu

type Options = {zero: Bool, help: Bool, version: Bool, paths: List[Str]}

# dirname removes components lexically, retaining dots and repeated interior slashes.
pure dirname_value(name: Bytes) -> Bytes {
  var end = name.len()
  while end > 0 and name.byte_at(end - 1) == 47 { end -= 1 }
  return b"/" when end == 0 and name != b""
  while end > 0 and name.byte_at(end - 1) != 47 { end -= 1 }
  return b"." when end == 0
  while end > 0 and name.byte_at(end - 1) == 47 { end -= 1 }
  if end == 0 { b"/" } else { name[..end] }
}

proc main(...argv: List[Bytes]) [process, env, error, io] {
  let prepared = gnu.prepare_arguments(argv)
  let opts: Options = cli.applet(prepared.text, {
    gnu: {status: 1},
    zero: {form: "-z --zero", default: false},
    help: {form: "--help", default: false, stop: true},
    version: {form: "--version", default: false, stop: true},
    paths: {form: "...NAME"},
  })?
  if opts.help { gnu.help("Usage: dirname [OPTION] NAME...\nPrint NAME with its last component removed.\n  -z, --zero  end output with NUL\n"); return }
  if opts.version { gnu.version("dirname"); return }
  if opts.paths.is_empty() { gnu.missing_operand() }
  for name in opts.paths {
    let ending = if opts.zero { b"\0" } else { b"\n" }
    gnu.write_bytes(bytes.concat([dirname_value(gnu.argument_bytes(name, prepared.raw)), ending]))
  }
}
