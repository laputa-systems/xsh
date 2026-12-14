##! Classifies the sites of the frozen typing cohort and reduces a source view by
##! the eligible annotations that are not retained:
##!
##!     XSH_MODULE_PATH=dev xsh dev/performance/corpus/typing/cohort.xsh -- ORIGINALS \
##!       [--freeze FILE] [--reduced DIR [--retain FILE] [--refresh]]
##!
##! `ORIGINALS` holds the `xsh` and `laputa` source views. It prints the count
##! of sites per category and, with `--freeze`, writes the classification as a
##! table. With `--reduced`, it copies `ORIGINALS` to `DIR` (which must not
##! exist, unless `--refresh` rewrites a directory that does), erases every
##! eligible site whose number `--retain` does not list, and prints the number
##! of erased annotations. It exits 1 on a failure and 2 on a refused command
##! line. This is the port of `cohort.py`.

use performance.corpus.arguments
use performance.corpus.tsv
use performance.corpus.typing.cohort_sites as cohort

# The erasures of one source file, in reverse order of position.
type Erasure = {start: Int, end: Int, index: Int}

# The path of the checkout that holds this script, five directories above it.
proc repository() [fs, process, error] -> Result[Path, Error] {
  Ok(process.script_path()?.resolve()?.parent().parent().parent().parent().parent())
}

# Writes the classification table of `--freeze`.
proc write_freeze(destination: Path, sites: List[cohort.CohortSite]) [fs, error] {
  var table = [["site", "project", "path", "line", "kind", "category", "owner", "reason"]]
  for site in sites {
    table += [[
      f"{site.index}",
      cohort.project_name(site.project),
      site.path,
      site.line,
      cohort.kind_name(site.kind),
      cohort.category_name(site.category),
      site.owner,
      site.reason,
    ]]
  }
  destination.write(tsv.render(table))
}

# Erases the unretained eligible annotations into a copy of the views.
proc reduce(originals: Path, reduced: Path, retain: Path?, refresh: Bool, sites: List[cohort.CohortSite]) [fs, error] -> Result[Int, Error] {
  var retained: Map[Bool] = {}
  if let table = retain {
    retained = cohort.retained_sites(table)?
  }
  for site in sites {
    if cohort.is_retained(retained, site.index) {
      guard site.category == .EligibleLocal or site.category == .EligibleInternal else {
        fail f"retained site {site.index} is not eligible"
      }
    }
  }
  if refresh {
    guard reduced.is_dir() else { fail f"{reduced} is not a directory" }
  } else {
    let _ = fs.copy_tree(originals, reduced, follow_symlinks: false)?
  }
  var erasures: Map[List[Erasure]] = {}
  for site in sites {
    let file = fp"{reduced}/{cohort.project_name(site.project)}/{site.path}".display()
    erasures[file] = erasures.get(file) ?? []
  }
  for site in sites {
    let eligible = site.category == .EligibleLocal or site.category == .EligibleInternal
    if eligible and !cohort.is_retained(retained, site.index) {
      guard let edit = site.edit else { fail f"site {site.index} has no edit span" }
      let file = fp"{reduced}/{cohort.project_name(site.project)}/{site.path}".display()
      erasures[file] = (erasures.get(file) ?? []) + [Erasure(...edit, index: site.index)]
    }
  }
  var removed = 0
  for {key: file, value: spans} in erasures {
    let target = fp"{file}"
    var source = fp"{originals}/{target.relative_to(reduced)}".read_bytes()?
    var boundary = source.len()
    let ordered = spans |> sort-by(desc: true) { |span| span.start * 4294967296 + span.end * 65536 + span.index }
    for span in ordered {
      guard span.end <= boundary else { fail f"{file}: erasure of site {span.index} overlaps a later one" }
      source = cohort.erase(source, span.start, span.end)
      boundary = span.start
    }
    target.write(source)
    removed += spans.len()
  }
  removed
}

# Prints the counts, writes the table and reduces the views, as the options ask.
proc classify_and_reduce(originals: Path, freeze: Path?, reduced: Path?, retain: Path?, refresh: Bool) [fs, process, io, error] {
  let sites = cohort.inventory(repository()?, originals)?
  var counts: Map[Int] = {}
  for site in sites {
    let name = cohort.category_name(site.category)
    counts[name] = (counts.get(name) ?? 0) + 1
  }
  for {key, value} in counts {
    print f"{key}\t{value}"
  }
  if let destination = freeze {
    write_freeze(destination, sites)
  }
  if let destination = reduced {
    print f"removed\t{reduce(originals, destination, retain, refresh, sites)?}"
  }
}

const SPEC = arguments.Spec(
  program: "cohort.xsh",
  usage: "usage: cohort.xsh [-h] [--freeze FREEZE] [--reduced REDUCED] [--retain RETAIN]\n                  [--refresh]\n                  originals",
  options: [
    arguments.Option(name: "--freeze", arity: 1, choices: []),
    arguments.Option(name: "--reduced", arity: 1, choices: []),
    arguments.Option(name: "--retain", arity: 1, choices: []),
  ],
  flags: ["--refresh"],
  required: ["originals"],
  optional: [],
)

let parsed = arguments.parse(SPEC, args) ?? { |refusal|
  arguments.refuse(SPEC, refusal)
  exit 2
}
if "--help" in parsed.flags {
  print $SPEC.usage
  exit 0
}
let finished = try {
  classify_and_reduce(
    fp"{parsed.operands[0]}",
    arguments.path_option(parsed, "--freeze"),
    arguments.path_option(parsed, "--reduced"),
    arguments.path_option(parsed, "--retain"),
    "--refresh" in parsed.flags,
  )?
}
if let Err(failure) = finished {
  eprint f"cohort.xsh: {failure.message}"
  exit 1
}
