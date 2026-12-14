##! The command-line reader of the corpus tools, with `argparse`'s refusals.
##!
##! `parse` reads `--name VALUE...` options of a fixed arity, `--name=VALUE`,
##! flags and positional operands, and refuses what `argparse` refused: a
##! missing operand, an option without its values, a value outside its choices
##! and unrecognized arguments. `refuse` prints the tool's usage and the
##! refusal to standard error and exits 2, as `argparse` did. Option names are
##! matched in full: abbreviations are not accepted.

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

# A refusal in the words of `argparse`.
pure refusal(message: Str) -> Result[Parsed, Error] {
  Err(UsageError.Refused(message))
}

# Whether a word reads as an option rather than as a value.
pure is_option_word(word: Str) -> Bool {
  word.starts_with("-") and word != "-" and word.parse_int() is Err(_)
}

## Reads `argv` against `spec`. A failure is a `UsageError` whose message is
## the text after `PROGRAM: error: `.
export pure parse(spec: Spec, argv: List[Str]) -> Result[Parsed, Error] {
  var operands = []
  var values: Map[List[Str]] = {}
  var flags = []
  var unrecognized = []
  var index = 0
  var options_done = false
  while index < argv.len() {
    let word = argv[index]
    index += 1
    if options_done or !is_option_word(word) {
      operands += [word]
      continue
    }
    if word == "--" {
      options_done = true
      continue
    }
    let name = word.split("=")[0]
    if name == "-h" or name == "--help" {
      return Parsed(operands: [], values: {}, flags: ["--help"])
    }
    let inline = if "=" in word { [word[name.byte_len() + 1..]] } else { [] }
    if name in spec.flags and inline.is_empty() {
      flags += [name]
      continue
    }
    let matching = [option for option in spec.options if option.name == name]
    if matching.is_empty() {
      unrecognized += [word]
      continue
    }
    let option = matching[0]
    var given = inline
    while given.len() < option.arity and index < argv.len() and !is_option_word(argv[index]) {
      given += [argv[index]]
      index += 1
    }
    if given.len() != option.arity {
      let count = if option.arity == 1 { "one argument" } else { f"{option.arity} arguments" }
      return refusal(f"argument {name}: expected {count}")
    }
    for value in given {
      if !option.choices.is_empty() and value not in option.choices {
        let shown = [f"'{choice}'" for choice in option.choices].join(", ")
        return refusal(f"argument {name}: invalid choice: '{value}' (choose from {shown})")
      }
    }
    values[name] = given
  }
  let named = spec.required + spec.optional
  let missing = [name for name in spec.required[operands.len()..]]
  if !missing.is_empty() {
    return refusal(f"the following arguments are required: {missing.join(", ")}")
  }
  if operands.len() > named.len() {
    unrecognized = operands[named.len()..] + unrecognized
  }
  if !unrecognized.is_empty() {
    return refusal(f"unrecognized arguments: {unrecognized.join(" ")}")
  }
  Parsed(operands:, values:, flags:)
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
