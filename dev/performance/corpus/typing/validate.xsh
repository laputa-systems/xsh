##! Checks a reduced view of the frozen typing cohort against its originals.
##!
##!     xsh dev/performance/corpus/typing/validate.xsh -- ORIGINAL REDUCED [--retain RETAINED]
##!
##! Every cohort file of `REDUCED` must equal its original without the spans of the eligible
##! sites that the retained table (by default `retained.tsv` beside this script) does not keep,
##! and no erased span may overlap a protected one. It prints the erased count of each file and
##! category; a mismatch exits 1.

use cohort
use performance.corpus.pycompat

type Mark = {key: Str, erased: Bool, start: Int, end: Int}


pure parser() -> pycompat.Parser {
  let usage = """
    usage: validate.xsh [-h] [--retain RETAIN] original reduced
    """
  let help = """
    usage: validate.xsh [-h] [--retain RETAIN] original reduced

    positional arguments:
      original
      reduced

    options:
      -h, --help       show this help message and exit
      --retain RETAIN
    """
  pycompat.Parser(
    prog: "validate.xsh",
    options: [
      pycompat.valued("--retain"),
    ],
    positionals: ["original", "reduced"],
    order: ["original", "reduced", "--retain"],
    usage:,
    help:,
  )
}

# Whether `edit` overlaps a protected span, given the spans sorted by start and the running
# maximum of their ends.
pure overlaps(ordered: List[Mark], reach: List[Int], edit: Mark) -> Bool {
  var low = 0
  var high = ordered.len()
  while low < high {
    let middle = (low + high) / 2
    if ordered[middle].start < edit.end {
      low = middle + 1
    } else {
      high = middle
    }
  }

  low > 0 and reach[low - 1] > edit.start
}

## The report of a valid reduced view: a summary line, the erased count of each file and category,
## and the total of each category.
export proc validate(repo: Path, original: Path, reduced: Path, retain: Path) [fs, error] -> Result[Str, Error] {
  let kept = {[f"{index}"]: true for index in cohort.retained_sites(retain, false)?}
  let sites = cohort.inventory(repo, original)?
  var counts: Map[Int] = {}
  var file_counts: Map[Int] = {}
  let marks: List[Mark] = collect {
    for site in sites {
      let key = f"{site.domain}\0{site.relative}"
      if site.category.starts_with("eligible-") and f"{site.index}" not in kept {
        let bounds = cohort.span(site.row[7])?
        yield Mark(key:, erased: true, ...bounds)
        counts[site.category] = (counts.get(site.category) ?? 0) + 1
        let file_key = f"{key}\0{site.category}"
        file_counts[file_key] = (file_counts.get(file_key) ?? 0) + 1
      } else {
        let bounds = cohort.span(site.row[5])?
        yield Mark(key:, erased: false, ...bounds)
      }
    }
  }

  for file_marks in marks |> group-by .key |> sort-by .key {
    let parts = file_marks.key.split("\0")
    var source = pycompat.read_as_given(fp"{original}/{parts[0]}/{parts[1]}")?
    let edits = file_marks.items |> where .erased
    let guarded = file_marks.items |> where ! .erased
    let ordered = guarded |> sort-by .start
    var reach = []
    for mark in ordered {
      reach += [if reach.is_empty() or mark.end > reach[-1] { mark.end } else { reach[-1] }]
    }

    for edit in edits {
      if overlaps(ordered, reach, edit) {
        return Err(pycompat.ScriptError.Assertion(f"({pycompat.repr(parts[1])}, {edit.start}, {edit.end})"))
      }
    }

    for edit in edits |> sort-by(desc: true) { |span| {a: span.start, b: span.end} } {
      source = bytes.concat([source[0..edit.start], source[edit.end..]])
    }

    if source != pycompat.read_as_given(fp"{reduced}/{parts[0]}/{parts[1]}")? {
      return Err(pycompat.ScriptError.Assertion(parts[1]))
    }
  }

  var lines = ["checked48loaded sources; all retained sites, schemas and exported interface spans protected"]
  for {key: file_key, value: count} in file_counts {
    lines += [f"{file_key.replace("\0", with: "\t")}\t{count}"]
  }

  for {key: category, value: count} in counts {
    lines += [f"total\t{category}\t{count}"]
  }

  Ok(lines.join("\n") + "\n")
}

proc execute(parsed: pycompat.Parsed) [fs, process, error, io] {
  let repo = pycompat.script_root(5)?
  let retain = pycompat.last(parsed, "--retain") ?? f"{repo}/dev/performance/corpus/typing/retained.tsv"
  let report = validate(
    repo,
    fp"{pycompat.one(parsed, "original")}",
    fp"{pycompat.one(parsed, "reduced")}",
    fp"{retain}",
  )?
  io.write_stdout(report)
}

proc run_main(argv: List[Str]) [fs, process, error, io] -> Result[Int, Error] {
  let parsed = pycompat.parse(parser(), argv) ?? { |refused| return pycompat.report(refused) }
  pycompat.finish(execute(parsed))
}

proc main(...argv: List[Str]) [fs, process, error, io] {
  exit run_main(argv)?
}
