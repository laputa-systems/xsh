##! Prints the workload and oracle matrix summary after validating its
##! references, or renders `dev/performance/MATRIX.md`:
##!
##!     xsh dev/performance/cli/matrix.xsh -- --check [--laputa PATH]
##!     xsh dev/performance/cli/matrix.xsh -- --markdown > dev/performance/MATRIX.md
##!
##! It exits 2 for a refused command line and 1 when validation fails.

use performance.matrix

proc main(...argv: List[Str]) [fs, io, process, error] {
  let options = matrix.parse_args(argv) ?? { |refused|
    eprint f"{matrix.USAGE}\nmatrix.xsh: error: {refused.message}"
    exit 2
  }
  if options.mode == "help" {
    io.write_stdout(matrix.HELP)
    exit 0
  }

  let root = process.script_path()?.resolve()?.parent().parent().parent().parent()
  let counts = matrix.validate(root, laputa: options.laputa) ?? { |error|
    eprint f"matrix: {error.message}"
    exit 1
  }
  if options.mode == "check" {
    print (matrix.summary())
    print f"References checked: {counts.checked}; Laputa references not checked: {counts.unchecked}"
  } else {
    io.write_stdout(matrix.markdown())
  }
}
