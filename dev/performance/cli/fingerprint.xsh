##! Measure ownership fingerprinting and confined per-file hashing (XSH-241). Run it from the checkout:
##!
##!     xsh dev/performance/cli/fingerprint.xsh -- [--xsh PATH] [--repeats N] [--shape SHAPE]... [--row ROW]... [--json PATH]
##!     xsh dev/performance/cli/fingerprint.xsh -- oracle tree ROOT [--sparse] | oracle manifest ROOT | oracle files PATH...
##!
##! The first form prints the median table, the witnesses and the XSH-241
##! conditions that hold (see `performance.fingerprint`); the `oracle` form is
##! the independent oracle that the `oracle-tree` and `oracle-manifest` rows
##! time. A refused command line exits 2 with the usage text.

use performance.fingerprint

proc main(...argv: List[Str]) [fs, process, io, time, env, error] {
  let checkout = fs.cwd()?
  if !argv.is_empty() and argv[0] == "oracle" {
    match fingerprint.oracle_output(argv[1..]) {
      Ok(text) => io.write_stdout(text)
      Err(fingerprint.FingerprintError.Usage {..} as refused) => {
        io.write_stderr(refused.message + "\n")
        exit 2
      }
      Err(error) => return Err(error)
    }
    return
  }
  if "-h" in argv or "--help" in argv {
    io.write_stdout(fingerprint.USAGE + "\n\n" + fingerprint.HELP + "\n")
    exit 0
  }
  match fingerprint.parse_args(argv, checkout) {
    Ok(options) => io.write_stdout(fingerprint.report(options, checkout)?)
    Err(error) => {
      io.write_stderr(f"{fingerprint.USAGE}\nfingerprint.xsh: error: {error.message}\n")
      exit 2
    }
  }
}
