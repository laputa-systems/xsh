##! Writes one minimal source record per retained site of the frozen typing views
##! and checks candidate retained tables against the accepted one:
##!
##!     XSH_MODULE_PATH=dev xsh dev/performance/corpus/frozen_witnesses.xsh -- VIEWS_ROOT \
##!       [--select all|proc|effects|remaining]
##!     XSH_MODULE_PATH=dev xsh dev/performance/corpus/frozen_witnesses.xsh -- [VIEWS_ROOT] \
##!       --validate-retained-candidate ACCEPTED CANDIDATE
##!     XSH_MODULE_PATH=dev xsh dev/performance/corpus/frozen_witnesses.xsh -- VIEWS_ROOT \
##!       --prepare-semantic-candidate
##!
##! The first form prints the witness table of the selected retained sites and
##! edits neither view. The second checks that `CANDIDATE` revises `ACCEPTED`
##! only as the accepted cohort allows, and, given the views, that they are the
##! frozen ones. The third prints the retained table that restores the verified
##! meaning selectors and drops the proc and joint effect rows. A refused check
##! prints its message to standard error and exits 1; a refused command line
##! exits 2. This is the port of `frozen_witnesses.py`; the library is
##! `frozen_witness_corpus.xsh`.

use performance.corpus.arguments
use performance.corpus.frozen_witness_corpus as corpus
use performance.corpus.tsv

const SPEC = arguments.Spec(
  program: "frozen_witnesses.xsh",
  usage: "usage: frozen_witnesses.xsh [-h] [--prepare-semantic-candidate]\n                           [--validate-retained-candidate ACCEPTED CANDIDATE]\n                           [--select {all,proc,effects,remaining}]\n                           [views_root]",
  options: [
    arguments.Option(name: "--validate-retained-candidate", arity: 2, choices: []),
    arguments.Option(name: "--select", arity: 1, choices: ["all", "proc", "effects", "remaining"]),
  ],
  flags: ["--prepare-semantic-candidate"],
  required: [],
  optional: ["views_root"],
)

# Refuses the command line as argparse's parser.error did.
proc refuse_usage(message: Str) {
  arguments.refuse(SPEC, arguments.UsageError.Refused(message))
  exit 2
}

# Prints a failed check's message to standard error and exits 1.
proc fail_check(failure: Error) {
  eprint $failure.message
  exit 1
}

let parsed = arguments.parse(SPEC, args) ?? { |refusal|
  arguments.refuse(SPEC, refusal)
  exit 2
}
if "--help" in parsed.flags {
  print $SPEC.usage
  exit 0
}
let root = process.script_path()?.resolve()?.parent().parent().parent().parent()
let views_root: Path? = if parsed.operands.is_empty() { null } else { fp"{parsed.operands[0]}" }
let selected = (parsed.values.get("--select") ?? ["all"])[0]
let candidate = parsed.values.get("--validate-retained-candidate") ?? []

if "--prepare-semantic-candidate" in parsed.flags {
  if views_root == null or !candidate.is_empty() or selected != "all" {
    refuse_usage("--prepare-semantic-candidate requires only the frozen views root")
  }
  let table = try {
    let loaded = corpus.load_corpus(root)?
    corpus.validate_views(views_root ?? p".", loaded, corpus.ACCEPTED_DIGESTS)
    tsv.render([["site", "reason"], @corpus.semantic_joint_candidate_rows(views_root ?? p".", loaded)?])
  }
  match table {
    Ok(text) => io.write_stdout(text)
    Err(failure) => fail_check(failure)
  }
  exit 0
}

if !candidate.is_empty() {
  if selected != "all" {
    refuse_usage("--select cannot be combined with --validate-retained-candidate")
  }
  let checked = try { corpus.validate_frozen_candidate(root, fp"{candidate[0]}", fp"{candidate[1]}", views_root, corpus.ACCEPTED_DIGESTS)? }
  if let Err(failure) = checked {
    fail_check(failure)
  }

  exit 0
}

if views_root == null {
  refuse_usage("views_root is required")
}
let selection: corpus.Selection = match selected {
  "proc" => corpus.ProcSites
  "effects" => corpus.EffectSites
  "remaining" => corpus.RemainingSites
  else => corpus.AllSites
}
let table = try {
  let loaded = corpus.load_corpus(root)?
  corpus.validate_views(views_root ?? p".", loaded, corpus.ACCEPTED_DIGESTS)
  corpus.witness_table(corpus.witness_rows(views_root ?? p".", loaded, selection)?)
}
match table {
  Ok(text) => io.write_stdout(text)
  Err(failure) => fail_check(failure)
}
