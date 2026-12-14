##! Parses a command line the way Python's `argparse` read the performance
##! harnesses' options, so a port keeps its usage errors.
##!
##! A harness lists its long options as `Option` records and calls `parse`. The
##! parser accepts `--name value`, `--name=value` and an unambiguous prefix of a
##! name, takes a value that does not look like an option (a negative number
##! does not), keeps every occurrence of an option, and reports problems in
##! `argparse`'s order: an invalid value or a missing value as the word is read,
##! then the required options that are absent, then the words it did not
##! recognize. The caller prints its own usage text before the message.

## How an option takes values: `Single` once (a later occurrence wins),
## `Repeated` as often as it is given, `Switch` without a value.
export enum Kind { Single, Repeated, Switch }

## One long option. `choices`, when not empty, limits its values; `integer`
## requires a decimal integer; `required` makes its absence an error.
export type Option = {name: Str, kind: Kind, choices: List[Str], integer: Bool, required: Bool}

## Why the command line did not give values. `Help` is a request for the help
## text; `Invalid` carries the message that follows `PROGRAM: error: `.
export error Refusal = Help | Invalid(message: Str)

## An option that takes one value.
export pure single(name: Str, required = false) -> Option {
  Option(name:, kind: .Single, choices: [], integer: false, required:)
}

## An option that takes one of `choices`, once or repeatedly.
export pure choice(name: Str, choices: List[Str], kind: Kind = .Single) -> Option {
  Option(name:, kind:, choices:, integer: false, required: false)
}

## An option that takes one decimal integer.
export pure integer(name: Str) -> Option {
  Option(name:, kind: .Single, choices: [], integer: true, required: false)
}

## An option without a value.
export pure switch(name: Str) -> Option {
  Option(name:, kind: .Switch, choices: [], integer: false, required: false)
}

## What Python's `int(text)` reads: optional surrounding white space, an
## optional sign and decimal digits that may be separated by single
## underscores. Null for anything else.
export pure integer_value(text: Str) -> Int? {
  let trimmed = text.trim()
  let negative = trimmed.starts_with("-")
  let digits = if negative or trimmed.starts_with("+") { trimmed.byte_slice(1) } else { trimmed }
  let plain = digits.replace("_", with: "")
  let spaced = digits.starts_with("_") or digits.ends_with("_") or "__" in digits
  return null when digits.is_empty() or spaced or plain.is_empty() or ! plain.delete("0123456789").is_empty()
  if let Ok(magnitude) = plain.parse_int_decimal() {
    if negative { 0 - magnitude } else { magnitude }
  } else {
    null
  }
}

# Python's `repr` of text that holds no quote or escape.
pure quoted(text: Str) -> Str {
  "'" + text + "'"
}

# Whether `word` is an integer or a decimal number below a minus sign: such a
# word is a value, not an option.
pure negative_number(word: Str) -> Bool {
  return false unless word.starts_with("-") and word.byte_len() > 1
  let rest = word.byte_slice(1)
  let parts = rest.split(".")
  return rest.delete("0123456789").is_empty() when parts.len() == 1
  parts.len() == 2 and parts[0].delete("0123456789").is_empty() and ! parts[1].is_empty() and parts[1].delete(
    "0123456789",
  )
    .is_empty()
}

# Whether `word` can be an option's value: it does not start with a minus sign,
# or it is `-`, a number or a word with a space in it.
pure value_like(word: Str) -> Bool {
  ! word.starts_with("-") or word == "-" or negative_number(word) or " " in word
}

# The option that `word` names, exactly or by an unambiguous prefix, or null.
pure option_named(options: List[Option], word: Str) -> Result[Option?, Error] {
  let name = word.split("=")[0]
  guard name.starts_with("--") else { return Ok(null) }
  for option in options {
    return Ok(option) when option.name == name
  }

  let matches = [option for option in options if option.name.starts_with(name)]
  return Ok(null) when matches.is_empty()
  guard matches.len() == 1 else {
    return Err(
      Refusal.Invalid(f"ambiguous option: {name} could match {[option.name for option in matches].join(", ")}"),
    )
  }

  Ok(matches[0])
}

# Refuses a value that the option does not accept.
pure checked(option: Option, value: Str) -> Result[Unit, Error] {
  if option.integer and integer_value(value) == null {
    return Err(Refusal.Invalid(f"argument {option.name}: invalid int value: {quoted(value)}"))
  }

  if ! option.choices.is_empty() and value not in option.choices {
    let listed = [quoted(candidate) for candidate in option.choices].join(", ")
    return Err(Refusal.Invalid(f"argument {option.name}: invalid choice: {quoted(value)} (choose from {listed})"))
  }
}

## Reads `argv`. The result holds every given value of each option present,
## in order; a `Switch` holds `["true"]`. `-h` and `--help` (or a prefix of it)
## fail with `Help` when reached; any other problem fails with `Invalid`.
## Words that follow `--` are unrecognized.
export pure parse(options: List[Option], argv: List[Str]) -> Result[Map[List[Str]], Error] {
  var values: Map[List[Str]] = {}
  var extra = []
  var index = 0
  while index < argv.len() {
    let word = argv[index]
    index += 1
    if word == "-h" or (word.starts_with("--h") and "--help".starts_with(word.split("=")[0])) {
      return Err(Refusal.Help("help"))
    }

    if word == "--" {
      extra += argv[index - 1..]
      break
    }

    let named = option_named(options, word)?
    guard let option = named else {
      extra += [word]
      continue
    }

    if option.kind == .Switch {
      if let at = word.find("=") {
        return Err(
          Refusal.Invalid(f"argument {option.name}: ignored explicit argument {quoted(word.byte_slice(at + 1))}"),
        )
      }

      values[option.name] = ["true"]
      continue
    }

    var value = null
    if let at = word.find("=") {
      value = word.byte_slice(at + 1)
    } else if index < argv.len() and value_like(argv[index]) {
      value = argv[index]
      index += 1
    }

    guard let given = value else {
      return Err(Refusal.Invalid(f"argument {option.name}: expected one argument"))
    }

    checked(option, given)
    values[option.name] = if option.kind == .Repeated { [@values.get(option.name) ?? [], given] } else { [given] }
  }

  let missing = [option.name for option in options if option.required and option.name not in values]
  if ! missing.is_empty() {
    return Err(Refusal.Invalid(f"the following arguments are required: {missing.join(", ")}"))
  }

  if ! extra.is_empty() {
    return Err(Refusal.Invalid(f"unrecognized arguments: {extra.join(" ")}"))
  }

  Ok(values)
}

## The path that Python's `pathlib.Path` makes of `text`: repeated slashes and
## `.` components dropped, `..` kept, no trailing slash. Exactly two leading
## slashes stay two, as POSIX allows.
export pure normalized(text: Str) -> Path {
  let kept = [piece for piece in text.split("/") if piece != "" and piece != "."]
  let joined = kept.join("/")
  if text.starts_with("//") and ! text.starts_with("///") {
    fp"//{joined}"
  } else if text.starts_with("/") {
    fp"/{joined}"
  } else if joined == "" {
    p"."
  } else {
    fp"{joined}"
  }
}

## The last value of option `name`, or null when it was not given.
export pure last(values: Map[List[Str]], name: Str) -> Str? {
  let given = values.get(name) ?? []
  if given.is_empty() { null } else { given[-1] }
}
