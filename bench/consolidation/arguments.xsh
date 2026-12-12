##! The part of Python's `argparse` that the consolidation entry points used:
##! long options with unique-prefix abbreviation, `--name=value`, repeated
##! options, choices, `int` and `float` values, required options, required
##! positionals, `-h`/`--help`, and usage errors with status 2.

## One long option. `kind` is `"value"`, `"flag"` or `"append"`; `value_type` is
## `"str"`, `"int"` or `"float"`; empty `choices` accept any value.
export type Spec = {name: Str, kind: Str, value_type: Str, choices: List[Str], required: Bool}

## The parsed command line: the last value of each value option, every value
## of each repeated option, the flags given, and the positionals in order.
export type Parsed = {values: Map[Str], lists: Map[List[Str]], flags: List[Str], positional: List[Str]}

## A parse result: the parsed options, or the exit status of a refused or
## answered (`--help`) command line, whose text was already written.
export type Outcome = {options: Parsed?, status: Int}

error UsageError = Invalid

## A value option.
export pure value(name: Str, value_type = "str", choices: List[Str] = [], required = false) -> Spec {
  Spec(name:, kind: "value", value_type:, choices:, required:)
}

## A repeatable option whose values accumulate in order.
export pure repeated(name: Str, choices: List[Str] = []) -> Spec {
  Spec(name:, kind: "append", value_type: "str", choices:, required: false)
}

## A `store_true` option.
export pure flag(name: Str) -> Spec {
  Spec(name:, kind: "flag", value_type: "str", choices: [], required: false)
}

# Whether `word` looks like a negative number to `argparse`.
pure negative_number(word: Str) -> Bool {
  guard word.starts_with("-") and word.byte_len() > 1 else { return false }
  word.byte_slice(1).parse_float() is Ok(_)
}

# The option `word` names, allowing the unique prefixes `argparse` allows.
pure resolve(word: Str, specs: List[Spec]) -> Result[Spec?, UsageError] {
  for spec in specs {
    return Ok(spec) when spec.name == word
  }

  let matching = [spec for spec in specs if spec.name.starts_with(word)]
  guard matching.len() <= 1 else {
    fail .Invalid(f"ambiguous option: {word} could match {[spec.name for spec in matching].join(", ")}")
  }
  if matching.is_empty() { Ok(null) } else { Ok(matching[0]) }
}

# `text` checked against the type and choices of `spec`.
pure checked(spec: Spec, text: Str) -> Result[Str, UsageError] {
  if spec.value_type == "int" and text.trim().parse_int() is Err(_) {
    fail .Invalid(f"argument {spec.name}: invalid int value: '{text}'")
  }

  if spec.value_type == "float" and text.trim().parse_float() is Err(_) {
    fail .Invalid(f"argument {spec.name}: invalid float value: '{text}'")
  }

  if ! spec.choices.is_empty() and text not in spec.choices {
    let names = [f"'{choice}'" for choice in spec.choices].join(", ")
    fail .Invalid(f"argument {spec.name}: invalid choice: '{text}' (choose from {names})")
  }

  Ok(text)
}

# The parse of `argv`, or the usage error that refuses it; null for `--help`.
pure scan(argv: List[Str], specs: List[Spec], positionals: List[Str]) -> Result[Parsed?, UsageError] {
  var values: Map[Str] = {}
  var lists: Map[List[Str]] = {}
  var flags = []
  var loose = []
  var index = 0
  var literal = false
  while index < argv.len() {
    let word = argv[index]
    index += 1
    if literal or ! word.starts_with("-") or word == "-" or negative_number(word) {
      loose += [word]
      continue
    }

    if word == "--" {
      literal = true
      continue
    }

    return Ok(null) when word == "-h" or word == "--help" or (word.starts_with("--h") and "--help".starts_with(word))
    let split = if word.starts_with("--") { word.find("=") ?? -1 } else { -1 }
    let head = if split >= 0 { word.byte_slice(0, length: split) } else { word }
    let resolved = if head.starts_with("--") { resolve(head, specs)? } else { null }
    guard let spec = resolved else {
      loose += [word]
      continue
    }
    if spec.kind == "flag" {
      guard split < 0 else {
        fail .Invalid(f"argument {spec.name}: ignored explicit argument '{word.byte_slice(split + 1)}'")
      }
      flags += [spec.name] when spec.name not in flags
      continue
    }

    var text = ""
    if split >= 0 {
      text = word.byte_slice(split + 1)
    } else {
      guard index < argv.len() else { fail .Invalid(f"argument {spec.name}: expected one argument") }
      let next = argv[index]
      guard ! next.starts_with("-") or next == "-" or negative_number(next) else {
        fail .Invalid(f"argument {spec.name}: expected one argument")
      }
      text = next
      index += 1
    }

    let accepted = checked(spec, text)?
    if spec.kind == "append" {
      lists[spec.name] = [@lists.get(spec.name) ?? [], accepted]
    } else {
      values[spec.name] = accepted
    }
  }

  let given = if loose.len() < positionals.len() { loose.len() } else { positionals.len() }
  let missing = [spec.name for spec in specs if spec.required and spec.name not in values] + positionals[given..]
  guard missing.is_empty() else { fail .Invalid(f"the following arguments are required: {missing.join(", ")}") }
  let extra = loose[positionals.len()..]
  guard extra.is_empty() else { fail .Invalid(f"unrecognized arguments: {extra.join(" ")}") }
  Ok(Parsed(values:, lists:, flags:, positional: loose))
}

## Parse `argv` for program `prog`. `--help` prints `help`; a refused command
## line prints `usage` and the error on standard error and gives status 2.
export proc parse(
  argv: List[Str],
  specs: List[Spec],
  positionals: List[Str],
  prog: Str,
  usage: Str,
  help: Str,
) [error, io] -> Outcome {
  match scan(argv, specs, positionals) {
    Ok(found) => {
      if let parsed = found { return Outcome(parsed, 0) }
      io.write_stdout(help)
      Outcome(null, 0)
    }
    Err(refused) => {
      io.write_stderr(f"{usage}{prog}: error: {refused.message}\n")
      Outcome(null, 2)
    }
  }
}

## Refuse a parsed command line as `parser.error` does: usage and message on
## standard error; the caller exits 2.
export proc refuse(prog: Str, usage: Str, message: Str) [error, io] {
  io.write_stderr(f"{usage}{prog}: error: {message}\n")
}
