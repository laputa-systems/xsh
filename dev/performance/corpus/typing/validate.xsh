##! Checks that a reduced source view is the original view with exactly the
##! eligible, unretained annotations erased:
##!
##!     XSH_MODULE_PATH=dev xsh dev/performance/corpus/typing/validate.xsh -- ORIGINAL REDUCED \
##!       [--retain FILE]
##!
##! `ORIGINAL` and `REDUCED` hold the `xsh` and `laputa` views. For every
##! source file the original, with the erasures applied in reverse order, must
##! equal the reduced file, and no erasure may touch a retained annotation, a
##! schema or an exported interface. `--retain` defaults to `retained.tsv` next
##! to this script. It prints the erasures per file and category and their
##! totals, exits 1 on a mismatch and 2 on a refused command line. This is the
##! port of `validate.py`.

use performance.corpus.arguments
use performance.corpus.typing.cohort_sites as cohort

# The erasure and protected spans of one source file.
type FileSpans = {removed: List[cohort.Span], protected: List[cohort.Span]}

# The path of the checkout that holds this script, five directories above it.
proc repository() [fs, process, error] -> Result[Path, Error] {
  Ok(process.script_path()?.resolve()?.parent().parent().parent().parent().parent())
}

# Compares the reduced view to the original with the erasures applied.
proc validate(original: Path, reduced: Path, retain: Path) [fs, process, io, error] {
  let repo = repository()?
  let retained = cohort.retained_sites(retain)?
  let sites = cohort.inventory(repo, original)?
  var files: Map[FileSpans] = {}
  var counts: Map[Int] = {}
  var file_counts: Map[Int] = {}
  for site in sites {
    let key = f"{cohort.project_name(site.project)}\0{site.path}"
    let known = files.get(key) ?? FileSpans(removed: [], protected: [])
    let eligible = site.category == .EligibleLocal or site.category == .EligibleInternal
    if eligible and !cohort.is_retained(retained, site.index) {
      guard let edit = site.edit else { fail f"site {site.index} has no edit span" }
      files[key] = FileSpans(removed: known.removed + [edit], protected: known.protected)
      let category = cohort.category_name(site.category)
      counts[category] = (counts.get(category) ?? 0) + 1
      let file_key = f"{key}\0{category}"
      file_counts[file_key] = (file_counts.get(file_key) ?? 0) + 1
    } else {
      files[key] = FileSpans(removed: known.removed, protected: known.protected + [site.annotation])
    }
  }
  for key in [name for {key: name, value: _} in files] |> sort() {
    let parts = key.split("\0")
    let spans = files[key]
    var source = fp"{original}/{parts[0]}/{parts[1]}".read_bytes()?
    for edit in spans.removed {
      for protected in spans.protected {
        guard edit.end <= protected.start or protected.end <= edit.start else {
          fail f"{parts[1]}: erasure {edit.start}..{edit.end} overlaps a protected annotation"
        }
      }
    }
    for edit in spans.removed |> sort-by(desc: true) { |span| span.start * 4294967296 + span.end } {
      source = cohort.erase(source, edit.start, edit.end)
    }
    guard source == fp"{reduced}/{parts[0]}/{parts[1]}".read_bytes()? else {
      fail f"{parts[1]}: the reduced view differs from the original with the erasures applied"
    }
  }
  print "checked48loaded sources; all retained sites, schemas and exported interface spans protected"
  for key in [name for {key: name, value: _} in file_counts] |> sort() {
    let parts = key.split("\0")
    print f"{parts[0]}\t{parts[1]}\t{parts[2]}\t{file_counts[key]}"
  }
  for {key, value} in counts {
    print f"total\t{key}\t{value}"
  }
}

const SPEC = arguments.Spec(
  program: "validate.xsh",
  usage: "usage: validate.xsh [-h] [--retain RETAIN] original reduced",
  options: [arguments.Option(name: "--retain", arity: 1, choices: [])],
  flags: [],
  required: ["original", "reduced"],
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
let default_retain = fp"{process.script_path()?.resolve()?.parent()}/retained.tsv"
let finished = try {
  validate(fp"{parsed.operands[0]}", fp"{parsed.operands[1]}", arguments.path_option(parsed, "--retain") ?? default_retain)?
}
if let Err(failure) = finished {
  eprint f"validate.xsh: {failure.message}"
  exit 1
}
