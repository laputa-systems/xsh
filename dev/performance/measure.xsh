##! Shared measurement helpers for the performance harnesses.
##!
##! `launch` runs one child with an exact environment and records its captured
##! output, exit status, wall time and CPU time; `describe` and `median`
##! summarise samples; `entries` snapshots a cache directory so a harness can
##! tell a store from a hit; `write_json` writes a result file atomically.
##!
##! A launch has no peak RSS of the single child and no user instruction count:
##! XSH reports neither (XSH-440, XSH-441), so harnesses record `null` there.

## One finished child.
export type Launch = {status: Int, stdout: Bytes, stderr: Bytes, wall_ns: Int, user_ns: Int, system_ns: Int}

## The median, minimum and maximum of a sample.
export type Description = {median: Float, min: Float, max: Float}

## One directory entry as a cache observation compares it.
export type Entry = {size: Int, inode: Int, mtime_ns: Int}

# Exit codes a launch accepts: all of them, since the caller judges status.
const every_status = [
  0,
  1,
  2,
  3,
  4,
  5,
  6,
  7,
  8,
  9,
  10,
  11,
  12,
  13,
  14,
  15,
  16,
  17,
  18,
  19,
  20,
  21,
  22,
  23,
  24,
  25,
  26,
  27,
  28,
  29,
  30,
  31,
  32,
  33,
  34,
  35,
  36,
  37,
  38,
  39,
  40,
  41,
  42,
  43,
  44,
  45,
  46,
  47,
  48,
  49,
  50,
  51,
  52,
  53,
  54,
  55,
  56,
  57,
  58,
  59,
  60,
  61,
  62,
  63,
  64,
  65,
  66,
  67,
  68,
  69,
  70,
  71,
  72,
  73,
  74,
  75,
  76,
  77,
  78,
  79,
  80,
  81,
  82,
  83,
  84,
  85,
  86,
  87,
  88,
  89,
  90,
  91,
  92,
  93,
  94,
  95,
  96,
  97,
  98,
  99,
  100,
  101,
  102,
  103,
  104,
  105,
  106,
  107,
  108,
  109,
  110,
  111,
  112,
  113,
  114,
  115,
  116,
  117,
  118,
  119,
  120,
  121,
  122,
  123,
  124,
  125,
  126,
  127,
  128,
  129,
  130,
  131,
  132,
  133,
  134,
  135,
  136,
  137,
  138,
  139,
  140,
  141,
  142,
  143,
  144,
  145,
  146,
  147,
  148,
  149,
  150,
  151,
  152,
  153,
  154,
  155,
  156,
  157,
  158,
  159,
  160,
  161,
  162,
  163,
  164,
  165,
  166,
  167,
  168,
  169,
  170,
  171,
  172,
  173,
  174,
  175,
  176,
  177,
  178,
  179,
  180,
  181,
  182,
  183,
  184,
  185,
  186,
  187,
  188,
  189,
  190,
  191,
  192,
  193,
  194,
  195,
  196,
  197,
  198,
  199,
  200,
  201,
  202,
  203,
  204,
  205,
  206,
  207,
  208,
  209,
  210,
  211,
  212,
  213,
  214,
  215,
  216,
  217,
  218,
  219,
  220,
  221,
  222,
  223,
  224,
  225,
  226,
  227,
  228,
  229,
  230,
  231,
  232,
  233,
  234,
  235,
  236,
  237,
  238,
  239,
  240,
  241,
  242,
  243,
  244,
  245,
  246,
  247,
  248,
  249,
  250,
  251,
  252,
  253,
  254,
  255,
]

## Runs argv[0] with argv as its arguments in `cwd`, with stdin from
## `/dev/null`. `env` overlays the inherited environment and every name in
## `unset` is removed first (through `env -u`, since an overlay cannot delete
## a variable). Output goes through files under `scratch`, which must exist;
## they are removed afterwards. A child still running after `timeout` is
## killed and the launch fails.
export proc launch(
  argv: List[Str],
  cwd: Path,
  overlay: Map[Str],
  unset: List[Str],
  timeout: Duration,
  scratch: Path,
) -> Result[Launch, Error] {
  guard ! argv.is_empty() else { fail "launch needs a program" }
  let removal = collect {
    for name in unset {
      yield "-u"
      yield name
    }
  }
  var variables = {name: bytes.from_text(overlay[name]) for name in overlay.keys()}
  tempdir output at fp"{scratch}/launch" {
    let out = fp"{output}/stdout"
    let err = fp"{output}/stderr"
    let command = process.command_argv(
      "env",
      ["env", @removal, "--", @argv],
      cwd:,
      env: variables,
      stdin: p"/dev/null",
      stdout: out,
      stderr: err,
      timeout:,
      accept: every_status,
    )
    let measured = time.measure(command)?
    Launch(
      status: measured.status.shell_code()?,
      stdout: out.read_bytes()?,
      stderr: err.read_bytes()?,
      wall_ns: measured.wall_ns,
      user_ns: measured.user_ns,
      system_ns: measured.system_ns,
    )
  }
}

## The median of a non-empty sample: the middle value, or the mean of the two
## middle values. Samples are integers (nanoseconds, bytes, instructions)
## because a stream cannot sort `Float`.
export pure median(values: List[Int]) -> Result[Float, Error] {
  guard ! values.is_empty() else { fail "median of an empty sample" }
  let sorted = values |> sort
  let middle = sorted.len() / 2
  return Ok(sorted[middle].float()) when sorted.len() % 2 == 1
  Ok((sorted[middle - 1] + sorted[middle]).float() / 2.0)
}

## The median, minimum and maximum of a non-empty sample.
export pure describe(values: List[Int]) -> Result[Description, Error] {
  let sorted = values |> sort
  Ok(Description(median: median(sorted)?, min: sorted[0].float(), max: sorted[-1].float()))
}

## Every entry directly under `directory`, by name, with its size, inode and
## modification time. A missing directory has no entries.
export proc entries(directory: Path) -> Result[Map[Entry], Error] {
  return Ok({}) unless directory.exists()
  var found: Map[Entry] = {}
  for child in fs.children(directory)? {
    let stat = fs.stat(child.path, follow_symlinks: false)?
    found[child.name] = Entry(size: stat.size, inode: stat.ino, mtime_ns: stat.mtime_ns)
  }

  Ok(found)
}

## The SHA-256 of a file, in hex.
export proc sha256_file(file: Path) -> Result[Str, Error] {
  Ok(hash.sha256(file)?.hex())
}

## Writes `value` as indented JSON with sorted keys and a final newline,
## through a temporary sibling so a reader never sees half a file.
export proc write_json(target: Path, value: Any) -> Result[Unit, Error] {
  target.write_atomic(json.encode(value, pretty: true)? + "\n")
}
