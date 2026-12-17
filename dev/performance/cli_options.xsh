##! The performance harnesses and corpus tools share one argument reader.
##! The adapters supply the grammar of the original tool and retain its own
##! usage text and exit conventions. See `read` for error precedence.

## The historical command-line contracts. Harnesses accept abbreviations;
## the span tools also preflight ambiguous names before processing help and
## fold `--` into adjacent operands. Witness tools require exact names.
export enum Grammar { Harness, Spans, Witness }

## Values per occurrence. Single and Fixed keep the last occurrence;
## Repeated collects all occurrences; Switch takes no value.
export enum Kind { Single, Repeated, Switch, Fixed(Int) }

## Successful parse, before adapting it to a caller's result type.
export type Parsed = {operands: List[Str], values: Map[List[Str]], flags: List[Str]}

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

## Python's `repr` of a string, for ASCII text: single quotes unless the text
## holds a single quote and no double quote, with the usual escapes.
export pure repr(text: Str) -> Str {
  let quote = if "'" in text and "\"" not in text { "\"" } else { "'" }
  var escaped = ""
  for character in text {
    if character == "\\" {
      escaped += "\\\\"
    } else if character == quote {
      escaped += "\\" + quote
    } else if character == "\n" {
      escaped += "\\n"
    } else if character == "\r" {
      escaped += "\\r"
    } else if character == "\t" {
      escaped += "\\t"
    } else if character < " " or character == "\u{7f}" {
      let code = bytes.from_text(character).byte_at(0) ?? 0
      let digits = "0123456789abcdef"
      escaped += "\\x" + digits[code / 16..code / 16 + 1] + digits[code % 16..code % 16 + 1]
    } else {
      escaped += character
    }
  }

  quote + escaped + quote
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

enum Word { Operand, Unknown, End, Help, Named(Option), Ambiguous(Str) }

pure classify(options: List[Option], grammar: Grammar, word: Str) -> Word {
  return Operand unless word.starts_with("-") and word != "-"
  return End when word == "--"
  let name = word.split("=")[0]
  if grammar == .Witness {
    return Operand when word.parse_int() is Ok(_)
    return Help when name in ["--help", "-h"]
  } else if grammar == .Harness {
    return Help when word == "-h" or (name.starts_with("--h") and "--help".starts_with(name))
  } else if word.starts_with("-h") {
    # A short cluster such as -hx runs help first, but -h=x refuses x.
    return Help unless name == "-h" and "=" in word
    return Named(switch("--help"))
  }

  for option in options {
    if option.name == name {
      return Unknown when grammar == .Witness and option.kind == .Switch and "=" in word
      return Named(option)
    }
  }
  return Unknown when grammar == .Witness
  if name.starts_with("--") {
    let matches = [option for option in options if option.name.starts_with(name)]
    if matches.len() > 1 {
      let shown = if grammar == .Spans { word } else { name }
      let names = [option.name for option in matches].join(", ")
      return Ambiguous(f"ambiguous option: {shown} could match {names}")
    }
    return Named(matches[0]) when matches.len() == 1
  }
  if negative_number(word) or " " in word { Operand } else { Unknown }
}

# Refuses a value that the option does not accept.
pure checked(option: Option, value: Str, grammar: Grammar) -> Result[Unit, Error] {
  if option.integer {
    let invalid = if grammar == .Spans { value.trim().parse_int() is Err(_) } else { integer_value(value) == null }
    if invalid {
      let shown = if grammar == .Spans { repr(value) } else { quoted(value) }
      return Err(Refusal.Invalid(f"argument {option.name}: invalid int value: {shown}"))
    }
  }
  if ! option.choices.is_empty() and value not in option.choices {
    let listed = [quoted(candidate) for candidate in option.choices].join(", ")
    return Err(Refusal.Invalid(f"argument {option.name}: invalid choice: {quoted(value)} (choose from {listed})"))
  }
}

## Scan argv once for option boundaries, then consume each occurrence. An
## invalid value wins over missing requirements, which win over extras.
## Required operand and option names are kept in diagnostic order.
export pure read(
  options: List[Option], argv: List[Str], grammar: Grammar,
  required: List[Str], optional: List[Str], required_options: List[Str],
) -> Result[Parsed, Error] {
  let names = if grammar == .Spans { [switch("--help"), @options] } else { options }
  var literal = false
  let kinds: List[Word] = collect {
    for word in argv {
      let kind = if literal { Operand } else { classify(names, grammar, word) }
      if let Ambiguous(message) = kind {
        return Err(Refusal.Invalid(message)) when grammar == .Spans
      }
      literal = true when kind is End
      yield kind
    }
  }
  var values: Map[List[Str]] = {}
  var flags = []
  var operands = []
  var extras = []
  let limit = required.len() + optional.len()
  var after_operand = false
  var index = 0
  while index < argv.len() {
    let word = argv[index]
    let kind = kinds[index]
    index += 1
    let adjacent = after_operand
    after_operand = false
    match kind {
      End => {
        let filling = operands.len() < limit and index < argv.len()
        if grammar == .Harness or (grammar == .Spans and !adjacent and !filling) {
          extras += [word]
        }
      }
      Help => return Err(Refusal.Help("help"))
      Ambiguous(message) => return Err(Refusal.Invalid(message))
      Unknown => extras += [word]
      Operand => {
        if grammar == .Witness or operands.len() < limit {
          operands += [word]
          after_operand = true
        } else {
          extras += [word]
        }
      }
      Named(option) => {
        let name = option.name
        let inline = if let at = word.find("=") { [word.byte_slice(at + 1)] } else { [] }
        if name == "--help" {
          guard inline.is_empty() else {
            return Err(Refusal.Invalid(f"argument -h/--help: ignored explicit argument {repr(inline[0])}"))
          }
          return Err(Refusal.Help("help"))
        }
        if option.kind == .Switch {
          guard inline.is_empty() else {
            return Err(Refusal.Invalid(f"argument {name}: ignored explicit argument {quoted(inline[0])}"))
          }
          flags += [name]
          continue
        }
        let arity = if let Fixed(count) = option.kind { count } else { 1 }
        var given = inline
        while given.len() < arity and index < argv.len() and kinds[index] is Operand {
          given += [argv[index]]
          index += 1
        }
        if given.len() != arity {
          let count = if arity == 1 { "one argument" } else { f"{arity} arguments" }
          return Err(Refusal.Invalid(f"argument {name}: expected {count}"))
        }
        for value in given {
          checked(option, value, grammar)
        }
        values[name] = if option.kind == .Repeated { (values.get(name) ?? []) + given } else { given }
      }
    }
  }
  var missing = required[operands.len()..]
  missing += [name for name in required_options if name not in values and name not in flags]
  if !missing.is_empty() {
    return Err(Refusal.Invalid(f"the following arguments are required: {missing.join(", ")}"))
  }
  # Witness diagnostics put excess operands before unknown options.
  extras = operands[limit..] + extras when operands.len() > limit
  if !extras.is_empty() {
    return Err(Refusal.Invalid(f"unrecognized arguments: {extras.join(" ")}"))
  }
  Ok(Parsed(operands:, values:, flags:))
}

## Read a harness command line. Switches appear as ["true"] in the value map.
export pure parse(options: List[Option], argv: List[Str]) -> Result[Map[List[Str]], Error] {
  let required = [option.name for option in options if option.required]
  let parsed = read(options, argv, .Harness, [], [], required)?
  var values = parsed.values
  for flag in parsed.flags {
    values[flag] = ["true"]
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
