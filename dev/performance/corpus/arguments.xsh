##! The command-line reader of the corpus tools, with `argparse`'s refusals.
##!
##! `parse` reads `--name VALUE...` options of a fixed arity, `--name=VALUE`,
##! flags and positional operands, and refuses what `argparse` refused: a
##! missing operand, an option without its values, a value outside its choices
##! and unrecognized arguments. `refuse` prints the tool's usage and the
##! refusal to standard error and exits 2, as `argparse` did. Option names are
##! matched in full: abbreviations are not accepted.

use performance.cli_options as reader

## A command line that the tool refuses.
export error UsageError = Refused

## An option that takes `arity` values, optionally from a closed set.
export type Option = {name: Str, arity: Int, choices: List[Str]}

## The shape of one tool's command line. `required` and `optional` name its
## operands in order; `usage` is the text printed before a refusal.
export type Spec = {
  program: Str,
  usage: Str,
  options: List[Option],
  flags: List[Str],
  required: List[Str],
  optional: List[Str],
}

## What a command line holds: its operands in order, the values of each option
## given and the flags given.
export type Parsed = {operands: List[Str], values: Map[List[Str]], flags: List[Str]}

## Read the exact-name grammar and keep the witness tools' help flag.
export pure parse(spec: Spec, argv: List[Str]) -> Result[Parsed, Error] {
  let flags = [reader.switch(name) for name in spec.flags]
  let options = [
    reader.Option(name: option.name, kind: .Fixed(option.arity), choices: option.choices, integer: false, required: false)
    for option in spec.options
  ]
  match reader.read(flags + options, argv, .Witness, spec.required, spec.optional, []) {
    Err(reader.Refusal.Help) => Ok(Parsed(operands: [], values: {}, flags: ["--help"]))
    Err(reader.Refusal.Invalid {message}) => Err(UsageError.Refused(message))
    Err(other) => Err(other)
    Ok(parsed) => Ok(Parsed(...parsed))
  }
}

## The value of a one-value option as a path, or null when it was not given.
export pure path_option(parsed: Parsed, name: Str) -> Path? {
  guard name in parsed.values else { return null }
  fp"{parsed.values[name][0]}"
}

## Prints the refusal in `failure` under `spec.usage` to standard error.
export proc refuse(spec: Spec, failure: Error) [io] {
  eprint f"{spec.usage}\n{spec.program}: error: {failure.message}"
}
