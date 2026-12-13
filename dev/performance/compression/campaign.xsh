##! The campaign behind `shootout.xsh`: matched gzip and zstd operations of
##! the XSH and Bun products on one host. See README.md in this directory.
##!
##! The corpus comes from pinned Git blobs. Independent encoders freeze a
##! reference stream and a size budget per file; every distinct compressed
##! output is decoded independently outside the timed interval. A measured run
##! times fresh-process pairs on one CPU, selects one explicit level per codec
##! and product from the tuning files, and then measures the held-out files.
##! A stream case writes its input through a FIFO, so each product reads a
##! pipe and writes a pipe as it did under the Python driver.

use performance.compression.corpus
use performance.compression.reference
use performance.compression.report
use performance.core_bench
use performance.fresh_source
use performance.measure

const USAGE = "usage: shootout.xsh --bun PATH --bun-sha256 SHA --xsh PATH --xsh-sha256 SHA --xsh-source PATH --xsh-revision REV --laputa PATH --ruzstd PATH --zstd PATH --gzip PATH --cpu N --out PATH --lock PATH [--pairs N] [--measure]"

## The explicit levels that each codec sweeps on the tuning files.
export const LEVELS: Map[List[Int]] = {gzip: [1, 4, 5, 6, 9], zstd: [1, 3, 6, 9]}

const CODECS = ["gzip", "zstd"]
const REFERENCE_LEVEL: Map[Int] = {gzip: 6, zstd: 3}
const ITERATIONS = 6
const PUBLICATION_MODE = 0o640
const PUBLICATION_ATIME_NS = 2140000000000000000
const PUBLICATION_MTIME_NS = 1700000000000000000

## One operation: which file, codec, direction, adapter mode and level, and
## which stream it reads (`plain`, or the frozen `reference`, `xsh` or `bun`
## streaming).
export type Case = {fixture: Str, codec: Str, action: Str, mode: Str, level: Str, source: Str}

## The mode and times of a published output file.
export type Publication = {mode: Int, atime_ns: Int, mtime_ns: Int}

## One timed fresh-stream compression of a tuning file.
export type Tuned = {output_bytes: Int, wall_ns: Int}

# The command line of a campaign.
type Options = {
  bun: Path,
  xsh: Path,
  xsh_source: Path,
  laputa: Path,
  ruzstd: Path,
  zstd: Path,
  gzip: Path,
  out: Path,
  lock: Path,
  bun_sha256: Str,
  xsh_sha256: Str,
  xsh_revision: Str,
  cpu: Int,
  pairs: Int,
  measure: Bool,
}

# The frozen state of a campaign after `freeze`.
type Run = {
  options: Options,
  directory: Path,
  inputs: Path,
  manifest: List[corpus.Fixture],
  products: Map[List[Str]],
  oracles: reference.Oracles,
  frozen: Map[Bytes],
  budgets: Map[Int],
}

# What a campaign accumulates while it runs: validated headers by output
# digest and the tuning observations.
type Progress = {validated: Map[Map[Any]], tune: Map[List[Tuned]]}

# The level cost of one explicit level.
type Cost = {level: Int, cost: Float}

# A campaign after `freeze`, with the decoder streams in freeze order.
type Frozen = {trial: Run, progress: Progress, streams: List[Decoded]}

# One frozen stream that both products decode.
type Decoded = {fixture: Str, codec: Str, origin: Str, bytes: Int, sha256: Str}

# A finished product launch: its status, output and wall time.
type Launched = {code: Int, stdout: Bytes, stderr: Bytes, elapsed: Int}

# One observation of one product on one case.
type Observation = {output: Bytes, row: Map[Any], validated: Map[Map[Any]], wall_ns: Int?}

# The key of a stream, budget or tuning row.
pure key(parts: List[Str]) -> Str {
  parts.join("/")
}

## Writes `contents` to `file` with the publication mode and times that a
## file-mode case gives its input.
export proc timestamp_file(file: Path, contents: Bytes) -> Result[Unit, Error] {
  file.write(contents, mode: PUBLICATION_MODE)
  fs.set_times(file, atime_ns: PUBLICATION_ATIME_NS, mtime_ns: PUBLICATION_MTIME_NS)
}

## The mode and times of `file`, which must equal the input's: a product
## publishes its output with the input's mode and times.
export proc check_publication(file: Path) -> Result[Publication, Error] {
  let published = fs.stat(file)?
  let actual = Publication(mode: published.mode % 4096, atime_ns: published.atime_ns, mtime_ns: published.mtime_ns)
  let expected = Publication(mode: PUBLICATION_MODE, atime_ns: PUBLICATION_ATIME_NS, mtime_ns: PUBLICATION_MTIME_NS)
  guard actual == expected else {
    fail f"published mode, atime or mtime differs: expected ({expected.mode}, {expected.atime_ns}, {expected.mtime_ns}), got ({actual.mode}, {actual.atime_ns}, {actual.mtime_ns})"
  }

  Ok(actual)
}

## The summed median wall time of each explicit level whose every tuning row
## fits its file's budget, in level order. `tuning` names the tuning files,
## `budgets` is keyed `FILE/CODEC` and `tune` `PRODUCT/CODEC/LEVEL/FILE`.
export pure level_costs(
  product: Str,
  codec_name: Str,
  tuning: List[Str],
  budgets: Map[Int],
  tune: Map[List[Tuned]],
) -> Result[List[Cost], Error] {
  let costs = collect {
    for level in LEVELS[codec_name] {
      var total = 0.0
      var fits = true
      for name in tuning {
        let rows = tune.get(key([product, codec_name, f"{level}", name])) ?? []
        let budget = budgets.get(key([name, codec_name])) ?? 0
        let over = rows |> any { |row| row.output_bytes > budget }
        if rows.is_empty() or over {
          fits = false
          break
        }

        total += measure.median(rows |> map .wall_ns |> collect())?
      }

      yield Cost(level:, cost: total) when fits
    }
  }

  Ok(costs)
}

## The level that each product selects for each codec, keyed
## `PRODUCT/CODEC`: the cheapest level that fits every tuning file, the lower
## on a tie, or null when none fits.
export pure select(
  products: List[Str],
  tuning: List[Str],
  budgets: Map[Int],
  tune: Map[List[Tuned]],
) -> Result[Map[Int?], Error] {
  var selected: Map[Int?] = {}
  for product in products {
    for codec_name in CODECS {
      var best = null
      var lowest = 0.0
      for cost in level_costs(product, codec_name, tuning, budgets, tune)? {
        if best == null or cost.cost < lowest {
          best = cost.level
          lowest = cost.cost
        }
      }

      selected[key([product, codec_name])] = best
    }
  }

  Ok(selected)
}

# The cases of the tuning files (`held` false) or of the held-out files with
# the selected levels.
pure cases(manifest: List[corpus.Fixture], held: Bool, choices: Map[Int?]) -> List[Case] {
  collect {
    for fixture in manifest {
      if fixture.held_out == held {
        let name = fixture.name
        for codec_name in CODECS {
          let reference_level = REFERENCE_LEVEL[codec_name]
          var points = LEVELS[codec_name]
          if held {
            let chosen = collect {
              for product in report.PRODUCTS {
                let level = choices.get(key([product, codec_name])) ?? null
                yield level when level != null and level != reference_level
              }
            }
            points = [reference_level, @chosen] |> sort |> unique-by { |level| level } |> collect()
          }

          let labels = points |> map f"{.}" |> collect()
          for level in [@labels, "default"] {
            yield Case(fixture: name, codec: codec_name, action: "compress", mode: "stream", level:, source: "plain")
          }

          for source in ["reference", "xsh", "bun"] {
            yield Case(
              fixture: name,
              codec: codec_name,
              action: "decompress",
              mode: "stream",
              level: "default",
              source:,
            )
          }

          if name in ["mixed-logs", "source-package"] {
            for mode in ["file", "repeat-file"] {
              yield Case(
                fixture: name,
                codec: codec_name,
                action: "compress",
                mode:,
                level: f"{reference_level}",
                source: "plain",
              )
              yield Case(
                fixture: name,
                codec: codec_name,
                action: "decompress",
                mode:,
                level: "default",
                source: "reference",
              )
            }
          }

          if name == "tiny-recipe" and codec_name == "zstd" {
            for mode in ["file", "repeat-file"] {
              yield Case(
                fixture: name,
                codec: codec_name,
                action: "compress",
                mode:,
                level: f"{reference_level}",
                source: "plain",
              )
            }
          }

          if name == "mixed-logs" {
            for mode in ["buffer-stream", "repeat-buffer"] {
              yield Case(fixture: name, codec: codec_name, action: "compress", mode:, level: "default", source: "plain")
              yield Case(
                fixture: name,
                codec: codec_name,
                action: "decompress",
                mode:,
                level: "default",
                source: "reference",
              )
            }
          }

          if name == "mixed-logs" and codec_name == "zstd" {
            yield Case(
              fixture: name,
              codec: codec_name,
              action: "compress",
              mode: "stream",
              level: "applet-default",
              source: "plain",
            )
          }
        }
      }
    }
  }
}

# The durations of a repeated operation's stdout: one `INDEX<TAB>NS` line per
# completed call.
pure phases(stdout: Bytes) -> Result[List[Int], Error] {
  let text = stdout.utf8() ?? { |_| fail "invalid operation timing" }
  let lines = text.lines()
  let durations = collect {
    for index in range(lines.len()) {
      let fields = lines[index].split("\t")
      guard fields.len() == 2 else { fail "invalid operation timing" }
      let position = fields[0].parse_int() ?? { |_| fail "invalid operation timing" }
      let duration = fields[1].parse_int() ?? { |_| fail "invalid operation timing" }
      guard position == index and duration > 0 else { fail "invalid operation timing" }
      yield duration
    }
  }
  guard durations.len() == ITERATIONS else { fail "missing completed operations" }
  Ok(durations)
}

# The names of the entries directly under `directory`, sorted.
proc names(directory: Path) -> Result[List[Str], Error] {
  Ok(fs.children(directory)? |> map .name |> sort)
}

# Runs `program` with `arguments` and stdin from `stdin` within three minutes
# and returns its status, output and wall time. When `feed` is given, `dd`
# copies it into the FIFO `stdin` while the program runs; the clock starts
# after the feeder is started.
proc launch(program: Str, arguments: List[Str], stdin: Path, feed: Path?) -> Result[Launched, Error] {
  guard feed != null else {
    let start = time.monotonic()?
    let result = run.capture --bytes --timeout=180s $program @arguments < $stdin
    let elapsed = time.monotonic()? - start
    return Ok(Launched(code: result.status.shell_code()?, stdout: result.stdout, stderr: result.stderr, elapsed:))
  }
  let source = feed ?? stdin
  let feeder = spawn run dd if=$source of=$stdin bs=65536 status=none ?
  let start = time.monotonic()?
  let result = run.capture --bytes --timeout=180s $program @arguments < $stdin
  let elapsed = time.monotonic()? - start
  let _ = wait feeder
  Ok(Launched(code: result.status.shell_code()?, stdout: result.stdout, stderr: result.stderr, elapsed:))
}

# Runs one product on one case in a fresh working directory, checks its
# output, and returns the output and its ledger row. A stream case reads its
# input through a FIFO that `dd` fills; the clock spans the product only.
proc observe(
  trial: Run,
  validated: Map[Map[Any]],
  product: Str,
  case: Case,
  rss: Bool,
  timed: Bool,
) -> Result[Observation, Error] {
  let plain = fp"{trial.inputs}/{case.fixture}".read_bytes()?
  let data = if case.source == "plain" { plain } else { trial.frozen[key([case.fixture, case.codec, case.source])] }
  let repeats = case.mode.starts_with("repeat")
  let streaming = case.mode.ends_with("stream")
  let rss_file = fp"{trial.directory}/rss-kib"
  tempdir scratch at fp"{trial.directory}/observe" {
    let work = fp"{scratch}/work"
    work.mkdir()
    let input = fp"{work}/input"
    let output = fp"{work}/output"
    var operands = []
    var stdin = p"/dev/null"
    let feed = fp"{scratch}/stdin-data"
    if streaming {
      operands = ["-", "-"]
      feed.write(data)
      stdin = fp"{scratch}/stdin"
      fs.mkfifo(stdin, 0o600)
    } else {
      timestamp_file(input, data)
      output.write(b"old destination\n")
      operands = [f"{input}", f"{output}"]
    }

    if repeats {
      operands += [f"{ITERATIONS}"]
    }

    var argv = [@trial.products[product], case.mode, case.action, case.codec, case.level, @operands]
    if rss {
      rss_file.remove()
      argv = ["/usr/bin/time", "-f", "%M", "-o", f"{rss_file}", @argv]
    }

    let program = argv[0]
    let arguments = argv[1..]
    let module_path = f"{trial.options.xsh_source}/core"
    var launched: Launched? = null
    env (fresh_source.ENVIRONMENT) {
      env ({LC_ALL: "C", XSH_MODULE_PATH: module_path}) {
        cd (work) {
          launched = launch(program, arguments, stdin, if streaming { feed } else { null })?
        }
      }
    }
    guard let done = launched else { fail "the product did not run" }
    let code = done.code
    guard code == 0 and done.stderr.is_empty() else {
      let message = done.stderr[..500].utf8() ?? "a message that is not UTF-8"
      fail f"{product} {case.fixture} {case.codec} {case.action} {case.mode} {case.level} {case.source}: exit {code}, stderr {message}"
    }
    var result = b""
    var publication: Publication? = null
    if streaming {
      result = done.stdout
      guard names(work)?.is_empty() else { fail "stream created filesystem entries" }
    } else {
      guard names(work)? == ["input", "output"] and input.read_bytes()? == data else {
        fail "file operation modified input or left temporary files"
      }
      if case.mode != "repeat-buffer" {
        publication = check_publication(output)?
      }

      result = output.read_bytes()?
      guard repeats or done.stdout.is_empty() else { fail "unexpected file operation stdout" }
    }

    let durations = if repeats { phases(done.stdout)? } else { [] }
    var row: Map[Any] = {output_bytes: result.len(), output_sha256: result.sha256().hex()}
    if publication != null {
      row["publication"] = publication
    }

    var known = validated
    if case.action == "decompress" {
      guard result == plain else { fail "decompression differs from original bytes" }
    } else {
      let digest = key([case.fixture, case.codec, result.sha256().hex()])
      if ! (digest in known.keys()) {
        known[digest] = reference.validate(case.codec, result, plain, trial.oracles, trial.directory)?
      }

      let header = known[digest]
      row["header"] = header
      let explicit = case.level != "default" and ! ("buffer" in case.mode)
      if case.codec == "zstd" and (product == "xsh" or explicit) {
        guard (header.get("checksum") ?? false).require(Bool) else { fail "explicit checksum contract differs" }
      }
    }

    var wall = null
    if rss {
      row["rss_kib"] = rss_file.read_text()?.trim() as Int
    } else if timed {
      wall = done.elapsed
      row["wall_ns"] = done.elapsed
      if ! durations.is_empty() {
        row["first_ns"] = durations[0]
        row["warm_ns"] = durations[1..]
      }
    }

    Observation(output: result, row:, validated: known, wall_ns: wall)
  }
}

# `items` in reverse order.
pure reversed(items: List[Str]) -> List[Str] {
  collect {
    for index in range(items.len()) {
      yield items[items.len() - 1 - index]
    }
  }
}

# One ledger line: the kind, repetition, product and case, then the row.
proc ledger_line(kind: Str, rep: Int, product: Str, case: Case, row: Map[Any]) -> Result[Str, Error] {
  var line: Map[Any] = {
    kind: kind,
    rep: rep,
    product: product,
    fixture: case.fixture,
    codec: case.codec,
    action: case.action,
    mode: case.mode,
    level: case.level,
    source: case.source,
  }
  for name in row.keys() {
    line[name] = row[name]
  }

  Ok(json.encode(line)? + "\n")
}

# Appends `text` to the ledger.
proc append(ledger: Path, text: Str) {
  let _ = bytes.write_at(ledger, fs.stat(ledger)?.size, bytes.from_text(text))?
}

# Runs `cases` once for parity, or with a warmup, `pairs` alternating pairs
# and three dedicated RSS runs per product when `timed`, and appends each
# observation to the ledger.
proc series(trial: Run, progress: Progress, chosen: List[Case], ledger: Path, timed: Bool) -> Result[Progress, Error] {
  var validated = progress.validated
  var tune = progress.tune
  for case in chosen {
    let products = if "buffer" in case.mode { ["bun"] } else { report.PRODUCTS }
    let reps = if timed { trial.options.pairs + 1 } else { 1 }
    for rep in range(reps) {
      let order = if rep % 2 == 0 { products } else { reversed(products) }
      for product in order {
        let seen = observe(trial, validated, product, case, false, timed)?
        validated = seen.validated
        let kind = if ! timed { "parity" } else if rep == 0 { "warmup" } else { "sample" }
        append(ledger, ledger_line(kind, rep, product, case, seen.row)?)
        let numbered = case.level.parse_int() is Ok(_)
        if rep > 0 and case.mode == "stream" and case.action == "compress" and numbered and seen.wall_ns != null {
          let slot = key([product, case.codec, case.level, case.fixture])
          tune[slot] = (tune.get(slot) ?? []) + [Tuned(output_bytes: seen.output.len(), wall_ns: seen.wall_ns)]
        }
      }
    }

    if timed {
      for rep in range(3) {
        let order = if rep % 2 == 0 { products } else { reversed(products) }
        for product in order {
          let seen = observe(trial, validated, product, case, true, true)?
          validated = seen.validated
          append(ledger, ledger_line("rss", rep, product, case, seen.row)?)
        }
      }
    }
  }

  Ok(Progress(validated:, tune:))
}

# Freezes each file's reference stream, size budgets and each product's
# default stream, validating every reference stream independently.
proc freeze(initial: Run) -> Result[Frozen, Error] {
  var trial = initial
  var progress = Progress(validated: {}, tune: {})
  let streams: List[Decoded] = collect {
    for fixture in trial.manifest {
      let file = fp"{trial.inputs}/{fixture.name}"
      let plain = file.read_bytes()?
      for codec_name in CODECS {
        let encoded = reference.reference_stream(codec_name, file, trial.oracles, trial.directory)?
        let _ = reference.validate(codec_name, encoded, plain, trial.oracles, trial.directory)?
        trial.frozen[key([fixture.name, codec_name, "reference"])] = encoded
        yield Decoded(
          fixture: fixture.name,
          codec: codec_name,
          origin: "reference",
          bytes: encoded.len(),
          sha256: encoded.sha256().hex(),
        )
        var standard = encoded
        if codec_name == "zstd" {
          standard = reference.checked([f"{trial.options.zstd}", "-q", "-T1", "-3", "--check", "-c", f"{file}"])?
        }

        trial.budgets[key([fixture.name, codec_name])] = (standard.len() * 105 + 99) / 100 + 32
        let case = Case(
          fixture: fixture.name,
          codec: codec_name,
          action: "compress",
          mode: "stream",
          level: "default",
          source: "plain",
        )
        for product in report.PRODUCTS {
          let seen = observe(trial, progress.validated, product, case, false, false)?
          progress = Progress(validated: seen.validated, tune: progress.tune)
          trial.frozen[key([fixture.name, codec_name, product])] = seen.output
          yield Decoded(
            fixture: fixture.name,
            codec: codec_name,
            origin: product,
            bytes: seen.output.len(),
            sha256: seen.output.sha256().hex(),
          )
        }
      }
    }
  }

  Ok(Frozen(trial:, progress:, streams:))
}

# Runs `perf-gate-ready -1`, keeps its output in `NAME.log` and returns its
# status.
proc readiness(out: Path, name: Str) -> Result[Int, Error] {
  let check = run.capture --bytes perf-gate-ready -1
  fp"{out}/{name}.log".write(bytes.concat([check.stdout, check.stderr]))
  check.status.shell_code()
}

# The path, SHA-256 and size of an executable.
proc identity(binary: Path) -> Result[Map[Any], Error] {
  Ok({path: f"{binary}", sha256: hash.sha256(binary)?.hex(), bytes: fs.stat(binary)?.size})
}

# The trimmed stdout of a command that must succeed.
proc text_of(argv: List[Str]) -> Result[Str, Error] {
  Ok((reference.checked(argv)?.utf8()?).trim())
}

# The timed part of a campaign: tuning series, level selection and the
# held-out series.
proc measured(trial: Run, start: Progress, ledger: Path, primary: List[Case]) {
  process.set_affinity(0, [trial.options.cpu])
  var progress = series(trial, start, primary, ledger, true)?
  let tuning = trial.manifest |> where ! .held_out |> map .name |> collect()
  let choices = select(report.PRODUCTS, tuning, trial.budgets, progress.tune)?
  var written: Map[Map[Int?]] = {
    product: {gzip: choices[key([product, "gzip"])], zstd: choices[key([product, "zstd"])]}
    for product in report.PRODUCTS
  }
  measure.write_json(fp"{trial.options.out}/choices.json", written)
  let held = cases(trial.manifest, true, choices)
  progress = series(trial, progress, held, ledger, false)?
  let _ = series(trial, progress, held, ledger, true)?
}

# Runs the whole campaign into the new directory `options.out`.
proc campaign(options: Options, here: Path) {
  options.out.mkdir()
  let tools = {
    bun: identity(options.bun)?,
    xsh: identity(options.xsh)?,
    ruzstd: identity(options.ruzstd)?,
    zstd: identity(options.zstd)?,
    gzip: identity(options.gzip)?,
  }
  guard hash.sha256(options.bun)?.hex() == options.bun_sha256 and hash.sha256(options.xsh)?.hex() == options.xsh_sha256 else {
    fail "selected product digest differs from expected product"
  }
  let source = f"{options.xsh_source}"
  let revision = text_of(["git", "-C", source, "rev-parse", "HEAD"])?
  guard revision == options.xsh_revision else { fail "XSH source checkout differs from the requested product revision" }
  let marker = fp"{options.xsh.parent()}/revision"
  var product_revision = null
  if marker.exists() and marker.is_file() {
    product_revision = marker.read_text()?.trim()
  }

  guard product_revision == null or product_revision == options.xsh_revision else {
    fail "XSH product revision marker differs from the requested product revision"
  }
  let core_tree = text_of(["git", "-C", source, "rev-parse", "HEAD:core"])?
  guard reference.checked(["git", "-C", source, "status", "--porcelain", "--", "core"])?.is_empty() else {
    fail "matching core source has local changes"
  }
  var cpu_data = ""
  env ({LC_ALL: "C"}) {
    cpu_data = text_of(["lscpu"])?
  }
  let libc = run.capture --bytes ldd --version
  let scripts = [
    "xsh/adapter.xsh",
    "bun/adapter.mjs",
    "corpus.xsh",
    "reference.xsh",
    "report.xsh",
    "campaign.xsh",
    "shootout.xsh",
  ]
  var digests = {script: hash.sha256(fp"{here}/{script}")?.hex() for script in scripts}
  measure.write_json(
    fp"{options.out}/identity.json",
    {
      tools,
      xsh_revision: revision,
      xsh_product_revision: product_revision,
      xsh_product_revision_marker: if product_revision == null { null } else { f"{marker}" },
      core_git_tree: core_tree,
      system: text_of(["uname", "-s"])?,
      kernel: text_of(["uname", "-r"])?,
      machine: text_of(["uname", "-m"])?,
      lscpu: cpu_data + "\n",
      os_release: p"/etc/os-release".read_text()?,
      host_libc: (bytes.concat([libc.stdout, libc.stderr]).utf8() ?? "").trim(),
      publication_input: {mode: "0640", atime: PUBLICATION_ATIME_NS / 1000000000, mtime: PUBLICATION_MTIME_NS / 1000000000},
      affinity: process.affinity()? |> sort,
      cpu: options.cpu,
      pairs: options.pairs,
      scripts: digests,
    },
  )
  let window = core_bench.window(options.lock)?
  tempdir directory at fp"{options.out}/run" {
    let original = process.affinity()?
    process.set_affinity(0, [options.cpu])
    let inputs = fp"{directory}/inputs"
    let manifest = corpus.materialize(inputs, options.xsh_source, options.laputa)?
    let products: Map[List[Str]] = {
      xsh: [f"{options.xsh}", f"{here}/xsh/adapter.xsh", "--"],
      bun: [f"{options.bun}", f"{here}/bun/adapter.mjs"],
    }
    let frozen = freeze(
      Run(
        options:,
        directory:,
        inputs:,
        manifest:,
        products:,
        oracles: reference.Oracles(gzip: options.gzip, ruzstd: options.ruzstd),
        frozen: {},
        budgets: {},
      ),
    )?
    let trial = frozen.trial
    var fixtures: Map[corpus.Fact] = {}
    var budgets: Map[Map[Int]] = {}
    for fixture in manifest {
      fixtures[fixture.name] = corpus.Fact(sha256: fixture.sha256, bytes: fixture.bytes, held_out: fixture.held_out)
      budgets[fixture.name] = {
        gzip: trial.budgets[key([fixture.name, "gzip"])],
        zstd: trial.budgets[key([fixture.name, "zstd"])],
      }
    }

    measure.write_json(
      fp"{options.out}/inputs.json",
      {fixtures, decoder_streams: frozen.streams, size_budgets: budgets},
    )
    let ledger = fp"{options.out}/samples.jsonl"
    let _ = bytes.write_at(ledger, 0, b"", create: true)?
    let primary = cases(manifest, false, {})
    let progress = series(trial, frozen.progress, primary, ledger, false)?
    if ! options.measure {
      let _ = series(trial, progress, cases(manifest, true, {}), ledger, false)?
      process.set_affinity(0, original)
    } else {
      process.set_affinity(0, original)
      let before = readiness(options.out, "ready-start")?
      guard before == 0 else { fail f"host unavailable for timing (status {before}); parity recorded" }
      let outcome = measured(trial, progress, ledger, primary)
      process.set_affinity(0, original)
      let after = readiness(options.out, "ready-end")?
      measure.write_json(fp"{options.out}/readiness.json", {start: before, end: after})
      outcome?
      guard after == 0 else { fail f"host became busy (status {after}); unqualified samples retained" }
      measure.write_json(fp"{options.out}/complete.json", {repetitions: options.pairs, rss_repetitions: 3})
    }
  }
  let _ = window
}

# `value` as an absolute path against the working directory.
proc absolute(value: Str) -> Result[Path, Error] {
  if value.starts_with("/") { Ok(fp"{value}") } else { Ok(fp"{fs.cwd()?}/{value}") }
}

# The parsed command line, or a usage message.
proc parse(argv: List[Str]) -> Result[Options, Error] {
  var values: Map[Str] = {}
  var measuring = false
  var index = 0
  while index < argv.len() {
    let option = argv[index]
    if option == "--measure" {
      measuring = true
      index += 1
      continue
    }

    guard option.starts_with("--") and index + 1 < argv.len() else { fail f"unexpected argument: {option}" }
    values[option[2..]] = argv[index + 1]
    index += 2
  }

  let required = [
    "bun",
    "xsh",
    "xsh-source",
    "laputa",
    "ruzstd",
    "zstd",
    "gzip",
    "out",
    "lock",
    "bun-sha256",
    "xsh-sha256",
    "xsh-revision",
    "cpu",
  ]
  for name in required {
    guard values.get(name) is Ok(_) else { fail f"the following argument is required: --{name}" }
  }

  for name in values.keys() {
    guard name in required or name == "pairs" else { fail f"unrecognized argument: --{name}" }
  }

  let pairs = (values.get("pairs") ?? "7") as Int
  guard pairs >= 5 else { fail "at least five matched pairs required" }
  let core = values["cpu"] as Int
  guard core in process.affinity()? else { fail "requested CPU outside allowed set" }
  Ok(
    Options(
      bun: absolute(values["bun"])?,
      xsh: absolute(values["xsh"])?,
      xsh_source: absolute(values["xsh-source"])?,
      laputa: absolute(values["laputa"])?,
      ruzstd: absolute(values["ruzstd"])?,
      zstd: absolute(values["zstd"])?,
      gzip: absolute(values["gzip"])?,
      out: absolute(values["out"])?,
      lock: absolute(values["lock"])?,
      bun_sha256: values["bun-sha256"],
      xsh_sha256: values["xsh-sha256"],
      xsh_revision: values["xsh-revision"],
      cpu: core,
      pairs:,
      measure: measuring,
    ),
  )
}

## Parses `argv`, prints usage for help or a refused command line and exits 2
## or 0, and otherwise runs the campaign.
export proc entry(argv: List[Str]) -> Result[Unit, Error] {
  if argv.is_empty() or argv[0] in ["-h", "--help"] {
    print $USAGE
    let interrupts = core_bench.INTERRUPT_HELP
    print $interrupts
    exit if argv.is_empty() { 2 } else { 0 }
  }

  let options = parse(argv) ?? { |problem|
    eprint $USAGE
    eprint f"shootout.xsh: error: {problem.message}"
    exit 2
  }
  let here = process.script_path()?.parent()
  campaign(options, if f"{here}".starts_with("/") { here } else { fp"{fs.cwd()?}/{here}" })
}
