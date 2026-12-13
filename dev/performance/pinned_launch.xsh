##! Measures a warm pinned launcher, which checks the runtime's length and
##! SHA-256 before `exec`, beside direct execution of the same runtime copy.
##!
##!     xsh dev/performance/pinned_launch.xsh -- [--xsh PATH] [--repeats N] [--json PATH]
##!
##! `pinned_launch/launch.sh` follows usr's `bootstrap/xsh-run`. Both commands
##! run `print "ok"` with the same primed prepared cache, which must not change
##! during timing; a wrong digest must be refused; the untimed `execve` chain
##! comes from `strace`. With `perf` installed, `perf stat` counts
##! `instructions:u`; without it the counts are null, which the output says,
##! and the comparison is the median wall ratio.

use performance.measure

const SCRIPT = "print \"ok\"\n"
const EXECVE = rx"^\d+ +execve\(\x22([^\x22]+)\x22.*\) = 0$"

## One timed launch.
export type Timed = {wall: Float, wall_ns: Int, instructions: Int?}

## The medians of each label's samples.
export type Medians = {direct: Float?, pinned: Float?}

## The sentinel's result.
export type PinnedResult = {
  xsh: Str,
  bytes: Int,
  sha256: Str,
  shell: Str,
  cache_entries: List[Str],
  chain: List[Str],
  samples: Map[List[Timed]],
  median_instructions: Medians,
  verification_instructions: Float?,
  verification_ratio: Float?,
  median_wall: Medians,
  wall_ratio: Float,
}

type Options = {xsh: Str, repeats: Int, json: Str}

# One finished launch before its check.
type Outcome = {status: Int, stdout: Bytes, stderr: Bytes, wall_ns: Int, instructions: Int?}

## The launcher script, under the repository root.
export pure launcher(root: Path) -> Path {
  fp"{root}/dev/performance/pinned_launch/launch.sh"
}

## Whether `perf` can be run from `PATH`.
export proc perf_available() -> Bool {
  ! (process.which("perf") is Err(_))
}

# Runs a command with the prepared cache set, under `perf stat` when asked.
proc measured(command: List[Str], cache: Path, scratch: Path, perf: Bool) -> Result[Outcome, Error] {
  let counter = fp"{scratch}/perf.csv"
  let argv = if perf {
    ["perf", "stat", "-x,", "-e", "instructions:u", "-o", counter.display(), "--", @command]
  } else {
    command
  }
  let out = fp"{scratch}/stdout"
  let err = fp"{scratch}/stderr"
  let variables: Map[Bytes] = {XSH_PREPARED_CACHE: cache.bytes()}
  let command_value = process.command_argv(
    argv[0],
    argv,
    cwd: scratch,
    env: variables,
    stdin: p"/dev/null",
    stdout: out,
    stderr: err,
    timeout: 120s,
    accept: [0, 1, 2, 3, 126, 127],
  )
  let timed = time.measure(command_value)?
  var instructions = null
  if perf {
    for line in counter.lines()? {
      instructions = line.split(",")[0] as Int when "instructions:u" in line and instructions == null
    }

    counter.remove()
  }

  Ok(
    Outcome(
      status: timed.status.shell_code()?,
      stdout: out.read_bytes()?,
      stderr: err.read_bytes()?,
      wall_ns: timed.wall_ns,
      instructions:,
    ),
  )
}

## Requires a launch to have printed exactly `ok` and nothing else.
export pure check(status: Int, stdout: Bytes, stderr: Bytes, label: Str) -> Result[Unit, Error] {
  if status != 0 or stdout != b"ok\n" or ! stderr.is_empty() {
    fail f"{label}: exit {status}, stdout {json.encode(stdout as Str)?}, stderr {json.encode(stderr as Str)?}"
  }
}

## Untimed: the programs the launch executes, in order, from an `strace -f`
## trace of `execve`.
export proc chain(command: List[Str], cache: Path, trace: Path) -> Result[List[Str], Error] {
  let traced = env ({XSH_PREPARED_CACHE: cache.display()}) {
    run.capture --bytes --timeout=120s strace -f -qq -e trace=execve -o $trace @command
  }?
  fail f"strace exit {traced.status.exit_code() ?? -1}" unless traced.status.ok
  Ok(executed(trace.read_text()?))
}

## The programs an `strace -f -e trace=execve` trace shows executing.
export pure executed(trace: Str) -> List[Str] {
  collect {
    for line in trace.lines() {
      let found = EXECVE.captures(line)
      yield found[1] when ! found.is_empty()
    }
  }
}

proc median_of(values: List[Int?]) -> Result[Float?, Error] {
  return Ok(null) when values |> any . == null
  let present = [value ?? 0 for value in values]
  Ok(measure.median(present)?)
}

## Pins a copy of `xsh`, primes its cache, checks that a wrong digest is
## refused, then times `repeats` interleaved direct and pinned launches.
export proc sentinel(root: Path, xsh: Path, repeats: Int, perf: Bool) -> Result[PinnedResult, Error] {
  let scratch = fp"{root}/.work/tmp"
  scratch.mkdir()
  let owner = fs.tempdir_in(scratch)?
  tempdir temp at fp"{owner.host_path()?}/pinned-launch" {
    let data = xsh.read_bytes()?
    let digest = hash.sha256(data).hex()
    let runtime = fp"{temp}/runtime"
    runtime.mkdir()
    runtime.chmod(0o700)
    let product = fp"{runtime}/{digest}"
    xsh.copy(to: product)
    product.chmod(0o700)
    let lock = fp"{temp}/runtime.lock"
    lock.write(f"{data.len()} {digest}\n")
    let script = fp"{temp}/ok.xsh"
    script.write(SCRIPT)
    let cache = fp"{temp}/prepared"
    cache.mkdir()
    cache.chmod(0o700)
    let direct = [product.display(), script.display()]
    let pinned = [launcher(root).display(), lock.display(), product.display(), script.display()]
    let priming = measured(direct, cache, temp, perf)?
    check(priming.status, priming.stdout, priming.stderr, "priming run")
    let primed = measure.entries(cache)?
    let damaged = fp"{temp}/damaged.lock"
    damaged.write(f"{data.len()} {["0" for _ in range(64)].join("")}\n")
    let refused = measured(
      [launcher(root).display(), damaged.display(), product.display(), script.display()],
      cache,
      temp,
      false,
    )?
    if refused.status != 1 or ! refused.stdout.is_empty() or (refused.stderr as Str).find("corrupt pinned runtime") == null {
      fail f"a wrong digest was not refused: exit {refused.status}, stderr {json.encode(refused.stderr as Str)?}"
    }

    var samples: Map[List[Timed]] = {direct: [], pinned: []}
    for index in range(repeats) {
      let order = if index % 2 == 0 { ["direct", "pinned"] } else { ["pinned", "direct"] }
      for label in order {
        let done = measured(if label == "direct" { direct } else { pinned }, cache, temp, perf)?
        check(done.status, done.stdout, done.stderr, label)
        samples[label] += [
          Timed(wall: done.wall_ns.float() / 1000000000.0, wall_ns: done.wall_ns, instructions: done.instructions),
        ]
      }
    }

    fail "the prepared cache changed during timing; samples were not all hits" when measure.entries(cache)? != primed
    let executed_chain = chain(pinned, cache, fp"{temp}/execve.strace")?
    let instructions = Medians(
      direct: median_of([sample.instructions for sample in samples["direct"]])?,
      pinned: median_of([sample.instructions for sample in samples["pinned"]])?,
    )
    let wall = Medians(
      direct: measure.median([sample.wall_ns for sample in samples["direct"]])? / 1000000000.0,
      pinned: measure.median([sample.wall_ns for sample in samples["pinned"]])? / 1000000000.0,
    )
    let verification: Float? = if instructions.direct == null or instructions.pinned == null {
      null
    } else {
      instructions.pinned - instructions.direct
    }
    let ratio: Float? = if instructions.direct == null or instructions.pinned == null {
      null
    } else {
      instructions.pinned / instructions.direct
    }
    PinnedResult(
      xsh: xsh.display(),
      bytes: data.len(),
      sha256: digest,
      shell: p"/bin/sh".resolve()?.display(),
      cache_entries: primed.keys(),
      chain: executed_chain,
      samples:,
      median_instructions: instructions,
      verification_instructions: verification,
      verification_ratio: ratio,
      median_wall: wall,
      wall_ratio: (wall.pinned ?? 0.0) / (wall.direct ?? 1.0),
    )
  }
}

# An integer with thousands separators.
pure grouped(value: Int) -> Str {
  let digits = f"{if value < 0 { -value } else { value }}"
  var out = ""
  for i in range(digits.byte_len()) {
    let left = digits.byte_len() - i
    out += digits.byte_slice(i, length: 1)
    out += "," when left > 1 and (left - 1) % 3 == 0
  }

  if value < 0 { "-" + out } else { out }
}

pure count_text(value: Float?) -> Str {
  if value == null { "-" } else { grouped(value.round() ?? 0) }
}

## The lines the command line prints for a result.
export pure summary(result: PinnedResult) -> List[Str] {
  let lines = collect {
    for label in ["direct", "pinned"] {
      let count = if label == "direct" { result.median_instructions.direct } else { result.median_instructions.pinned }
      let wall = if label == "direct" { result.median_wall.direct } else { result.median_wall.pinned }
      let ms = ((wall ?? 0.0) * 1000.0).format(precision: 1)
      yield f"{label:<7} {count_text(count):>15} instructions:u  {ms:>8} ms median wall"
    }
  }
  let ratio = if result.verification_ratio == null { "-" } else { result.verification_ratio.format(precision: 2) }
  let wall_ratio = result.wall_ratio.format(precision: 2)
  let tail = f"verification {count_text(result.verification_instructions)} instructions:u ({ratio}x direct), wall {wall_ratio}x direct for {grouped(result.bytes)} bytes; chain {result.chain.join(" -> ")}"
  [@lines, tail]
}

proc main(...argv: List[Str]) [fs, process, env, time, error, io] {
  let root = process.script_path()?.resolve()?.parent().parent().parent()
  let options: Options = cli.parse(
    argv,
    {
      xsh: {form: "--xsh PATH", default: ""},
      repeats: {form: "--repeats N", kind: "Int", default: 5},
      json: {form: "--json PATH", default: ""},
    },
  )?
  if options.repeats < 1 {
    eprint "usage: pinned_launch.xsh [--xsh PATH] [--repeats N] [--json PATH]"
    eprint "pinned_launch.xsh: error: --repeats must be positive"
    exit 2
  }

  let default_xsh = fp"{root}/target/x86_64-unknown-linux-musl/verification/xsh".display()
  let xsh = fp"{if options.xsh == "" { default_xsh } else { options.xsh }}".resolve()?
  let perf = perf_available()
  eprint "pinned-launch: perf is not installed; instructions:u is recorded as null" unless perf
  let result = sentinel(root, xsh, options.repeats, perf)?
  for line in summary(result) {
    print $line
  }

  measure.write_json(fp"{options.json}", result) when options.json != ""
}
