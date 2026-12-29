#!/bin/xsh
use lib.gnu

const USAGE = """Usage: printenv [OPTION]... [VARIABLE]...
Print the values of the specified environment VARIABLE(s).
If no VARIABLE is specified, print name and value pairs for them all.

  -0, --null     end each output line with NUL, not newline
      --help     display this help and exit
      --version  output version information and exit

NOTE: your shell may have its own version of printenv, which usually supersedes
the version described here.  Please refer to your shell's documentation
for details about the options it supports.
"""

type PrintenvOptions = {null: Bool, help: Bool, version: Bool, names: List[Str]}

# Every environment variable as its `NAME=VALUE` bytes: `env.list` rejects any
# value that is not valid UTF-8, and GNU printenv prints the variables
# unchanged.
proc environment_entries() [env, error] -> Result[List[Bytes]] {
  var entries = [bytes.concat([item.name, b"=", item.value]) for item in env.entries()?]
  Ok(entries)
}

# The value of the first entry named NAME, as getenv finds it; null when unset.
# `env.path` is not used because it yields an empty path for an unset name.
pure env_value(entries: List[Bytes], name: Bytes) -> Bytes? {
  let prefix = bytes.concat([name, b"="])

  for entry in entries {
    return entry[prefix.len()..] when entry.starts_with(prefix)
  }

  null
}

# Exit statuses: 0 when every named variable is set, 1 when any is not, 2 for
# a usage error.
proc main(...argv: List[Bytes]) [process, env, error, io] {
  let prepared = gnu.prepare_arguments(argv)
  let opts: PrintenvOptions = cli.applet(
    prepared.text,
    {
      gnu: {status: 2},
      null: {form: "-0 --null", default: false},
      help: {form: "--help", default: false, stop: true},
      version: {form: "--version", default: false, stop: true},
      names: {form: "...VARIABLE"},
    },
  )?

  if opts.help {
    gnu.help(USAGE)
    return
  }

  if opts.version {
    gnu.version("printenv")
    return
  }

  let ending = if opts.null { "\0" } else { "\n" }

  let entries = environment_entries()?

  if opts.names.is_empty() {
    for entry in entries {
      gnu.write_bytes(bytes.concat([entry, bytes.from_text(ending)]))
    }

    return
  }

  var missing = false

  for operand in opts.names {
    let name = gnu.argument_bytes(operand, prepared.raw)
    if name.find(b"=") != null {
      missing = true
    } else if let value = env_value(entries, name) {
      gnu.write_bytes(bytes.concat([value, bytes.from_text(ending)]))
    } else {
      missing = true
    }
  }

  if missing {
    exit 1
  }
}
