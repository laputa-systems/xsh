##! Renders each qualified operation of a completed compression shootout as a
##! Markdown table, then the explicit levels that the tuning files selected.
##!
##! Run `xsh dev/performance/compression/report.xsh DIRECTORY` on a directory
##! that holds `complete.json`. Rows keep the order of their first sample;
##! wall times are milliseconds with three decimals, as the Python report
##! printed them.

use performance.measure

## The products of the shootout, in the order that it runs and reports them.
export const PRODUCTS = ["xsh", "bun"]

# One timed or RSS sample of the ledger, as the report reads it.
type Sample = {
  kind: Str,
  fixture: Str,
  action: Str,
  codec: Str,
  mode: Str,
  source: Str,
  level: Str,
  product: Str,
  output_bytes: Int,
  wall_ns: Int?,
  rss_kib: Int?,
  first_ns: Int?,
  warm_ns: List[Int]?,
}

# A field of a ledger row, or null.
pure optional(row: Map[Any], name: Str) -> Any {
  row.get(name) ?? null
}

# The median of a sample of milliseconds, computed as Python's
# `statistics.median` does over the converted values.
pure median_ms(values: List[Int]) -> Result[Float, Error] {
  guard ! values.is_empty() else { fail "median of an empty sample" }
  let sorted = values |> sort
  let middle = sorted.len() / 2
  return Ok(milliseconds(sorted[middle])) when sorted.len() % 2 == 1
  Ok((milliseconds(sorted[middle - 1]) + milliseconds(sorted[middle])) / 2.0)
}

pure milliseconds(nanoseconds: Int) -> Float {
  nanoseconds.float() / 1000000.0
}

# `value` with three decimals.
pure fixed(value: Float) -> Result[Str, Error] {
  value.format_number("f", precision: 3)
}

# Median [min, max] of nanosecond samples, in milliseconds.
pure spread(values: List[Int]) -> Result[Str, Error] {
  let sorted = values |> sort
  Ok(f"{fixed(median_ms(sorted)?)?} [{fixed(milliseconds(sorted[0]))?}, {fixed(milliseconds(sorted[-1]))?}]")
}

# One ledger line as a sample, or null for parity and warmup rows.
pure sample(line: Str) -> Result[Sample?, Error] {
  let row = json.decode(line)?.require(Map[Any])?
  let kind = optional(row, "kind").require(Str)?
  return Ok(null) unless kind in ["sample", "rss"]
  let parsed = Sample(
    kind:,
    fixture: optional(row, "fixture").require()?,
    action: optional(row, "action").require()?,
    codec: optional(row, "codec").require()?,
    mode: optional(row, "mode").require()?,
    source: optional(row, "source").require()?,
    level: optional(row, "level").require()?,
    product: optional(row, "product").require()?,
    output_bytes: optional(row, "output_bytes").require()?,
    wall_ns: optional(row, "wall_ns").require()?,
    rss_kib: optional(row, "rss_kib").require()?,
    first_ns: optional(row, "first_ns").require()?,
    warm_ns: optional(row, "warm_ns").require()?,
  )
  let measured = if kind == "sample" { parsed.wall_ns } else { parsed.rss_kib }
  guard measured != null else { fail f"{parsed.fixture}: a {kind} row has no measurement" }
  Ok(parsed)
}

# The table row of one operation's samples.
pure table_row(rows: List[Sample], budgets: Map[Map[Int]]) -> Result[Str, Error] {
  let head = rows[0]
  let regular = rows |> where .kind == "sample" |> collect()
  let elapsed = collect {
    for row in regular {
      yield row.wall_ns ?? 0
    }
  }
  let rss = collect {
    for row in rows {
      yield row.rss_kib ?? 0 when row.kind == "rss"
    }
  }
  let sizes = rows |> map .output_bytes |> sort |> unique-by { |size| size } |> map f"{.}" |> collect()
  let first = collect {
    for row in regular {
      yield row.first_ns when row.first_ns != null
    }
  }
  let warm = collect {
    for row in regular {
      for value in row.warm_ns ?? [] {
        yield value
      }
    }
  }
  var phase = "—"
  if ! first.is_empty() {
    phase = f"{spread(first)?}, n={first.len()} / {spread(warm)?}, n={warm.len()}"
  }

  var budget = "—"
  if head.action == "compress" {
    let sizes_by_codec = budgets.get(head.fixture) ?? { |_| fail f"{head.fixture}: no size budget" }
    budget = f"{sizes_by_codec.get(head.codec) ?? { |_| fail f"{head.fixture}: no {head.codec} size budget" }}"
  }

  let peak = measure.median(rss)?.format_number("g")?
  Ok(
    f"| {head.fixture} | {head.action} | {head.codec} | {head.mode} | {head.source} | {head.level} | {head.product} | {elapsed.len()} | {spread(elapsed)?} | {sizes.join(", ")} | {budget} | {peak} | {phase} |",
  )
}

## The report of the completed run in `directory`, as Markdown lines.
export proc report(directory: Path) -> Result[List[Str], Error] {
  guard fp"{directory}/complete.json".exists() else {
    fail "report requires a complete run with both readiness checks"
  }
  let inputs = json.decode(fp"{directory}/inputs.json".read_text()?)?.require(Map[Any])?
  let budgets = optional(inputs, "size_budgets").require(Map[Map[Int]])?
  let choices = json.decode(fp"{directory}/choices.json".read_text()?)?.require(Map[Map[Int?]])?
  var order = []
  var groups: Map[List[Sample]] = {}
  for line in fp"{directory}/samples.jsonl".lines()? {
    let row = sample(line)?
    if row != null {
      let key = [row.fixture, row.action, row.codec, row.mode, row.source, row.level, row.product].join("\0")
      if ! (key in order) {
        order += [key]
        groups[key] = []
      }

      groups[key] = groups[key] + [row]
    }
  }

  var lines = [
    "| File | Action | Codec | API / I/O | Input | Level | Product | n | Wall ms, median [min, max] | Output B | Budget B | Peak RSS KiB, median | First / warm ms |",
    "|---|---|---|---|---|---|---|---:|---:|---:|---:|---:|---:|",
  ]
  for key in order {
    lines += [table_row(groups[key], budgets)?]
  }

  lines += ["", "Selected explicit levels from the tuning files", ""]
  let products = PRODUCTS |> sort
  guard choices.keys() == products else { fail "the level choices name other products" }
  for product in PRODUCTS {
    let by_codec = choices[product]
    lines += [
      f"- {product} gzip {level_text(by_codec.get("gzip") ?? null)}, zstd {level_text(by_codec.get("zstd") ?? null)}",
    ]
  }

  Ok(lines)
}

# A selected level, or `None` when no level met every budget, as the Python
# report printed it.
pure level_text(level: Int?) -> Str {
  if level == null { "None" } else { f"{level}" }
}

proc main(...argv: List[Str]) {
  if argv.len() != 1 or argv[0] in ["-h", "--help"] {
    eprint "usage: report.xsh DIRECTORY"
    exit if argv.len() == 1 { 0 } else { 2 }
  }

  for line in report(fp"{argv[0]}")? {
    print $line
  }
}
