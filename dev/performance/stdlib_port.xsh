##! The frozen workloads of the standard-library port benchmark and the
##! fixtures they read: the table that `stdlib_run.xsh` times and
##! `stdlib_parity.xsh` compares, and the inputs both restore before they run.
##!
##! Each workload is one script `NAME.xsh` of `bench/stdlib-port`. Linux-only
##! workloads read `/proc` and `/sys`, so they run in the pinned test container
##! against fixtures bound to those paths. This is the XSH port of the tables in
##! `bench/stdlib-port/run.py`.

use cli_options as options

# The status a frozen workload must exit with, where it is not zero. Every
# workload exits zero, including the handled CLI error; a future expected
# nonzero case is named here so that timing still rejects unexpected statuses
# while parity compares the result.
const EXPECTED_STATUSES: Map[Int] = {}

## The workloads whose output holds their own elapsed milliseconds.
export const SELF_TIMED = [
  "linux_uptime",
  "linux_meminfo",
  "linux_memory",
  "linux_modules_full",
  "linux_modules_partial",
  "linux_os_release",
]

## How a workload's budget is derived: a cold start against a process that
## does almost nothing, or a program that does real work.
export enum Kind { Cold, EndToEnd }

## One frozen workload: its script, its kind, the samples of each round and
## whether it needs the Linux container.
export type Workload = {name: Str, kind: Kind, samples: Int, linux_only: Bool}

## The text of a workload kind in a result.
export pure label(kind: Kind) -> Str {
  if kind == .Cold { "cold" } else { "end_to_end" }
}

pure cold(name: Str, samples = 60) -> Workload {
  Workload(name:, kind: .Cold, samples:, linux_only: false)
}

pure work(name: Str, samples = 30, linux_only = false) -> Workload {
  Workload(name:, kind: .EndToEnd, samples:, linux_only:)
}

## Every workload in run order. `json_lines_batch` takes many seconds per
## process: ten samples in each of three independent rounds retain thirty
## observations without one long round. The Linux entries measure eager
## acquisition plus row interpretation apart from stream creation and from how
## much of the stream a consumer takes. The native controls are paths the port
## must not slow down.
export pure workloads() -> List[Workload] {
  [
    cold("cold_trivial"),
    cold("cold_template"),
    cold("cold_quote"),
    cold("cold_pad"),
    cold("cold_cli_parse"),
    cold("cold_cli_usage"),
    cold("cold_cli_error"),
    cold("cold_dynamic_ref", 40),
    work("cli_small_schema"),
    work("cli_wide_schema"),
    work("cli_repeated_parse"),
    work("text_wrap_unicode"),
    work("text_pad_batch"),
    work("fmt_batch"),
    work("quote_batch"),
    work("quote_edge_cases"),
    work("mime_batch"),
    work("ini_large_record"),
    work("json_path_ops"),
    work("json_lines_batch", 10),
    work("env_typed_lookups"),
    work("checksum_batch"),
    work("core_command"),
    work("linux_uptime", linux_only: true),
    work("linux_meminfo", linux_only: true),
    work("linux_memory", linux_only: true),
    work("linux_os_release", linux_only: true),
    work("linux_modules_full", linux_only: true),
    work("linux_modules_partial", linux_only: true),
    work("native_control"),
    work("native_hash_control"),
  ]
}

## The status the frozen workload `name` must exit with.
export pure expected_status(name: Str) -> Int {
  EXPECTED_STATUSES.get(name) ?? 0
}

## The workload called `name`, or a failure for an unknown name.
export proc workload_named(name: Str) -> Result[Workload, Error] {
  for item in workloads() {
    return Ok(item) when item.name == name
  }

  fail f"unknown workload: {name}"
}

## The names of every workload, in order.
export pure workload_names() -> List[Str] {
  [item.name for item in workloads()]
}

# The bytes of the generated Unicode workload: the seed lines in turn until
# 1,100,000 bytes are written.
pure unicode_bytes() -> Bytes {
  let seeds = [
    "The quick brown fox jumps over the lazy dog beside the river.",
    "  indented continuation with tabs\tand trailing space   ",
    "A tight line.",
    "café naïve résumé — punctuation and an em dash.",
    "日本語の行と中文的一行以及 emoji 😀 mixed in.",
    "",
  ]
  var written = 0
  var index = 0
  let chunks: List[Bytes] = collect {
    while written < 1100000 {
      let line = bytes.from_text(seeds[index % seeds.len()] + "\n")
      yield line
      written += line.len()
      index += 1
    }
  }

  bytes.concat(chunks)
}

## The hexadecimal SHA-256 of `file`.
export proc sha256_file(file: Path) [fs, error] -> Result[Str, Error] {
  Ok(hash.sha256(file)?.hex())
}

## Restores the generated Unicode workload at `file` when its bytes differ from
## the fixed seed and returns the digest of the seed bytes.
export proc ensure_unicode_fixture(file: Path) [fs, error] -> Result[Str, Error] {
  let expected = unicode_bytes()
  let digest = expected.sha256().hex()
  if ! file.exists() or ! file.is_file() or sha256_file(file)? != digest {
    file.write(expected)
  }

  Ok(digest)
}

## Restores the generated input of `directory` (the `fixtures` folder of the
## benchmark) and identifies every fixed workload fixture by digest, keyed by
## its path below the benchmark directory.
export proc ensure_fixtures(directory: Path) [fs, error] -> Result[Map[Str], Error] {
  directory.mkdir() unless directory.exists()
  let unicode_digest = ensure_unicode_fixture(fp"{directory}/unicode.txt")?
  let modules = fp"{directory}/modules-200.txt"
  fail "modules-200.txt must contain exactly 200 rows" unless modules.read_text()?.split("\n").len() == 201
  for name in ["meminfo.txt", "uptime.txt"] {
    fail f"missing committed Linux fixture: {name}" unless fp"{directory}/{name}".exists()
  }

  Ok(
    {
      "fixtures/unicode.txt": unicode_digest,
      "fixtures/modules-200.txt": sha256_file(modules)?,
      "fixtures/meminfo.txt": sha256_file(fp"{directory}/meminfo.txt")?,
      "fixtures/uptime.txt": sha256_file(fp"{directory}/uptime.txt")?,
    },
  )
}

## Why a command line did not give a request: `Help` carries the help text,
## `Usage` the usage text and the error to print on stderr.
export error CommandLine = Help(message: Str) | Usage(message: Str)

## The usage failure of program `program`: `usage`, then `program: error: message`.
export pure refusal(program: Str, usage: Str, message: Str) -> Error {
  CommandLine.Usage(f"{usage}{program}: error: {message}\n")
}

## Reads `argv` for the options `specification` as Python's `argparse` read
## them: a request for help fails with `Help`, any other problem with the usage
## text of `program`.
export pure read_options(
  program: Str,
  usage: Str,
  help: Str,
  specification: List[options.Option],
  argv: List[Str],
) -> Result[Map[List[Str]], Error] {
  match options.parse(specification, argv) {
    Ok(found) => Ok(found)
    Err(options.Refusal.Help {..}) => Err(CommandLine.Help(help))
    Err(options.Refusal.Invalid {message}) => Err(refusal(program, usage, message))
    else => Err(refusal(program, usage, "unreadable command line"))
  }
}

## The command's status after `outcome`: help is printed and is 0, a usage
## error is printed and is 2, and any other failure is reported as
## `program: message` and is 1.
export proc finish(program: Str, outcome: Result[Int, Error]) [error, io] -> Result[Int, Error] {
  match outcome {
    Ok(status) => Ok(status)
    Err(CommandLine.Help {message}) => {
      io.write_stdout(message)
      Ok(0)
    }
    Err(CommandLine.Usage {message}) => {
      io.write_stderr(message)
      Ok(2)
    }
    Err(failure) => {
      io.write_stderr(f"{program}: {failure.message}\n")
      Ok(1)
    }
  }
}
