#!/usr/bin/env xsh
# Checks and samples the xsh-archive backend adapter, `archive_codec_probe`,
# without CLI startup or data generation inside the timers. See
# crates/xsh-archive/examples/README.md for the build and the invocation.
#
# Every encode is decoded by an independent decoder (GNU gzip or ruzstd)
# outside the probe, and each codec's first level must reject a cut and a
# damaged trailer without leaving a destination. Rows go to stdout as JSON
# lines.
#
# Ctrl-C cancels the run and removes its temporary work. SIGINT exits 130 and
# TERM, HUP or QUIT exit 128 plus the signal number.

use performance.compression.corpus
use performance.compression.reference
use performance.core_bench

const MODES = ["archive", "archive-buffered", "raw-fresh", "raw-reused"]
const REVERSED_MODES = ["raw-reused", "raw-fresh", "archive-buffered", "archive"]
const CODECS = ["gzip", "zstd"]
const LEVELS: Map[List[Int]] = {gzip: [1, 6, 9], zstd: [1, 3, 6, 9]}
const REPETITIONS: Map[Int] = {
  "tiny-recipe": 41,
  "mixed-logs": 7,
  "mesa-tar-prefix": 4,
  "source-package": 7,
  "mesa-packed": 5,
}
const SMOKE_FIXTURES = ["tiny-recipe", "mesa-packed"]

const USAGE = """usage: backend.xsh --xsh PATH --laputa PATH --probe PATH --ruzstd PATH --gzip PATH --cpu N --out PATH [--lock PATH] [--smoke]

  --xsh PATH     XSH Git checkout
  --laputa PATH  Laputa Git checkout
  --probe PATH   archive_codec_probe executable
  --ruzstd PATH  independent ruzstd-cli executable
  --gzip PATH    GNU gzip, the independent gzip decoder
  --cpu N        physical CPU for the archive probe
  --out PATH     new directory for readiness logs
  --lock PATH    common performance window lock, required without --smoke
  --smoke        run functional controls on two fixtures"""

on INT [process] { exit 130 }
on TERM [process] { exit 143 }
on HUP [process] { exit 129 }
on QUIT [process] { exit 131 }

type Options = {
  xsh: Path,
  laputa: Path,
  probe: Path,
  ruzstd: Path,
  gzip: Path,
  core: Int,
  out: Path,
  lock: Path?,
  smoke: Bool,
}

type Outcome = {code: Int, stdout: Bytes, stderr: Bytes}

# Runs `argv` in `directory` within `seconds`, pinned to `core` when given.
proc capture(argv: List[Str], directory: Path, seconds: Int, core: Int? = null) -> Result[Outcome, Error] {
  let program = argv[0]
  let arguments = argv[1..]
  let previous = core_bench.pin_cpu(core)?
  var outcome: Outcome? = null
  cd (directory) {
    let result = if seconds > 30 {
      run.capture --bytes --timeout=180s $program @arguments
    } else {
      run.capture --bytes --timeout=30s $program @arguments
    }
    outcome = Outcome(code: result.status.shell_code()?, stdout: result.stdout, stderr: result.stderr)
  }
  core_bench.unpin(previous)
  guard outcome != null else { fail f"{program} did not run" }
  Ok(outcome)
}

# One probe row: `count` operations of `codec` in `mode` from `source` to
# `destination`.
proc invoke(
  options: Options,
  algorithm: Str,
  direction: Str,
  mode: Str,
  level: Int,
  source: Path,
  plain: Path,
  destination: Path,
  count: Int,
) -> Result[Map[Any], Error] {
  let argv = [
    f"{options.probe}",
    algorithm,
    direction,
    mode,
    f"{level}",
    f"{source}",
    f"{plain}",
    f"{destination}",
    f"{count}",
  ]
  let done = capture(argv, destination.parent(), 180, options.core)?
  guard done.code == 0 and done.stderr.is_empty() else {
    let message = done.stderr[..200].utf8() ?? "a message that is not UTF-8"
    fail f"{algorithm} {direction} {mode} at level {level} failed: {message}"
  }
  let row = json.decode(done.stdout as Str)?.require(Map[Any])?
  let warm = row["warm_ns"].require(List[Any])?
  let input_bytes = row["input_bytes"].require(Int)?
  guard warm.len() == count - 1 and input_bytes == fs.stat(source)?.size else {
    fail "the archive example did not report the requested input and iterations"
  }

  Ok(row)
}

# Decodes `packed` independently and checks its frame: a gzip member, or a
# zstd frame with a checksum.
proc validate_encoded(options: Options, algorithm: Str, packed: Path, plaintext: Bytes) {
  let oracles = reference.Oracles(gzip: options.gzip, ruzstd: options.ruzstd)
  let header = reference.validate(algorithm, packed.read_bytes()?, plaintext, oracles, packed.parent())?
  if algorithm == "zstd" {
    guard header["checksum"].require(Bool) else { fail "the zstd output requires a frame with a checksum" }
  }
}

# Each mode must refuse `packed` cut by one byte and with a flipped checksum
# byte, and leave no destination. Gzip's raw-reused mode has no decoder.
proc reject_incomplete_or_corrupt(
  options: Options,
  algorithm: Str,
  level: Int,
  plain: Path,
  packed: Path,
  directory: Path,
) {
  let good = packed.read_bytes()?
  let cut = good.slice(0, good.len() - 1)
  # Gzip carries CRC32 followed by ISIZE; zstd's last four bytes are its
  # content checksum.
  let at = good.len() - (if algorithm == "gzip" { 8 } else { 4 })
  let original = good.byte_at(at) ?? 0
  let flipped = if original % 2 == 0 { original + 1 } else { original - 1 }
  let damaged = bytes.concat([good.slice(0, at), bytes.from_ints([flipped])?, good.slice(at + 1)])
  let source = fp"{directory}/invalid"
  let destination = fp"{directory}/rejected"
  for malformed in [cut, damaged] {
    source.write(malformed)
    for mode in MODES {
      continue when algorithm == "gzip" and mode == "raw-reused"
      let argv = [
        f"{options.probe}",
        algorithm,
        "decode",
        mode,
        f"{level}",
        f"{source}",
        f"{plain}",
        f"{destination}",
        "1",
      ]
      let done = capture(argv, directory, 30, options.core)?
      guard done.code != 0 and ! destination.exists() else {
        fail f"{algorithm} {mode} failed to reject a malformed trailer"
      }
    }
  }
}

# Runs `perf-gate-ready -1`, keeps its output in `log` and returns its status.
proc readiness(log: Path) -> Result[Int, Error] {
  let done = capture(["perf-gate-ready", "-1"], log.parent(), 30)?
  log.write(bytes.concat([done.stdout, done.stderr]))
  Ok(done.code)
}

# Prints one JSON line.
proc emit(row: Map[Any]) {
  print (json.encode(row)?)
}

# Checks and samples every fixture, codec, level, direction and mode.
proc sample(options: Options) {
  let host_affinity = core_bench.available_cpus(options.core)? |> sort
  options.out.mkdir()
  let held = core_bench.window(if options.smoke { null } else { options.lock })?
  tempdir temporary at fp"{options.out}/run" {
    let preflight = if options.smoke { null } else { readiness(fp"{options.out}/ready-before")? }
    emit({
      probe: f"{options.probe}",
      probe_sha256: hash.sha256(options.probe)?.hex(),
      independent_decoder: f"{options.ruzstd}",
      independent_decoder_sha256: hash.sha256(options.ruzstd)?.hex(),
      independent_gzip: f"{options.gzip}",
      independent_gzip_sha256: hash.sha256(options.gzip)?.hex(),
      preflight: preflight,
      cpu: options.core,
      host_affinity: host_affinity,
    })
    let directory = fp"{temporary}/inputs"
    let fixtures = corpus.materialize(directory, options.xsh, options.laputa)?
      |> where { |fixture| ! options.smoke or fixture.name in SMOKE_FIXTURES }
      |> collect()
    var manifest: Map[Any] = {
      fixture.name: {sha256: fixture.sha256, bytes: fixture.bytes, held_out: fixture.held_out}
      for fixture in fixtures
    }
    emit({corpus: manifest})
    let destination = fp"{temporary}/result"
    let packed = fp"{temporary}/packed"
    for fixture in fixtures {
      let plain = fp"{directory}/{fixture.name}"
      let plaintext = plain.read_bytes()?
      for algorithm in CODECS {
        let levels = LEVELS[algorithm]
        for level in levels {
          let _ = invoke(options, algorithm, "encode", "archive", level, plain, plain, packed, 1)?
          validate_encoded(options, algorithm, packed, plaintext)
          let packed_sha256 = hash.sha256(packed)?.hex()
          if fixture.name == "tiny-recipe" and level == levels[0] {
            reject_incomplete_or_corrupt(options, algorithm, level, plain, packed, temporary)
          }

          let passes = if options.smoke { 1 } else { 3 }
          for pass_number in range(passes) {
            for direction in ["encode", "decode"] {
              let source = if direction == "encode" { plain } else { packed }
              let sequence = if pass_number % 2 == 0 { MODES } else { REVERSED_MODES }
              for mode in sequence {
                continue when algorithm == "gzip" and direction == "decode" and mode == "raw-reused"
                let count = if options.smoke { 3 } else { REPETITIONS[fixture.name] }
                var row = invoke(options, algorithm, direction, mode, level, source, plain, destination, count)?
                if direction == "encode" {
                  validate_encoded(options, algorithm, destination, plaintext)
                } else {
                  guard destination.read_bytes()? == plaintext else {
                    fail f"{algorithm} {mode} decoded different plaintext"
                  }
                }

                row["name"] = fixture.name
                row["held_out"] = fixture.held_out
                row["iterations"] = count
                row["artifact_sha256"] = hash.sha256(destination)?.hex()
                row["input_sha256"] = if direction == "encode" { fixture.sha256 } else { packed_sha256 }
                row["codec"] = algorithm
                row["direction"] = direction
                row["level"] = level
                row["mode"] = mode
                row["pass_number"] = pass_number
                emit(row)
              }
            }
          }
        }
      }
    }

    let postflight = if options.smoke { null } else { readiness(fp"{options.out}/ready-after")? }
    emit({postflight: postflight})
  }?
  let _ = held
}

# `value` as an absolute path against the working directory.
proc absolute(value: Str) -> Result[Path, Error] {
  if value.starts_with("/") { Ok(fp"{value}") } else { Ok(fp"{fs.cwd()?}/{value}") }
}

# The parsed command line.
proc parse(argv: List[Str]) -> Result[Options, Error] {
  var values: Map[Str] = {}
  var smoke = false
  var index = 0
  while index < argv.len() {
    let option = argv[index]
    if option == "--smoke" {
      smoke = true
      index += 1
      continue
    }

    guard option.starts_with("--") and index + 1 < argv.len() else { fail f"unexpected argument: {option}" }
    values[option[2..]] = argv[index + 1]
    index += 2
  }

  let required = ["xsh", "laputa", "probe", "ruzstd", "gzip", "cpu", "out"]
  for name in required {
    guard values.get(name) is Ok(_) else { fail f"the following argument is required: --{name}" }
  }

  for name in values.keys() {
    guard name in required or name == "lock" else { fail f"unrecognized argument: --{name}" }
  }

  let lock = values.get("lock")
  guard smoke or lock is Ok(_) else { fail "--lock is required for measurement" }
  Ok(
    Options(
      xsh: absolute(values["xsh"])?,
      laputa: absolute(values["laputa"])?,
      probe: absolute(values["probe"])?,
      ruzstd: absolute(values["ruzstd"])?,
      gzip: absolute(values["gzip"])?,
      core: values["cpu"] as Int,
      out: absolute(values["out"])?,
      lock: if let Ok(text) = lock {
        absolute(text)?
      } else {
        null
      },
      smoke:,
    ),
  )
}

proc main(...argv: List[Str]) {
  if argv.is_empty() or argv[0] in ["-h", "--help"] {
    print $USAGE
    let interrupts = core_bench.INTERRUPT_HELP
    print $interrupts
    exit 0
  }

  let options = parse(argv) ?? { |problem|
    eprint $USAGE
    eprint f"backend.xsh: error: {problem.message}"
    exit 2
  }
  sample(options)
}
