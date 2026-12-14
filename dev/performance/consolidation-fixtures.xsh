##! Writes the consolidation fixtures of the first package shape: byte-stable
##! inputs and independently computed observable outputs.
##!
##!     xsh dev/performance/consolidation-fixtures.xsh -- DESTINATION
##!
##! `DESTINATION` must not exist. This replaces
##! `python3 bench/consolidation/fixtures.py DESTINATION`. It exits 2 for a
##! refused command line and 1 when the fixtures cannot be written.

use performance.consolidation_fixtures as fixtures

const USAGE = "usage: consolidation-fixtures.xsh [-h] destination\n"

const HELP = "\nGenerate byte-stable inputs and independently computed observable outputs.\n\npositional arguments:\n  destination\n\noptions:\n  -h, --help   show this help message and exit\n"

proc command(argv: List[Str]) [fs, io, error] -> Result[Int, Error] {
  if "-h" in argv or "--help" in argv {
    io.write_stdout(USAGE + HELP)
    return Ok(0)
  }

  if argv.len() != 1 {
    let refusal = if argv.is_empty() {
      "the following arguments are required: destination"
    } else {
      f"unrecognized arguments: {argv[1..].join(" ")}"
    }
    io.write_stderr(f"{USAGE}consolidation-fixtures.xsh: error: {refusal}\n")
    return Ok(2)
  }

  match fixtures.generate(fp"{argv[0]}", fixtures.PACKAGE_ROW_SHAPES[0]) {
    Ok(_) => Ok(0)
    Err(failure) => {
      io.write_stderr(f"consolidation-fixtures.xsh: {failure.message}\n")
      Ok(1)
    }
  }
}

exit command(args)?
