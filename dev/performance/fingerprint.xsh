##! Measure ownership fingerprinting and confined per-file hashing (XSH-241).
##!
##! Generates fixtures under scratch, computes every expected output with the
##! independent oracle in `fingerprint_oracle.xsh` before timing, then runs each
##! row in rotating order under `perf stat -e instructions:u` and
##! `/usr/bin/time`. Every run must exit 0, write nothing to stderr and print
##! the oracle's exact output. Rows:
##!
##! - `oracle-tree`, `oracle-manifest`: the oracle itself (`find`, `stat`,
##!   `readlink`, `cat` and `sha256sum` driven by XSH) doing the same work.
##! - `path-hash`: `hash.sha256(path)` over the same regular files, the native
##!   64 KiB reader with no traversal.
##! - `spool`: usr's shape, every header and body copied into a scratch spool
##!   that is then hashed by path.
##! - `confined-read`: Laputa's shape, each file read whole through `FsRoot`.
##! - `stream`: usr's fingerprint as one `hash.digest_stream` over a producer
##!   that yields headers and delegates `FsRoot.read_chunks` bodies.
##! - `confined-stream`: Laputa's manifest with each file hashed by
##!   `hash.digest_stream(root.read_chunks(rel)?, "sha256")`.
##!
##! The checkout is the working directory: the measured programs, the oracle
##! entry and `.work/tmp` are found below it.

use performance.fingerprint_oracle as oracle

## A failed run, a fixture the oracle cannot follow, or a refused command line.
export error FingerprintError = Mismatch | Usage

## One generated fixture: its shape name and its root.
export type Fixture = {shape: Str, root: Path}

## One measured row on one fixture with its oracle output and byte accounting.
export type Case = {shape: Str, row: Str, argv: List[Str], expected: Bytes, logical_bytes: Int, header_bytes: Int}

## The counters of one run.
export type Sample = {instructions: Int, cpu: Float, wall: Float, peak_rss_kib: Int, spooled: Int, scratch_written: Int, scratch_apparent: Int, scratch_allocated: Int}

## The medians of a row's samples.
export type Median = {instructions: Float, cpu: Float, wall: Float, peak_rss_kib: Float, spooled: Float, scratch_written: Float, scratch_apparent: Float, scratch_allocated: Float}

## A measured row: its samples and their medians.
export type Row = {shape: Str, row: Str, logical_bytes: Int, samples: List[Sample], median: Median}

## Every measured row and the witnesses that followed the oracle.
export type Measurement = {rows: List[Row], witnesses: List[Str]}

## The parsed command line.
export type Options = {xsh: Path, repeats: Int, shapes: List[Str], rows: List[Str], json: Path?}

## Bytes in a mebibyte.
export const MIB = 1048576
## Files in the many-files shape.
export const MANY_FILES = 2400
## Directories the many-files shape spreads its files over.
export const MANY_DIRS = 24
## Shapes with a payload, in measurement order.
export const PAYLOAD_SHAPES = ["single-16", "single-150", "many-2400"]
## Every fixture shape, in measurement order.
export const SHAPES = ["single-16", "single-150", "many-2400", "metadata", "sparse"]
## Rows that print one tree fingerprint.
export const TREE_ROWS = ["oracle-tree", "spool", "stream"]
## Rows that print a manifest or per-file digests.
export const MANIFEST_ROWS = ["oracle-manifest", "path-hash", "confined-read", "confined-stream"]
## Every row, in measurement order.
export const ROWS = ["oracle-tree", "spool", "stream", "oracle-manifest", "path-hash", "confined-read", "confined-stream"]
## Peak RSS growth from the 16 MiB to the 150 MiB file that counts as material.
export const RSS_GROWTH_KIB = 65536
## The consumer rows the XSH-241 conditions judge.
export const CONSUMER_ROWS = ["spool", "confined-read", "stream", "confined-stream"]
## The mutations the witness run applies to the metadata tree, in order.
export const WITNESSES = ["mode", "content", "link target"]

const BLOCK_SIZE = 65536
const PROGRAMS = "dev/performance/fingerprint"
const ORACLE_ENTRY = "dev/performance/cli/fingerprint.xsh"

## The usage text of the command-line entry.
export const USAGE = """usage: fingerprint.xsh [-h] [--xsh XSH] [--repeats REPEATS]
                       [--shape {single-16,single-150,many-2400,metadata,sparse}]
                       [--row {oracle-tree,spool,stream,oracle-manifest,path-hash,confined-read,confined-stream}]
                       [--json JSON]"""

## The `-h` text after the usage: purpose and options, as the argparse entry printed them.
export const HELP = """
Measure ownership fingerprinting and confined per-file hashing (XSH-241).

Rows: oracle-tree and oracle-manifest (the external-tool oracle), path-hash,
spool, confined-read, stream and confined-stream; see the module
documentation of performance.fingerprint. Run it from the checkout.

options:
  -h, --help            show this help message and exit
  --xsh XSH
  --repeats REPEATS
  --shape {single-16,single-150,many-2400,metadata,sparse}
                        select a fixture, repeatable
  --row {oracle-tree,spool,stream,oracle-manifest,path-hash,confined-read,confined-stream}
                        select a row, repeatable
  --json JSON           write the samples and medians
"""

## The oracle mode's usage text.
export const ORACLE_USAGE = "usage: fingerprint.xsh oracle tree ROOT [--sparse] | oracle manifest ROOT | oracle files PATH..."

pure payload_mib(shape: Str) -> Int {
  if shape == "single-16" { 16 } else { 150 }
}

## The 64 KiB block `bytes(range(256)) * 256` rotated left by `rotate` bytes.
export proc block(rotate: Int) -> Result[Bytes, Error] {
  let line = bytes.from_ints([index for index in range(256)])?
  let whole = bytes.concat([line for _ in range(256)])
  bytes.concat([whole.slice(rotate), whole.slice(0, length: rotate)])
}

proc write_file(file: Path, blocks: Int, rotate: Int, mode: Int) [fs, error] {
  let piece = block(rotate)?
  file.write(bytes.concat([piece for _ in range(blocks)]), mode:)
}

proc metadata_tree(root: Path) [fs, error] {
  fp"{root}/bin".mkdir()
  write_file(fp"{root}/bin/tool", 1, 1, 0o755)
  write_file(fp"{root}/bin/setuid", 1, 2, 0o4755)
  fp"{root}/etc/app/conf.d".mkdir()
  fp"{root}/etc/app/config".write("key = value\n", mode: 0o640)
  fp"{root}/etc/app/empty".write("", mode: 0o600)
  fp"{root}/etc/app/conf.d".chmod(0o2750)
  fp"{root}/share/empty-dir".mkdir()
  fp"{root}/share/sticky".mkdir()
  fp"{root}/share/sticky".chmod(0o1777)
  fp"{root}/share/README".write("readme\n", mode: 0o444)
  fp"{root}/link-internal".symlink(to: p"etc/app/config")
  fp"{root}/link-dangling".symlink(to: p"missing/target")
  fp"{root}/link-outside".symlink(to: p"/etc/hostname")
  for directory in [root, fp"{root}/bin", fp"{root}/etc", fp"{root}/etc/app", fp"{root}/share", fp"{root}/share/empty-dir"] {
    directory.chmod(0o755)
  }
}

## Create each selected fixture below `scratch`, in the order given.
export proc generate(scratch: Path, shapes: List[Str]) -> Result[List[Fixture], Error] {
  collect {
    for shape in shapes {
      let root = fp"{scratch}/{shape}"
      if shape == "sparse" {
        root.write("")
        root.truncate(64 * MIB)
        root.chmod(0o644)
      } else {
        root.mkdir()
        if shape == "metadata" {
          metadata_tree(root)
        } else if shape == "many-2400" {
          for index in range(MANY_FILES) {
            let directory = fp"{root}/d{pad(index % MANY_DIRS, 2)}"
            directory.mkdir()
            write_file(fp"{directory}/f{pad(index, 4)}", 1, index % 256, if index % 7 == 0 { 0o755 } else { 0o644 })
          }
          for child in fs.children(root)? {
            child.path.chmod(0o755)
          }
        } else {
          write_file(fp"{root}/payload", payload_mib(shape) * MIB / BLOCK_SIZE, 0, 0o644)
        }
        root.chmod(0o755)
      }
      yield Fixture(shape:, root:)
    }
  }
}

pure pad(value: Int, width: Int) -> Str {
  var text = f"{value}"
  while text.byte_len() < width {
    text = "0" + text
  }
  text
}

proc kind_of(item: Path) [fs, error] -> Result[Str] {
  fs.stat(item, follow_symlinks: false)?.kind
}

## The regular files of a fixture, sorted by their full path bytes; a regular file root is its own list.
export proc regular_files(root: Path) -> Result[List[Path], Error] {
  return [root] when kind_of(root)? == "file"
  fs.walk(root, gitignore: false, stat: false, hidden: true)?
    |> where .kind == "file"
    |> map .path
    |> sort-by { f"{.}" }
}

proc size_sum(files: List[Path]) [fs, error] -> Result[Int] {
  var total = 0
  for file in files {
    total += fs.stat(file, follow_symlinks: false)?.size
  }
  total
}

## Build each row with its oracle output and byte accounting, outside timing.
export proc cases(xsh: Path, fixtures: List[Fixture], scratch: Path, rows: List[Str], checkout: Path) -> Result[List[Case], Error] {
  let home = path.absolute(checkout)?
  let program = fp"{home}/{PROGRAMS}"
  let entry = f"{home}/{ORACLE_ENTRY}"
  collect {
    for fixture in fixtures {
      let {shape, root, ..} = fixture
      let sparse = shape == "sparse"
      let is_dir = kind_of(root)? == "dir"
      let tree = oracle.tree_fingerprint(root, sparse:)?
      let tree_expected = bytes.from_text(tree.digest + "\n")
      let files = regular_files(root)?
      let body_bytes = if sparse { 0 } else { size_sum(files)? }
      let headers = tree.logical - body_bytes
      let kind = if sparse { "S" } else if is_dir { "D" } else { "F" }
      let manifest_rows = rows |> where { |row| row in ["oracle-manifest", "confined-read", "confined-stream"] }
      let wants_manifest = is_dir and !sparse and !manifest_rows.is_empty()
      let listed = if wants_manifest { oracle.manifest(root)? } else { "" }
      let manifest = bytes.from_text(listed)
      for row in rows {
        if row == "oracle-tree" {
          let argv = [f"{xsh}", entry, "--", "oracle", "tree", f"{root}", @if sparse { ["--sparse"] } else { [] }]
          yield Case(shape:, row:, argv:, expected: tree_expected, logical_bytes: tree.logical, header_bytes: 0)
        } else if row == "spool" {
          yield Case(shape:, row:, argv: [f"{xsh}", f"{program}/spool.xsh", "--", f"{root}", kind, f"{scratch}"], expected: tree_expected, logical_bytes: tree.logical, header_bytes: headers)
        } else if row == "stream" {
          yield Case(shape:, row:, argv: [f"{xsh}", f"{program}/stream.xsh", "--", f"{root}", kind], expected: tree_expected, logical_bytes: tree.logical, header_bytes: 0)
        } else if sparse {
          continue
        } else if row == "oracle-manifest" and is_dir {
          yield Case(shape:, row:, argv: [f"{xsh}", entry, "--", "oracle", "manifest", f"{root}"], expected: manifest, logical_bytes: body_bytes, header_bytes: 0)
        } else if row in ["confined-read", "confined-stream"] and is_dir {
          yield Case(shape:, row:, argv: [f"{xsh}", f"{program}/{row}.xsh", "--", f"{root}"], expected: manifest, logical_bytes: body_bytes, header_bytes: 0)
        } else if row == "path-hash" {
          let digests = oracle.file_digests(files)?
          yield Case(shape:, row:, argv: [f"{xsh}", f"{program}/path-hash.xsh", "--", @[f"{file}" for file in files]], expected: bytes.from_text(digests), logical_bytes: body_bytes, header_bytes: 0)
        }
      }
    }
  }
}

proc scratch_usage(scratch: Path) [fs, error] -> Result[List[Int]] {
  var apparent = 0
  var allocated = 0
  var spooled = 0
  for child in fs.children(scratch, ordered: true)? {
    let info = fs.stat(child.path, follow_symlinks: false)?
    apparent += info.size
    allocated += info.blocks_512 * 512
    spooled = info.size when child.name == "fingerprint"
  }
  [spooled, apparent, allocated]
}

pure digits_only(text: Str) -> Bool {
  return false when text.is_empty()
  for index in range(text.byte_len()) {
    let code = text.byte_at(index) ?? 0
    return false when code < 48 or code > 57
  }
  true
}

pure quoted(data: Bytes) -> Str {
  let head = data.slice(0, length: if data.len() < 300 { data.len() } else { 300 })
  let text = head.utf8() ?? "<binary>"
  f"'{text}'"
}

## Run one case once and return its counters; fail if it misses the oracle.
export proc run_case(case: Case, scratch: Path, work: Path, timeout: Int = 600) -> Result[Sample, Error] {
  for child in fs.children(scratch)? {
    child.path.remove()
  }
  let stat = fp"{work}/perf.csv"
  let timing = fp"{work}/time.txt"
  let command = case.argv
  let limit = timeout * 1s
  let done = cd (work) {
    env ({XSH_PREPARED_CACHE: "off"}) {
      run.capture --bytes --timeout=limit perf stat "-x," -e "instructions:u" -o $stat -- /usr/bin/time -f "%e %U %S %M" -o $timing -- @command
    }?
  }?
  let code = done.status.exit_code() ?? -1
  let matches = done.stdout == case.expected
  if code != 0 or !done.stderr.is_empty() or !matches {
    let verdict = if matches { "True" } else { "False" }
    return Err(FingerprintError.Mismatch(f"{case.shape}/{case.row}: exit {code}, stderr {quoted(done.stderr)}, stdout matches oracle: {verdict}"))
  }
  var instructions = null
  for line in stat.lines()? {
    let fields = line.split(",")
    if fields.len() > 2 and fields[2].starts_with("instructions:u") and digits_only(fields[0]) {
      instructions = fields[0] as Int
    }
  }
  guard let counted = instructions else {
    return Err(FingerprintError.Mismatch("perf stat reported no user instructions"))
  }
  let times = timing.read_text()?.words()
  return Err(FingerprintError.Mismatch(f"unreadable /usr/bin/time output: {times.join(" ")}")) when times.len() != 4
  let usage = scratch_usage(scratch)?
  let spooled = usage[0]
  Sample(
    instructions: counted,
    cpu: times[1] as Float + times[2] as Float,
    wall: times[0] as Float,
    peak_rss_kib: times[3] as Int,
    spooled:,
    scratch_written: if spooled != 0 { spooled + case.header_bytes } else { 0 },
    scratch_apparent: usage[1],
    scratch_allocated: usage[2],
  )
}

proc mutate(name: Str, root: Path) [fs, error] {
  if name == "mode" {
    fp"{root}/share/README".chmod(0o644)
  } else if name == "content" {
    fp"{root}/etc/app/config".write("key = other\n")
  } else {
    fp"{root}/link-internal".remove()
    fp"{root}/link-internal".symlink(to: p"etc/app/empty")
  }
}

## Change one mode, one file's content and one link target; every consumer row must follow the oracle.
export proc witness(xsh: Path, rows: List[Str], base: Path, checkout: Path) -> Result[List[Str], Error] {
  let spool = fp"{base}/witness-spool"
  let work = fp"{base}/witness-work"
  for directory in [spool, work, fp"{base}/witness"] {
    directory.mkdir()
  }
  let fixtures = generate(fp"{base}/witness", ["metadata"])?
  let selected = rows |> where { |row| row in CONSUMER_ROWS }
  var previous = {case.row: case.expected for case in cases(xsh, fixtures, spool, selected, checkout)?}
  let passed: List[Str] = collect {
    for name in WITNESSES {
      mutate(name, fixtures[0].root)
      for case in cases(xsh, fixtures, spool, selected, checkout)? {
        if previous.get(case.row)? == case.expected {
          return Err(FingerprintError.Mismatch(f"{name} witness does not change the {case.row} oracle"))
        }
        let _ = run_case(case, spool, work)?
        previous[case.row] = case.expected
        yield f"{name}/{case.row}"
      }
    }
  }
  passed
}

## The median of a nonempty list, the mean of the middle pair for an even count.
export pure median(values: List[Float]) -> Float {
  var ordered = []
  for value in values {
    var at = ordered.len()
    while at > 0 and ordered[at - 1] > value {
      at -= 1
    }
    ordered = [@ordered[0..at], value, @ordered[at..]]
  }
  let middle = ordered.len() / 2
  if ordered.len() % 2 == 1 { ordered[middle] } else { (ordered[middle - 1] + ordered[middle]) / 2.0 }
}

pure summarize(samples: List[Sample]) -> Median {
  Median(
    instructions: median([sample.instructions.float() for sample in samples]),
    cpu: median([sample.cpu for sample in samples]),
    wall: median([sample.wall for sample in samples]),
    peak_rss_kib: median([sample.peak_rss_kib.float() for sample in samples]),
    spooled: median([sample.spooled.float() for sample in samples]),
    scratch_written: median([sample.scratch_written.float() for sample in samples]),
    scratch_apparent: median([sample.scratch_apparent.float() for sample in samples]),
    scratch_allocated: median([sample.scratch_allocated.float() for sample in samples]),
  )
}

## Witness, generate, run each shape's rows in rotating order and summarize; scratch lives below `checkout/.work/tmp`.
export proc measure(xsh: Path, shapes: List[Str], rows: List[Str], repeats: Int, checkout: Path) -> Result[Measurement, Error] {
  let scratch_root = fp"{checkout}/.work/tmp"
  scratch_root.mkdir()
  let temp = fs.tempdir_in(scratch_root)?
  let base = temp.host_path()?
  fp"{base}/fixtures".mkdir()
  let spool = fp"{base}/spool"
  let work = fp"{base}/work"
  spool.mkdir()
  work.mkdir()
  let witnessed = if "metadata" in shapes { witness(xsh, rows, base, checkout)? } else { [] }
  let fixtures = generate(fp"{base}/fixtures", shapes)?
  let selected = cases(xsh, fixtures, spool, rows, checkout)?
  var samples: Map[List[Sample]] = {}
  for shape in shapes {
    let batch = selected |> where .shape == shape
    continue when batch.is_empty()
    for index in range(repeats + 1) {
      let offset = index % batch.len()
      for case in batch[offset..] + batch[0..offset] {
        let sample = run_case(case, spool, work)?
        if index != 0 {
          let key = f"{case.shape}\t{case.row}"
          samples[key] = (samples.get(key) ?? []) + [sample]
        }
      }
    }
  }
  let out = collect {
    for case in selected {
      let taken = samples.get(f"{case.shape}\t{case.row}") ?? []
      yield Row(shape: case.shape, row: case.row, logical_bytes: case.logical_bytes, samples: taken, median: summarize(taken))
    }
  }
  fp"{base}/fixtures".remove()
  Measurement(rows: out, witnesses: witnessed)
}

pure lookup(by: Map[Median], key: Str) -> Median? {
  if let Ok(found) = by.get(key) {
    found
  } else {
    null
  }
}

## Apply the XSH-241 materiality rules and return the conditions that hold.
export pure decide(results: List[Row]) -> List[Str] {
  let by: Map[Median] = {[f"{row.shape}\t{row.row}"]: row.median for row in results}
  let held: List[Str] = collect {
    for shape in PAYLOAD_SHAPES {
      let floor = lookup(by, f"{shape}\tpath-hash")
      for consumer in CONSUMER_ROWS {
        let row = lookup(by, f"{shape}\t{consumer}")
        if floor != null and row != null and row.instructions >= 1.5 * floor.instructions {
          yield f"{shape}/{consumer}: {(row.instructions / floor.instructions).format(precision: 2)}x native path-hash instructions"
        }
      }
    }

    for consumer in CONSUMER_ROWS {
      let small = lookup(by, f"single-16\t{consumer}")
      let large = lookup(by, f"single-150\t{consumer}")
      if small != null and large != null and large.peak_rss_kib - small.peak_rss_kib > RSS_GROWTH_KIB.float() {
        yield f"{consumer}: peak RSS {number(small.peak_rss_kib)} KiB at 16 MiB, {number(large.peak_rss_kib)} KiB at 150 MiB"
      }
    }

    for row in results {
      if row.shape in PAYLOAD_SHAPES and row.median.spooled >= row.logical_bytes.float() {
        yield f"{row.shape}/{row.row}: spooled {number(row.median.spooled)} bytes for {row.logical_bytes} logical"
      }
    }
  }
  held
}

pure number(value: Float) -> Str {
  let whole = whole_part(value)
  if whole.float() == value { f"{whole}" } else { f"{value}" }
}

pure whole_part(value: Float) -> Int {
  value.floor() ?? 0
}

## `value` with comma thousands separators, as Python's `{:,}` writes it.
export pure commas(value: Int) -> Str {
  let negative = value < 0
  var digits = f"{if negative { -value } else { value }}"
  var out = ""
  while digits.byte_len() > 3 {
    let cut = digits.byte_len() - 3
    out = "," + digits.byte_slice(cut) + out
    digits = digits.byte_slice(0, length: cut)
  }
  (if negative { "-" } else { "" }) + digits + out
}

## The Markdown table of the medians, one line per row.
export pure table(results: List[Row]) -> Str {
  var lines = [
    "| Shape | Row | Instructions | CPU s | Peak RSS KiB | Logical bytes hashed | Scratch written | Scratch allocated |",
    "|---|---|---:|---:|---:|---:|---:|---:|",
  ]
  for row in results {
    let middle = row.median
    lines += [
      f"| {row.shape} | {row.row} | {commas(whole_part(middle.instructions))} | {middle.cpu.format(precision: 2)} | {commas(whole_part(middle.peak_rss_kib))} | {commas(row.logical_bytes)} | {commas(whole_part(middle.scratch_written))} | {commas(whole_part(middle.scratch_allocated))} |",
    ]
  }
  lines.join("\n")
}

pure choices(values: List[Str]) -> Str {
  [f"'{value}'" for value in values].join(", ")
}

## Parse the harness options like the Python argparse entry; a refusal carries argparse's message.
export pure parse_args(argv: List[Str], checkout: Path) -> Result[Options, FingerprintError] {
  var xsh = fp"{checkout}/target/x86_64-unknown-linux-musl/verification/xsh"
  var repeats = 3
  var shapes = []
  var rows = []
  var json_path = null
  var extra = []
  var index = 0
  while index < argv.len() {
    let word = argv[index]
    index += 1
    var name = word
    var value = null
    if word.starts_with("--") and "=" in word {
      let parts = word.split("=", maxsplit: 1)
      name = parts[0]
      value = parts[1]
    }
    if name not in ["--xsh", "--repeats", "--shape", "--row", "--json"] {
      extra += [word]
      continue
    }
    if value == null {
      if index >= argv.len() or (argv[index].starts_with("-") and argv[index] != "-") {
        fail .Usage(f"argument {name}: expected one argument")
      }
      value = argv[index]
      index += 1
    }
    let given = value ?? ""
    if name == "--xsh" {
      xsh = fp"{given}"
    } else if name == "--repeats" {
      guard let parsed = given.parse_int() else {
        fail .Usage(f"argument --repeats: invalid int value: '{given}'")
      }
      repeats = parsed
    } else if name == "--shape" {
      if given not in SHAPES {
        fail .Usage(f"argument --shape: invalid choice: '{given}' (choose from {choices(SHAPES)})")
      }
      shapes += [given]
    } else if name == "--row" {
      if given not in ROWS {
        fail .Usage(f"argument --row: invalid choice: '{given}' (choose from {choices(ROWS)})")
      }
      rows += [given]
    } else {
      json_path = fp"{given}"
    }
  }
  if !extra.is_empty() {
    fail .Usage(f"unrecognized arguments: {extra.join(" ")}")
  }
  if repeats < 1 {
    fail .Usage("--repeats must be positive")
  }
  Options(xsh:, repeats:, shapes: if shapes.is_empty() { SHAPES } else { shapes }, rows: if rows.is_empty() { ROWS } else { rows }, json: json_path)
}

## Measure, write the JSON if asked, and return the printed report: the table, the witnesses and the material conditions.
export proc report(options: Options, checkout: Path) -> Result[Str, Error] {
  let xsh = options.xsh.resolve() ?? path.absolute(options.xsh)?
  let measured = measure(xsh, options.shapes, options.rows, options.repeats, checkout)?
  if options.json != null {
    options.json.write(json.encode(measured, pretty: true)? + "\n")
  }
  var lines = [table(measured.rows)]
  if !measured.witnesses.is_empty() {
    lines += ["witnesses followed the oracle: " + measured.witnesses.join(", ")]
  }
  let held = decide(measured.rows)
  lines += ["material: " + (if held.is_empty() { "none of the XSH-241 conditions holds" } else { held.join("; ") })]
  lines.join("\n") + "\n"
}

## Run the oracle mode (`tree ROOT [--sparse]`, `manifest ROOT`, `files PATH...`) and return its output.
export proc oracle_output(argv: List[Str]) -> Result[Str, Error] {
  let command = if argv.is_empty() { "" } else { argv[0] }
  let rest = argv[1..]
  if command == "tree" and (rest.len() == 1 or (rest.len() == 2 and rest[1] == "--sparse")) {
    return oracle.tree_fingerprint(rest[0] as Path, sparse: rest.len() == 2)?.digest + "\n"
  }
  return oracle.manifest(rest[0] as Path) when command == "manifest" and rest.len() == 1
  return oracle.file_digests([item as Path for item in rest]) when command == "files" and !rest.is_empty()
  Err(FingerprintError.Usage(ORACLE_USAGE))
}
