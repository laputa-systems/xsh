##! Check the provisional formal inventory against its named Rust owners.
##!
##! Usage: check-inventory.xsh [-h] [--root ROOT] [--coverage COVERAGE]. ROOT defaults to the repository
##! that holds this script; a relative COVERAGE path is read below ROOT, and the default is
##! `formal/coverage.json`. Exit status 0 means the inventory is current, 1 that it is not, and 2 that the
##! arguments are wrong.

use inventory

const usage = "usage: check-inventory.xsh [-h] [--root ROOT] [--coverage COVERAGE]"

proc fail_usage(message: Str) [io] {
  eprint $usage
  eprint f"check-inventory.xsh: error: {message}"
  exit 2
}

# The option that `flag` names, or a unique abbreviation of it, as Python's argparse accepts.
pure option_of(flag: Str) -> Str? {
  let matches = [option for option in ["--root", "--coverage", "--help"] if flag.byte_len() > 2 and option.starts_with(flag)]
  if matches.len() == 1 { matches[0] } else { null }
}

# An absolute form of `raw`, resolved through the filesystem as far as it exists.
proc absolute(raw: Str) [fs, error] -> Result[Path] {
  let given = if raw.starts_with("/") { fp"{raw}" } else { fp"{fs.cwd()?}/{raw}" }
  Ok(given.resolve() ?? given)
}

proc main(...argv: List[Str]) [fs, process, error, io] {
  var root_arg = null
  var coverage_arg = null
  var index = 0
  let unknown: List[Str] = collect {
    while index < argv.len() {
      let argument = argv[index]
      index += 1
      if argument == "-h" or option_of(argument.split("=")[0]) == "--help" {
        print $usage
        print ""
        print "Check the provisional formal inventory against its named Rust owners."
        print ""
        print "options:"
        print "  -h, --help           show this help message and exit"
        print "  --root ROOT"
        print "  --coverage COVERAGE"
        exit 0
      }
      let parts = argument.split("=")
      let option = if argument.starts_with("--") { option_of(parts[0]) } else { null }
      if let name = option {
        var value = ""
        if parts.len() > 1 {
          value = parts[1..].join("=")
        } else if index < argv.len() and !(argv[index].starts_with("-") and argv[index] != "-") {
          value = argv[index]
          index += 1
        } else {
          fail_usage(f"argument {name}: expected one argument")
        }
        if name == "--root" { root_arg = value } else { coverage_arg = value }
      } else {
        yield argument
      }
    }
  }
  if !unknown.is_empty() { fail_usage(f"unrecognized arguments: {unknown.join(" ")}") }

  let script_root = process.script_path()?.resolve()?.parent().parent().parent()
  let root = if let given = root_arg { absolute(given)? } else { script_root }
  let coverage_text = coverage_arg ?? "formal/coverage.json"
  let coverage = if coverage_text.starts_with("/") { fp"{coverage_text}" } else { fp"{root}/{coverage_text}" }
  match inventory.check(root, coverage) {
    Ok(summary) => {
      print f"inventory ok: {summary.owners} owner sets, {summary.fragment_roots} Lean fragment roots, {summary.artifact_certificates} artifact certificates, {summary.obligations} theorem obligations ({summary.closed_obligations} closed), {summary.implementation_proofs} implementation proofs"
    }
    Err(failure) => {
      eprint f"inventory error: {failure.message}"
      exit 1
    }
  }
}
