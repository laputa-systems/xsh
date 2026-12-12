##! Classifies the 9,194 annotation sites of the frozen typing cohort and builds its reduced view.
##!
##!     xsh dev/performance/corpus/typing/cohort.xsh -- ORIGINALS [--freeze TABLE] \
##!       [--reduced DIR [--retain RETAINED] [--refresh]]
##!
##! `ORIGINALS` holds the pinned sources as `xsh/` and `laputa/`. The script prints the site
##! count of each category; `--freeze` writes the eligibility table, and `--reduced` copies the
##! originals (or, with `--refresh`, rewrites an existing copy) and erases every eligible site
##! that the retained table does not keep.

use performance.corpus.pycompat

## One annotation site of the cohort inventory: its index, project, path, inventory row,
## category and the reason for that category.
export type Site = {index: Int, domain: Str, relative: Str, row: List[Str], category: Str, reason: Str}

## The inventory of the frozen cohort, relative to the repository root.
export const INVENTORY = "dev/performance/corpus/typing/typing-cohort-inventory.tsv"

const VALIDATION_PARAMETERS = [
  "pure encode_typed_report_json parameter report",
  "pure render_typed_text parameter report",
  "pure compare_cpu_id_sets parameter candidate",
  "pure ip_address_scope parameter value",
  "pure ip_rule_hex parameter value",
  "pure ip_route_flags parameter names",
  "pure parse_major_minor_reference parameter value",
]

type Span = {start: Int, end: Int}

pure parser() -> pycompat.Parser {
  let usage = """
    usage: cohort.xsh [-h] [--freeze FREEZE] [--reduced REDUCED] [--retain RETAIN]
                      [--refresh]
                      originals
    """
  let help = """
    usage: cohort.xsh [-h] [--freeze FREEZE] [--reduced REDUCED] [--retain RETAIN]
                      [--refresh]
                      originals

    positional arguments:
      originals

    options:
      -h, --help         show this help message and exit
      --freeze FREEZE
      --reduced REDUCED
      --retain RETAIN
      --refresh
    """
  pycompat.Parser(
    prog: "cohort.xsh",
    options: [
      pycompat.valued("--freeze"),
      pycompat.valued("--reduced"),
      pycompat.valued("--retain"),
      pycompat.flag("--refresh"),
    ],
    positionals: ["originals"],
    order: ["originals", "--freeze", "--reduced", "--retain", "--refresh"],
    usage:,
    help:,
  )
}

## The two offsets of a `START..END` field.
export pure span(field: Str) -> Result[Span, Error] {
  let parts = field.split("..")
  if parts.len() != 2 {
    return Err(pycompat.ScriptError.Value(f"too many values to unpack (expected 2) in {pycompat.repr(field)}"))
  }

  Ok(Span(start: pycompat.py_int(parts[0])?, end: pycompat.py_int(parts[1])?))
}

pure classify(row: List[Str], owner_text: Bytes) -> List[Str] {
  let owner = row[10]
  if row[4] == "domain-wire-schema" {
    return ["schema", "schema definition; no field or declaration erasure"]
  }

  if row[4] == "exported-interface" {
    return ["interface", "unchanged exported signature, schema interface or module contract"]
  }

  if owner == "proc main parameter argv" or owner == "proc main parameter raw" {
    return ["required", "entry argument binding selects byte or text decoding"]
  }

  if owner == "proc main effects" {
    return ["entry-effect", "retain explicit entry effect upper bound; not private helper inference"]
  }

  if owner in VALIDATION_PARAMETERS {
    return ["required", "parameter supplies implicit require() runtime validation target"]
  }

  if owner == "proc grammar_reference return" {
    return ["required", "return supplies implicit require() runtime validation target"]
  }

  if row[3] == "local-type" and bytes.from_text(".require()") in owner_text and owner not in ["let rules", "let mounts"] {
    return ["required", "local supplies implicit require() runtime validation target"]
  }

  let category = if row[3] == "local-type" { "eligible-local" } else { "eligible-internal" }
  [category, "private implementation annotation; schema references remain eligible"]
}

## The classified sites of the cohort inventory under `repo`, read against the pinned sources
## in `originals`.
export proc inventory(repo: Path, originals: Path) [fs, error] -> Result[List[Site], Error] {
  let rows = pycompat.tsv_rows(fp"{repo}/{INVENTORY}".read_text()?)?
  let site_rows = [row for row in rows if row.len() > 1 and row[0] == "site" and pycompat.is_decimal(row[1])]
  return Err(pycompat.ScriptError.Assertion("")) when site_rows.len() != 9194

  var sources: Map[Bytes] = {}
  let sites: List[Site] = collect {
    for index in range(site_rows.len()) {
      let row = site_rows[index]
      let domain = if "typing-cohort-laputa/" in row[2] { "laputa" } else { "xsh" }
      let relative = row[2].split(f"typing-cohort-{domain}/")[1]
      let source_path = fp"{originals}/{domain}/{relative}"
      let key = source_path.display()
      if key not in sources {
        sources[key] = pycompat.read_as_given(source_path)?
      }

      let source = sources.get(key)?
      let bounds = span(row[5])?
      if ! (0 <= bounds.start and bounds.start < bounds.end and bounds.end <= source.len()) {
        return Err(pycompat.ScriptError.Assertion(f"({index}, PosixPath({pycompat.repr(pycompat.pathlib(key))}))"))
      }

      let owner_text = if row[3] == "local-type" {
        let owner_span = span(row[6])?
        source[owner_span.start..owner_span.end]
      } else {
        bytes.from_text("")
      }
      let decided = classify(row, owner_text)
      yield Site(index:, domain:, relative:, row:, category: decided[0], reason: decided[1])
    }
  }

  Ok(sites)
}

## The site numbers a retained table lists: the first field of each row that is all digits.
export proc retained_sites(table: Path, skip_empty: Bool) [fs, error] -> Result[List[Int], Error] {
  let found: List[Int] = collect {
    for row in pycompat.tsv_rows(pycompat.read_text_as_given(table)?)? {
      if row.is_empty() {
        continue when skip_empty

        return Err(pycompat.ScriptError.Index("list index out of range"))
      }

      yield row[0] as Int when pycompat.is_decimal(row[0])
    }
  }

  Ok(found)
}

## The number of sites of each category, one `CATEGORY\tCOUNT` line each in category order.
export pure category_counts(sites: List[Site]) -> Str {
  var counts: Map[Int] = {}
  for site in sites {
    counts[site.category] = (counts.get(site.category) ?? 0) + 1
  }

  [f"{category}\t{count}" for {key: category, value: count} in counts].join("\n")
}

## The eligibility table: one row per site with its line, kind, category, owner and reason.
export pure freeze_table(sites: List[Site]) -> Str {
  let header = pycompat.tsv_line(["site", "project", "path", "line", "kind", "category", "owner", "reason"])
  let lines = [
    pycompat.tsv_line(
      [f"{site.index}", site.domain, site.relative, site.row[8], site.row[3], site.category, site.row[10], site.reason],
    )
    for site in sites
  ]
  header + lines.join("")
}

## Writes the reduced view: each cohort file of `reduced` is the original without the spans of
## its eligible sites that `retained` does not keep. Returns the number of erased spans.
export proc reduce(
  sites: List[Site],
  originals: Path,
  reduced: Path,
  retained: List[Int],
  refresh: Bool,
) [fs, error] -> Result[Int, Error] {
  for index in retained {
    if index >= sites.len() or index < -sites.len() {
      return Err(pycompat.ScriptError.Index("list index out of range"))
    }

    let site = if index < 0 { sites[sites.len() + index] } else { sites[index] }
    if ! site.category.starts_with("eligible-") {
      return Err(pycompat.ScriptError.Assertion(""))
    }
  }

  if refresh {
    guard reduced.is_dir() ?? false else {
      return Err(pycompat.ScriptError.Assertion(""))
    }
  } else {
    if reduced.exists() ?? false {
      return Err(
        pycompat.ScriptError.Exit(
          f"FileExistsError: [Errno 17] File exists: {pycompat.repr(pycompat.pathlib(reduced.display()))}",
        ),
      )
    }

    let _ = fs.copy_tree(originals, reduced)?
  }

  var kept = {[f"{index}"]: true for index in retained}
  var spans: Map[List[Span]] = {}
  var owners: Map[List[Int]] = {}
  let order: List[Str] = collect {
    for site in sites {
      let key = f"{site.domain}/{site.relative}"
      if key not in spans {
        yield key
        spans[key] = []
        owners[key] = []
      }
    }
  }

  var removed = 0
  for site in sites {
    if site.category.starts_with("eligible-") and f"{site.index}" not in kept {
      return Err(pycompat.ScriptError.Assertion("")) when site.row[7] == "-"

      let key = f"{site.domain}/{site.relative}"
      let known = spans.get(key)?
      let known_owners = owners.get(key)?
      spans[key] = [@known, span(site.row[7])?]
      owners[key] = [@known_owners, site.index]
      removed += 1
    }
  }

  for key in order {
    var source = pycompat.read_as_given(fp"{originals}/{key}")?
    var boundary = source.len()
    let edits = spans.get(key)?
    let indices = owners.get(key)?
    let positions = range(edits.len()) |> sort-by(desc: true) { |position|
      {a: edits[position].start, b: edits[position].end, c: indices[position]}
    }
    for position in positions {
      let edit = edits[position]
      if edit.end > boundary {
        let target = pycompat.pathlib(fp"{reduced}/{key}".display())
        return Err(pycompat.ScriptError.Assertion(f"(PosixPath({pycompat.repr(target)}), {indices[position]})"))
      }

      source = bytes.concat([source[0..edit.start], source[edit.end..]])
      boundary = edit.start
    }

    fp"{reduced}/{key}".write(source)
  }

  Ok(removed)
}

proc execute(parsed: pycompat.Parsed) [fs, process, error, io] {
  let repo = pycompat.script_root(5)?
  let originals = fp"{pycompat.one(parsed, "originals")}"
  let sites = inventory(repo, originals)?
  print category_counts(sites)
  if let freeze = pycompat.last(parsed, "--freeze") {
    fp"{freeze}".write(freeze_table(sites))
  }

  if let reduced = pycompat.last(parsed, "--reduced") {
    let retained = if let table = pycompat.last(parsed, "--retain") { retained_sites(fp"{table}", true)? } else { [] }
    let removed = reduce(sites, originals, fp"{reduced}", retained, pycompat.last(parsed, "--refresh") != null)?
    print f"removed\t{removed}"
  }

  Ok()
}

proc run_main(argv: List[Str]) [fs, process, error, io] -> Result[Int, Error] {
  let parsed = pycompat.parse(parser(), argv) ?? { |refused| return pycompat.report(refused) }
  pycompat.finish(execute(parsed))
}

proc main(...argv: List[Str]) [fs, process, error, io] {
  exit run_main(argv)?
}
