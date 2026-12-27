##! Indexed AWK syntax and evaluation implemented in XSH.

use textio_a1 as tio

const RECORD_VARIABLES = ["ARGC", "RS", "FS", "IGNORECASE", "FIELDWIDTHS", "FPAT"]

# Messages are complete diagnostics without the leading "awk: ". Syntax errors
# exit 1 after parsing (as gawk does); runtime failures and refused features exit 2.
## The failure kinds of the awk interpreter: syntax errors exit 1, the rest 2.
export error AwkError = Syntax : Usage | Fatal(message: Str, pending: Str) : InvalidArgument | Plain(message: Str, pending: Str) : InvalidArgument

# TokCall is a name written immediately before "(". Only that spelling makes a
# user function call, so "v (a)" stays a concatenation as POSIX requires.
enum Token { TokWord(Str), TokCall(Str), TokNumber(Float), TokText(Str), TokRegex(Str), TokOp(Str), TokEnd }
enum Expression {
  Number(Float), Text(Str), RegexLiteral(Str), Variable(Str), Field(Int), Index(Str, List[Int]), Call(Str, List[Int]),
  Unary(Str, Int), Binary(Str, Int, Int), Assign(Str, Int, Int), Increment(Int, Float, Bool), Conditional(Int, Int, Int),
  Member(List[Int], Str), CommandInput(Int, Int?), GetlineMain(Int?), GetlineFile(Int?, Int),
}
# Print(arguments, is_printf, destination, mode): mode is "", ">", ">>" or "|".
enum Statement {
  Block(List[Int]), ExpressionStatement(Int), Print(List[Int], Bool, Int?, Str), If(Int, Int, Int?), While(Int, Int), Do(Int, Int),
  For(Int?, Int?, Int?, Int), Each(Str, Str, Int), Delete(Str, List[Int]?), Next, NextFile, Break, Continue, Exit(Int?), Return(Int?),
}
type Rule = {pattern: Int?, end: Int?, action: Int, site: Str}
type Function = {parameters: List[Str], body: Int, site: Str}
# Child ids address immutable expression and statement arenas, so recursive syntax
# never requires recursive XSH record types. `site` labels each statement with the
# source position runtime diagnostics report.
type Program = {expressions: List[Expression], statements: List[Statement], site: List[Str], begin: List[Int], end: List[Int], rules: List[Rule], functions: Map[Function], notes: List[Str], uses: List[Use], environ: Bool, grouped: List[Int]}
# A name seen as a variable, array or function call, kept for the checks that need every definition.
type Use = {name: Str, site: Str, call: Bool, argc: Int}
# A piece is one program source: the command-line text or one -f file.
type Piece = {label: Str, text: Str}
type Lexed = {tokens: List[Token], starts: List[Int], lines: List[Int], notes: List[Str]}
type Parser = {tokens: List[Token], starts: List[Int], lines: List[Int], at: Int, program: Program, printing: Bool, depth: Int, piece: Piece, loops: Int, context: Str, errors: List[Str], sandbox: Bool}
type Parsed[T] = {parser: Parser, value: T}
type Escaped = {content: Str, at: Int, notes: List[Str]}

# Names that mean nothing special under --traditional and --posix; they are
# renamed behind a control character so that a program's variables and
# functions of those names are ordinary ones.
const GNU_VARIABLES = ["IGNORECASE", "FIELDWIDTHS", "FPAT", "RT", "ERRNO", "PROCINFO"]
const GNU_FUNCTIONS = ["gensub", "asort", "asorti", "patsplit", "strtonum", "systime", "strftime", "mktime", "and", "or", "xor", "lshift", "rshift", "compl", "typeof", "isarray"]
const BUILTINS = ["length", "substr", "index", "split", "sub", "gsub", "match", "sprintf", "sin", "cos", "atan2", "exp", "log", "sqrt", "int", "rand", "srand", "tolower", "toupper", "system", "close", "fflush", "and", "or", "xor", "lshift", "rshift", "compl", "strtonum", "systime", "strftime", "mktime", "gensub", "asort", "asorti", "patsplit", "typeof", "isarray"]
# Names no function parameter may take: the POSIX built-in functions. GNU
# extension functions are accepted as parameter names.
const POSIX_BUILTINS = ["length", "substr", "index", "split", "sub", "gsub", "match", "sprintf", "sin", "cos", "atan2", "exp", "log", "sqrt", "int", "rand", "srand", "tolower", "toupper", "system", "close", "fflush"]
const SPECIAL_VARIABLES = ["ARGC", "ARGIND", "ARGV", "BINMODE", "CONVFMT", "ENVIRON", "ERRNO", "FIELDWIDTHS", "FILENAME", "FNR", "FPAT", "FS", "IGNORECASE", "LINT", "NF", "NR", "OFMT", "OFS", "ORS", "PREC", "PROCINFO", "RLENGTH", "ROUNDMODE", "RS", "RSTART", "RT", "SUBSEP", "TEXTDOMAIN"]
# The fewest and most arguments each built-in function accepts; sprintf and
# the bitwise functions that take any number are not listed.
const BUILTIN_ARITY: Map[List[Int]] = {
  length: [0, 1], substr: [2, 3], index: [2, 2], split: [2, 4], sub: [2, 3], gsub: [2, 3], match: [2, 3],
  sin: [1, 1], cos: [1, 1], atan2: [2, 2], exp: [1, 1], log: [1, 1], sqrt: [1, 1], int: [1, 1],
  rand: [0, 0], srand: [0, 1], tolower: [1, 1], toupper: [1, 1], system: [1, 1], close: [1, 2], fflush: [0, 1],
  lshift: [2, 2], rshift: [2, 2], compl: [1, 1], strtonum: [1, 1], systime: [0, 0], strftime: [0, 3],
  mktime: [1, 2], gensub: [3, 4], asort: [1, 3], asorti: [1, 3], patsplit: [2, 4], typeof: [1, 2], isarray: [1, 1],
}
const KEYWORDS = ["BEGIN", "END", "function", "func", "if", "else", "while", "for", "do", "break", "continue", "next", "nextfile", "exit", "return", "delete", "in", "getline", "print", "printf"]
const PRECEDENCE: Map[Int] = {"=": 1, "+=": 1, "-=": 1, "*=": 1, "/=": 1, "%=": 1, "^=": 1, "||": 3, "&&": 4, "~": 6, "!~": 6, "==": 7, "!=": 7, "<": 7, ">": 7, "<=": 7, ">=": 7, "+": 9, "-": 9, "*": 10, "/": 10, "%": 10, "^": 12}
const REGEX_SPECIAL = [".", "[", "]", "(", ")", "*", "+", "?", "{", "}", "|", "^", "$", "\\"]
const SIMPLE_ESCAPES: Map[Int] = {a: 7, b: 8, f: 12, n: 10, r: 13, t: 9, v: 11}
# GNU awk visits an array's subscripts in the order of its internal hash tables.
# The order is reproduced here from each element's insertion sequence number:
# a string-keyed array is a chained hash table that grows by fixed steps, a
# negative-integer-keyed array hashes integers into small buckets, and
# non-negative integer subscripts list in ascending order ahead of anything
# that does not fit them.
const TABLE_SIZES = [13, 127, 1021, 8191, 131071, 1048573, 8388593, 16777213, 33554393, 67108859, 134217689, 268435399, 536870909, 1073741789, 2147483647]
const MODULUS = 4294967296
const MAX_FIELD_INDEX = 10000000

pure syntax_error(message: Str) -> Error { AwkError.Syntax(message) }
pure runtime(message: Str) -> Error { AwkError.Fatal(message: f"fatal: {message}", pending: "") }
pure unsupported(message: Str) -> Error { AwkError.Fatal(message: f"fatal: unsupported: {message}", pending: "") }
pure digit(byte: Int) -> Bool { byte >= 48 and byte <= 57 }
pure letter(byte: Int) -> Bool { byte == 95 or (byte >= 65 and byte <= 90) or (byte >= 97 and byte <= 122) }
pure hex_digit(byte: Int) -> Bool { digit(byte) or (byte >= 65 and byte <= 70) or (byte >= 97 and byte <= 102) }
pure digit_value(byte: Int) -> Int { if digit(byte) { byte - 48 } else if byte >= 97 { byte - 87 } else { byte - 55 } }
# A numeric literal with a leading zero and only octal digits is octal in program
# text, as in GNU awk; input fields never reach this and keep decimal spelling.
pure octal_literal(text: Str) -> Bool {
  return false when text.byte_len() < 2 or text.byte_at(0) != 48
  for at in range(text.byte_len()) { return false when (text.byte_at(at) ?? 0) not in [48, 49, 50, 51, 52, 53, 54, 55] }
  true
}


# A located diagnostic as gawk prints it: the source line, then a caret under
# the offending column with the message.
pure caret_error(piece: Piece, offset: Int, message: Str, reported_line_shift = 0) -> Str {
  let source = bytes.from_text(piece.text)
  let at = if offset > source.len() { source.len() } else { offset }
  var line = 1
  var start = 0
  for index in range(at) { if source.byte_at(index) == 10 { line += 1; start = index + 1 } }
  var end = start
  while end < source.len() and source.byte_at(end) != 10 { end += 1 }
  let text = source[start..end].utf8() ?? ""
  # GNU awk pads the caret by bytes, not characters.
  let column = at - start
  let pad = [" " for _ in range(column)].join("")
  let reported = line + reported_line_shift
  f"{piece.label}:{reported}: {text}\nawk: {piece.label}:{reported}: {pad}^ {message}"
}

# Escape processing shared by string literals, option values and operand
# assignments. Unknown escapes keep the character and report a note.
pure escaped(source: Bytes, start: Int, quote: Int, hex_escapes: Bool) -> Result[Escaped] {
  var at = start
  var out = []
  var notes = []
  while at < source.len() {
    let byte = source.byte_at(at) ?? 0
    at += 1
    if byte == quote and quote >= 0 { return Ok({content: decode_lossy(bytes.from_ints(out)?)?, at: at, notes: notes}) }
    return Err(syntax_error("unterminated string")) when byte == 10 and quote >= 0
    if byte != 92 { out += [byte]; continue }
    if at >= source.len() { out += [92]; continue }
    let next = source.byte_at(at) ?? 0
    at += 1
    if next >= 48 and next <= 55 {
      var octal_value = next - 48
      var count = 0
      while count < 2 and (source.byte_at(at) ?? -1) >= 48 and (source.byte_at(at) ?? -1) <= 55 {
        octal_value = octal_value * 8 + (source.byte_at(at) ?? 48) - 48
        at += 1
        count += 1
      }
      out += [octal_value % 256]
    } else if next == 120 and ! hex_escapes {
      out += [120]
    } else if next == 120 {
      var hex_value = 0
      var count = 0
      while count < 2 and hex_digit(source.byte_at(at) ?? 0) {
        hex_value = hex_value * 16 + digit_value(source.byte_at(at) ?? 0)
        at += 1
        count += 1
      }
      if count == 0 { notes += ["no hex digits in `\\x' escape sequence"]; out += [120] } else { out += [hex_value] }
    } else if next == 10 { continue } else if next == 110 { out += [10] } else if next == 116 { out += [9] } else if next == 114 { out += [13] } else if next == 98 { out += [8] } else if next == 102 { out += [12] } else if next == 118 { out += [11] } else if next == 97 { out += [7] } else if next == 92 { out += [92] } else if next == 34 { out += [34] } else {
      let shown = bytes.from_ints([next])?.utf8() ?? "?"
      notes += [f"escape sequence `\\{shown}' treated as plain `{shown}'"]
      out += [next]
    }
  }
  if quote < 0 { Ok({content: decode_lossy(bytes.from_ints(out)?)?, at: at, notes: notes}) } else { Err(syntax_error("unterminated string")) }
}

# Reads a regular expression literal body: the text up to the closing slash,
# where a slash inside a bracket expression does not close it and "\/" is a
# slash. Returns -1 as the end when the literal is unterminated.
type Body = {content: Str, at: Int}
pure regex_body(source: Bytes, start: Int) -> Result[Body] {
  var at = start
  var out = []
  var bracket = false
  while at < source.len() {
    let byte = source.byte_at(at) ?? 0
    return Ok({content: "", at: -1}) when byte == 10
    if byte == 92 and at + 1 < source.len() {
      let next = source.byte_at(at + 1) ?? 0
      if next == 47 { out += [47] } else if next == 10 { } else { out += [92, next] }
      at += 2
      continue
    }
    if bracket {
      # A character class, equivalence class or collating element keeps its own closing bracket.
      let kind = source.byte_at(at + 1) ?? 0
      if byte == 91 and (kind == 58 or kind == 46 or kind == 61) {
        var close = at + 2
        while close + 1 < source.len() and source.byte_at(close) != 10 and ! (source.byte_at(close) == kind and source.byte_at(close + 1) == 93) { close += 1 }
        if close + 1 < source.len() and source.byte_at(close) == kind and source.byte_at(close + 1) == 93 {
          for index in range(at, close + 2) { out += [source.byte_at(index) ?? 0] }
          at = close + 2
          continue
        }
      }
      if byte == 93 { bracket = false }
      out += [byte]
      at += 1
      continue
    }
    if byte == 91 {
      bracket = true
      out += [91]
      at += 1
      if source.byte_at(at) == 94 { out += [94]; at += 1 }
      if source.byte_at(at) == 93 { out += [93]; at += 1 }
      continue
    }
    return Ok({content: bytes.from_ints(out)?.utf8()?, at: at + 1}) when byte == 47
    out += [byte]
    at += 1
  }
  Ok({content: "", at: -1})
}

# mode: 0 for GNU awk's own dialect, 1 for --traditional, 2 for --posix.
pure lex(piece: Piece, mode: Int) -> Result[Lexed] {
  let source = bytes.from_text(piece.text)
  var tokens: List[Token] = []
  var starts = []
  var lines = []
  var notes = []
  var at = 0
  var line = 1
  var counted = 0
  var operand = true
  while at < source.len() {
    let byte = source.byte_at(at) ?? 0
    if byte == 92 and source.byte_at(at + 1) == 10 { at += 2; continue }
    if byte == 92 and source.byte_at(at + 1) == 13 and source.byte_at(at + 2) == 10 { at += 3; continue }
    if byte == 35 { while at < source.len() and source.byte_at(at) != 10 { at += 1 }; continue }
    if byte == 32 or byte == 9 or byte == 13 { at += 1; continue }
    while counted < at { if source.byte_at(counted) == 10 { line += 1 }; counted += 1 }
    let start = at
    if byte == 34 {
      let found = escaped(source, at + 1, byte, mode != 2)
      if let Ok(text) = found {
        for note in text.notes { notes += [f"{piece.label}:{line}: warning: {note}"] }
        tokens += [TokText(text.content)]
        at = text.at
      } else {
        # GNU awk names the line where the string was cut short, which is
        # later than the opening quote when backslash-newline continued it;
        # a backslash ending the text continues it over the newline appended.
        var stop = start + 1
        var continued = 0
        while stop < source.len() and source.byte_at(stop) != 10 {
          if source.byte_at(stop) == 92 {
            if source.byte_at(stop + 1) == 10 { continued += 1 }
            stop += 2
          } else { stop += 1 }
        }
        if stop >= source.len() and source.byte_at(source.len() - 1) == 92 { continued += 1 }
        return Err(syntax_error(caret_error(piece, start, "unterminated string", continued)))
      }
      starts += [start]
      lines += [line]
      operand = false
      continue
    }
    if byte == 47 and operand {
      let body = regex_body(source, at + 1)?
      if body.at < 0 { return Err(syntax_error(caret_error(piece, start + 1, "unterminated regexp"))) }
      tokens += [TokRegex(body.content)]
      starts += [start]
      lines += [line]
      at = body.at
      operand = false
      continue
    }
    if mode == 0 and byte == 48 and (source.byte_at(at + 1) == 120 or source.byte_at(at + 1) == 88) and hex_digit(source.byte_at(at + 2) ?? 0) {
      let digits = at + 2
      at = digits
      while hex_digit(source.byte_at(at) ?? 0) { at += 1 }
      var value = 0.0
      for position in range(digits, at) { value = value * 16.0 + digit_value(source.byte_at(position) ?? 0).float() }
      tokens += [TokNumber(value)]
      starts += [start]
      lines += [line]
      operand = false
      continue
    }
    if digit(byte) or (byte == 46 and digit(source.byte_at(at + 1) ?? 0)) {
      at += 1
      while digit(source.byte_at(at) ?? 0) { at += 1 }
      if source.byte_at(at) == 46 {
        at += 1
        while digit(source.byte_at(at) ?? 0) { at += 1 }
      }
      if source.byte_at(at) == 101 or source.byte_at(at) == 69 {
        var look = at + 1
        if source.byte_at(look) == 43 or source.byte_at(look) == 45 { look += 1 }
        if digit(source.byte_at(look) ?? 0) {
          while digit(source.byte_at(look) ?? 0) { look += 1 }
          at = look
        }
      }
      let text = source[start..at] as Str
      var value = 0.0
      if mode == 0 and octal_literal(text) {
        for position in range(start, at) { value = value * 8.0 + digit_value(source.byte_at(position) ?? 48).float() }
      } else { value = (if text.ends_with(".") { text + "0" } else { text }) as Float }
      tokens += [TokNumber(value)]
      starts += [start]
      lines += [line]
      operand = false
      continue
    }
    if letter(byte) {
      at += 1
      while letter(source.byte_at(at) ?? 0) or digit(source.byte_at(at) ?? 0) { at += 1 }
      let word = source[start..at] as Str
      var named = word
      if mode != 0 and (word in GNU_VARIABLES or word in GNU_FUNCTIONS or (mode == 2 and word == "func")) { named = "\u{1}" + word }
      tokens += [if source.byte_at(at) == 40 { TokCall(named) } else { TokWord(named) }]
      starts += [start]
      lines += [line]
      operand = word in ["print", "printf", "return", "exit", "in", "delete", "else", "do", "if", "while", "for"]
      continue
    }
    let pair = source[at..at + (if at + 1 < source.len() { 2 } else { 1 })].utf8() ?? "\u{1}"
    var op = pair
    if pair in ["++", "--", "==", "!=", "<=", ">=", "&&", "||", "!~", "+=", "-=", "*=", "/=", "%=", "^=", ">>", "|&"] or (pair == "**" and mode != 2) {
      at += 2
      if pair == "**" {
        if source.byte_at(at) == 61 { op = "^="; at += 1 } else { op = "^" }
      }
    } else {
      op = source[at..at + 1].utf8() ?? "\u{1}"
      if op not in ["{", "}", "(", ")", "[", "]", ",", "$", ";", "\n", "?", ":", "+", "-", "*", "/", "%", "^", "!", "<", ">", "=", "~", "|", "@"] {
        return Err(syntax_error(caret_error(piece, start, "syntax error")))
      }
      at += 1
    }
    operand = op not in [")", "]", "++", "--"]
    tokens += [TokOp(op)]
    starts += [start]
    lines += [line]
  }
  let size = source.len()
  Ok({tokens: tokens + [TokEnd], starts: [@starts, size], lines: [@lines, line], notes: notes})
}

pure spelling(token: Token) -> Str { match token { TokWord(word) | TokCall(word) => word; TokOp(op) => op; else => "" } }
pure peek(p: Parser) -> Token { p.tokens[p.at] }
pure peek_at(p: Parser, offset: Int) -> Token { p.tokens.get(p.at + offset) ?? TokEnd }
pure is_at(p: Parser, content: Str) -> Bool { spelling(peek(p)) == content }
pure advance(parser: Parser) -> Parser { var p = parser; p.at += 1; p }
pure token_start(p: Parser) -> Int { p.starts.get(p.at) ?? 0 }
pure label_here(p: Parser) -> Str { f"{p.piece.label}:{p.lines.get(p.at) ?? 1}" }
# The line GNU awk has reached when it reports an error found with the token
# at the parser position as lookahead: that token's line, or the last line of
# the source when none remains.
pure lookahead_line(p: Parser) -> Int {
  return p.lines.get(p.at) ?? 1 when peek(p) != TokEnd
  let lines = p.piece.text.split("\n").len()
  let counted = if p.piece.text.ends_with("\n") { lines - 1 } else { lines }
  if counted < 1 { 1 } else { counted }
}
pure label_of(p: Parser, index: Int) -> Str { f"{p.piece.label}:{p.lines.get(index) ?? 1}" }

# The diagnostic for a token the grammar cannot accept.
pure unexpected(parser: Parser) -> Error {
  # GNU awk lexes the "@" of its directives before it rejects it, so the
  # error is found at the token after it.
  let p = if is_at(parser, "@") { advance(parser) } else { parser }
  # GNU awk has already consumed the newline when it complains about it, so
  # it names the following line while showing the line that holds the newline.
  if is_at(p, "\n") { return syntax_error(caret_error(p.piece, token_start(p), "unexpected newline or end of string", 1)) }
  return syntax_error(end_of_source_error(p)) when peek(p) == TokEnd
  syntax_error(caret_error(p.piece, token_start(p), "syntax error"))
}
# An error at the end of the program text. GNU awk appends a newline to
# command-line text and parses it as a token of its own: where the grammar
# accepts that newline the error is found one token later, on the last line;
# where it does not, the newline itself is the culprit and the line after it
# is named. After && || ? and : the lexer skips newlines itself and reports
# the end of the source in its own words, as it does for any program file
# that ends inside a rule.
pure end_of_source_error(p: Parser) -> Str {
  let label = p.piece.label
  let in_file = label != "cmd. line"
  let rows = p.piece.text.split("\n")
  let trailing_newline = p.piece.text.ends_with("\n")
  let counted = if trailing_newline { rows.len() - 1 } else { rows.len() }
  var last = p.at - 1
  while last >= 0 and spelling(p.tokens[last]) == "\n" { last -= 1 }
  if last < 0 { return caret_error(p.piece, token_start(p), "unexpected newline or end of string") }
  let previous = p.tokens[last]
  let symbol = spelling(previous)
  let end_of_file = "source files / command-line arguments must contain complete functions or rules"
  if symbol in ["&&", "||", "?", ":"] {
    let line = rows.len() + 1 + (if trailing_newline { 0 } else { 1 })
    let before = bytes.from_text(p.piece.text)[0..p.starts[last]].utf8() ?? ""
    let pieces_before = before.split("\n")
    let pad = [" " for _ in range(pieces_before[-1].byte_len())].join("")
    return f"{label}:{line}: (END OF FILE)\nawk: {label}:{line}: {pad}^ {end_of_file}"
  }
  var depth = 0
  var pending_conditionals = 0
  for index in range(last + 1) {
    let text = spelling(p.tokens[index])
    if text in ["(", "["] { depth += 1 }
    if text in [")", "]"] { depth -= 1 }
    if text == "?" { pending_conditionals += 1 }
    if text == ":" { pending_conditionals -= 1 }
  }
  let ends_operand = match previous { TokOp(op) => op in [")", "]", "++", "--"]; TokWord(word) => word != "in"; else => true }
  let absorbed = symbol in [",", ";", "{", "}"] or (depth <= 0 and pending_conditionals <= 0 and ends_operand)
  let line = if absorbed { counted } else { counted + 1 }
  let shown = rows[counted - 1]
  if in_file {
    let column = if trailing_newline or shown.is_empty() { 0 } else { shown.byte_len() - 1 }
    let pad = [" " for _ in range(column)].join("")
    return f"{label}:{line}: (END OF FILE)\nawk: {label}:{line}: {pad}^ {end_of_file}"
  }
  let pad = [" " for _ in range(shown.byte_len())].join("")
  f"{label}:{line}: {shown}\nawk: {label}:{line}: {pad}^ unexpected newline or end of string"
}
pure require(parser: Parser, content: Str) -> Result[Parser] {
  if is_at(parser, content) { Ok(advance(parser)) } else { Err(unexpected(parser)) }
}
pure skip_newlines(parser: Parser) -> Parser {
  var p = parser
  while is_at(p, "\n") { p.at += 1 }
  p
}
pure separators(parser: Parser) -> Parser {
  var p = parser
  while is_at(p, ";") or is_at(p, "\n") { p.at += 1 }
  p
}
pure name(parser: Parser) -> Result[Parsed[Str]] {
  match peek(parser) { TokWord(word) | TokCall(word) => Ok({parser: advance(parser), value: word}); else => Err(unexpected(parser)) }
}
pure expression_node(parser: Parser, node: Expression) -> Parsed[Int] {
  var p = parser
  let id = p.program.expressions.len()
  p.program.expressions += [node]
  {parser: p, value: id}
}
pure statement_node(parser: Parser, node: Statement) -> Parsed[Int] {
  var p = parser
  let id = p.program.statements.len()
  p.program.statements += [node]
  p.program.site += [label_here(p)]
  {parser: p, value: id}
}

# The tokens that can start an operand of an implicit concatenation.
pure starts_operand(p: Parser) -> Bool {
  match peek(p) {
    TokNumber(_) | TokText(_) | TokRegex(_) => true
    TokWord(word) => word not in ["else", "in", "while", "BEGIN", "END", "function", "func", "if", "for", "do", "break", "continue", "next", "nextfile", "exit", "return", "delete", "print", "printf"] and word != "getline"
    TokCall(_) => true
    TokOp(symbol) => symbol in ["$", "(", "++", "--", "!", "-", "+"]
    else => false
  }
}

pure expression_list(parser: Parser, end: Str) -> Result[Parsed[List[Int]]] {
  var p = parser
  var ids = []
  return Ok({parser: advance(p), value: ids}) when is_at(p, end)
  loop {
    let parsed = expression(p, 0)?
    p = parsed.parser
    ids += [parsed.value]
    return Ok({parser: advance(p), value: ids}) when is_at(p, end)
    return Err(unexpected(p)) unless is_at(p, ",")
    p = skip_newlines(advance(p))
  }
}

# Builtins may be written with a space before "(" (GNU awk); user functions may not.
pure word_term(parser: Parser, word: Str, tight: Bool) -> Result[Parsed[Int]] {
  if is_at(parser, "(") and (tight or word in BUILTINS) {
    let args = expression_list(advance(parser), ")")?
    var after = args.parser
    if word in BUILTIN_ARITY {
      let limits = BUILTIN_ARITY.get(word) ?? [0, 0]
      if args.value.len() < limits[0] or args.value.len() > limits[1] {
        return Err(syntax_error(caret_error(after.piece, after.starts[after.at - 1], f"{args.value.len()} is invalid as number of arguments for {word}")))
      }
    }
    if word not in BUILTINS {
      after.program.uses += [Use(name: word, site: label_here(parser), call: true, argc: args.value.len())]
      for index in range(args.value.len()) {
        if is_regex_literal(after.program, args.value[index]) { after.program.notes += [f"{label_of(after, after.at - 1)}: warning: regexp constant for parameter #{index + 1} yields boolean value"] }
      }
    }
    if word in ["sub", "gsub"] and args.value.len() == 3 {
      let changeable = after.program.expressions[args.value[2]] is (Variable(_) | Index(_, _) | Field(_) | Text(_) | Number(_))
      if ! changeable { return Err(syntax_error(caret_error(after.piece, after.starts[after.at - 1], f"{word} third parameter is not a changeable object"))) }
    }
    if word == "index" and args.value.len() == 2 and is_regex_literal(after.program, args.value[1]) {
      return Err(AwkError.Plain(message: f"{label_here(parser)}: fatal: index: regexp constant as second argument is not allowed", pending: ""))
    }
    if after.sandbox and word == "system" { return Err(AwkError.Plain(message: f"{label_here(parser)}: fatal: 'system' function not allowed in sandbox mode", pending: "")) }
    return Ok(expression_node(after, Call(word, args.value)))
  }
  if word in BUILTINS and word != "length" { return Err(syntax_error(caret_error(parser.piece, token_start(parser), "syntax error"))) }
  var noted = parser
  noted.program.uses += [Use(name: word, site: label_of(parser, parser.at - 1), call: false, argc: 0)]
  if is_at(noted, "[") {
    let args = expression_list(advance(noted), "]")?
    return Ok(expression_node(args.parser, Index(word, args.value)))
  }
  # A bare length is the length of the current record, not a variable.
  return Ok(expression_node(noted, Call(word, []))) when word == "length"
  Ok(expression_node(noted, Variable(word)))
}
# A regexp constant standing on its own; one wrapped in parentheses is not
# diagnosed by GNU awk and is recorded in grouped.
pure is_regex_literal(program: Program, id: Int) -> Bool {
  return false when id in program.grouped
  match program.expressions[id] { RegexLiteral(_) => true; else => false }
}
# The value of an expression built only from numeric literals, which GNU awk
# folds while parsing; null when it depends on anything else, including a
# parenthesized operand. A division by zero is not folded.
pure constant_value(program: Program, id: Int) -> Float? {
  return null when id in program.grouped
  match program.expressions[id] {
    Number(n) => n
    Unary(op, child) => {
      let inner = constant_value(program, child)
      return null when inner == null
      return 0.0 - inner when op == "-"
      return if inner == 0.0 { 1.0 } else { 0.0 } when op == "!"
      null
    }
    Binary(op, left, right) => {
      let a = constant_value(program, left)
      let b = constant_value(program, right)
      return null when a == null or b == null
      let x = a
      let y = b
      return x + y when op == "+"
      return x - y when op == "-"
      return x * y when op == "*"
      return x / y when op == "/" and y != 0.0
      return x.pow(y) when op == "^"
      null
    }
    else => null
  }
}
# A parenthesized variable is a value, not a place to assign.
pure lvalue(program: Program, id: Int) -> Bool {
  return false when id in program.grouped
  match program.expressions[id] { Variable(_) | Field(_) | Index(_, _) => true; else => false }
}
pure is_field_post_increment(program: Program, id: Int) -> Bool {
  if let Increment(target, _, true) = program.expressions[id] {
    match program.expressions[target] {
      Field(_) => true
      else => false
    }
  } else {
    false
  }
}
# The optional variable after "getline"; without one the record becomes $0.
pure getline_target(parser: Parser) -> Result[Parsed[Int?]] {
  match peek(parser) {
    TokWord(word) => {
      return Ok({parser: parser, value: null}) when word in KEYWORDS or word in BUILTINS
      let advanced = advance(parser)
      if is_at(advanced, "[") {
        let keys = expression_list(advance(advanced), "]")?
        let node = expression_node(keys.parser, Index(word, keys.value))
        return Ok({parser: node.parser, value: node.value})
      }
      let node = expression_node(advanced, Variable(word))
      Ok({parser: node.parser, value: node.value})
    }
    TokOp(op) => {
      return Ok({parser: parser, value: null}) when op != "$"
      let child = expression(advance(parser), 14)?
      let node = expression_node(child.parser, Field(child.value))
      Ok({parser: node.parser, value: node.value})
    }
    else => Ok({parser: parser, value: null})
  }
}

pure expression(parser: Parser, minimum: Int) -> Result[Parsed[Int]] {
  var p = parser
  if p.depth >= 128 { return Err(syntax_error(caret_error(p.piece, token_start(p), "expression nesting limit exceeded"))) }
  p.depth += 1
  let token = peek(p)
  let begin = p
  p = advance(p)
  var first: Parsed[Int] = Parsed(parser: p, value: 0)
  match token {
    TokNumber(number_value) => { first = expression_node(p, Number(number_value)) }
    TokText(content) => { first = expression_node(p, Text(content)) }
    TokRegex(pattern) => {
      if let Err(failure) = check_regex(pattern) { return Err(syntax_error(f"{label_of(begin, begin.at)}: error: {failure.message}")) }
      first = expression_node(p, RegexLiteral(pattern))
      for warning in regex_warnings(pattern) { first.parser.program.notes += [f"{label_of(begin, begin.at)}: warning: {warning}"] }
    }
    TokWord(word) => {
      if word == "getline" {
        let target = getline_target(p)?
        if is_at(target.parser, "<") {
          if target.parser.sandbox { return Err(AwkError.Plain(message: f"{label_here(target.parser)}: fatal: redirection not allowed in sandbox mode", pending: "")) }
          let file = expression(advance(target.parser), 9)?
          first = expression_node(file.parser, GetlineFile(target.value, file.value))
        } else {
          first = expression_node(target.parser, GetlineMain(target.value))
        }
      } else if word in KEYWORDS and word != "in" {
        return Err(unexpected(begin))
      } else { first = word_term(p, word, false)? }
    }
    TokCall(word) => {
      return Err(unexpected(begin)) when word in KEYWORDS
      first = word_term(p, word, true)?
    }
    TokOp(op) => {
      return Err(unexpected(p)) when op == "@"
      if op == "(" {
        let printing = p.printing
        p.printing = false
        let inner = expression(p, 0)?
        var after = inner.parser
        if is_at(after, ",") {
          var keys = [inner.value]
          while is_at(after, ",") {
            let next = expression(skip_newlines(advance(after)), 0)?
            keys += [next.value]
            after = next.parser
          }
          after = require(after, ")")?
          return Err(unexpected(after)) unless is_at(after, "in")
          let array = name(advance(after))?
          first = expression_node(array.parser, Member(keys, array.value))
        } else {
          first = {parser: require(after, ")")?, value: inner.value}
          if is_regex_literal(first.parser.program, inner.value) or lvalue(first.parser.program, inner.value) or constant_value(first.parser.program, inner.value) != null {
            first.parser.program.grouped += [inner.value]
          }
        }
        first.parser.printing = printing
      } else if op == "$" {
        let child = expression(p, 14)?
        first = expression_node(child.parser, Field(child.value))
      } else if op in ["!", "+", "-"] {
        let child = expression(p, 11)?
        first = expression_node(child.parser, Unary(op, child.value))
      } else if op in ["++", "--"] {
        let child = expression(p, 13)?
        if ! lvalue(child.parser.program, child.value) {
          # A prefix increment of a postfix one is rejected after both operators; of a non-place, at the operand.
          let nested = child.parser.program.expressions[child.value] is Increment(_, _, _)
          return Err(unexpected(if nested { child.parser } else { p }))
        }
        first = expression_node(child.parser, Increment(child.value, if op == "++" { 1.0 } else { -1.0 }, false))
      } else { return Err(unexpected(begin)) }
    }
    else => { return Err(unexpected(begin)) }
  }
  p = first.parser
  var left = first.value
  var relational = false
  loop {
    let op = spelling(peek(p))
    # "str"++ is not a postfix increment: the operator then starts a concatenated prefix increment.
    if minimum <= 13 and op in ["++", "--"] and lvalue(p.program, left) {
      let next = expression_node(advance(p), Increment(left, if op == "++" { 1.0 } else { -1.0 }, true))
      p = next.parser
      left = next.value
      continue
    }
    if minimum <= 2 and op == "?" {
      let yes = expression(skip_newlines(advance(p)), 0)?
      let no = expression(skip_newlines(require(yes.parser, ":")?), 2)?
      let next = expression_node(no.parser, Conditional(left, yes.value, no.value))
      p = next.parser
      left = next.value
      continue
    }
    if p.printing and (op == ">" or op == ">>" or op == "|") and ! (op == "|" and spelling(peek_at(p, 1)) == "getline") { break }
    if minimum <= 8 and op == "|" and spelling(peek_at(p, 1)) == "getline" {
      if p.sandbox { return Err(AwkError.Plain(message: f"{label_here(p)}: fatal: redirection not allowed in sandbox mode", pending: "")) }
      let target = getline_target(advance(advance(p)))?
      let next = expression_node(target.parser, CommandInput(left, target.value))
      p = next.parser
      left = next.value
      relational = false
      continue
    }
    return Err(unsupported("coprocess operator `|&'")) when op == "|&"
    if op == "|" and spelling(peek_at(p, 1)) != "getline" { return Err(unexpected(advance(p))) }
    if minimum <= 5 and op == "in" {
      let array = name(advance(p))?
      let next = expression_node(array.parser, Member([left], array.value))
      p = next.parser
      left = next.value
      relational = false
      continue
    }
    let known = PRECEDENCE.get(op) ?? 0
    let concat = known == 0 and starts_operand(p)
    let power = if concat { 8 } else { known }
    # An assignment whose target is already parsed binds to that target even as the right operand, as in $1==$1="x".
    let assigns = power == 1 and minimum <= 8 and lvalue(p.program, left)
    break when power == 0 or (power < minimum and ! assigns)
    if power == 1 and ! lvalue(p.program, left) {
      if is_field_post_increment(p.program, left) {
        let value = expression(skip_newlines_after(p, op), 1)?
        return Err(syntax_error(caret_error(value.parser.piece, token_start(value.parser), "cannot assign a value to the result of a field post-increment expression")))
      }
      return Err(unexpected(p))
    }
    if power == 7 {
      return Err(unexpected(p)) when relational
      relational = true
    } else { relational = false }
    let operator = if concat { "concat" } else { op }
    let right = if concat { expression(p, 9)? } else { expression(skip_newlines_after(p, op), if power == 1 or power == 12 { power } else { power + 1 })? }
    var after_right = right.parser
    if (op == "/" or op == "%") and ! concat and power != 1 and constant_value(after_right.program, right.value) == 0.0 {
      let tail = if op == "%" { " in `%'" } else { "" }
      after_right.errors += [f"{label_of(after_right, after_right.at - 1)}: error: division by zero attempted{tail}"]
    }
    if (op == "~" or op == "!~") and is_regex_literal(after_right.program, left) {
      after_right.program.notes += [f"{label_of(after_right, after_right.at - 1)}: warning: regular expression on left of `~' or `!~' operator"]
    }
    let next = expression_node(after_right, if power == 1 { Assign(operator, left, right.value) } else { Binary(operator, left, right.value) })
    p = next.parser
    left = next.value
  }
  p.depth -= 1
  Ok({parser: p, value: left})
}
# A newline may follow && and || as well as a comma or opening brace.
pure skip_newlines_after(parser: Parser, op: Str) -> Parser {
  var p = advance(parser)
  if op in ["&&", "||"] { p = skip_newlines(p) }
  p
}

pure terminated(p: Parser) -> Bool { peek(p) == TokEnd or spelling(peek(p)) in [";", "\n", "}"] }
pure add_error(parser: Parser, message: Str) -> Parser {
  var p = parser
  p.errors += [f"{label_here(p)}: error: {message}"]
  p
}
pure block(parser: Parser) -> Result[Parsed[Int]] {
  var p = separators(require(parser, "{")?)
  let body = collect {
    while ! is_at(p, "}") {
      return Err(unexpected(p)) when peek(p) == TokEnd
      let next = statement(p)?
      p = separators(next.parser)
      yield next.value
    }
  }
  Ok(statement_node(advance(p), Block(body)))
}
pure optional_expression(parser: Parser, end: Str) -> Result[Parsed[Int?]] {
  return Ok({parser: advance(parser), value: null}) when is_at(parser, end)
  let parsed = expression(parser, 0)?
  Ok({parser: require(parsed.parser, end)?, value: parsed.value})
}
# A simple statement ends at a separator, a closing brace or the end of the text.
pure finish_simple(parsed: Parsed[Int]) -> Result[Parsed[Int]] {
  if terminated(parsed.parser) { Ok(parsed) } else { Err(unexpected(parsed.parser)) }
}
pure statement(parser: Parser) -> Result[Parsed[Int]] {
  var p = parser
  if p.depth >= 128 { return Err(syntax_error(caret_error(p.piece, token_start(p), "statement nesting limit exceeded"))) }
  p.depth += 1
  let here = label_here(p)
  let next = statement_inner(p)?
  p = next.parser
  p.depth -= 1
  p.program.site[next.value] = here
  Ok({parser: p, value: next.value})
}
# True when the parenthesized group opening at the current token is followed by
# a print terminator or redirection, making it the argument list of print.
pure group_is_argument_list(p: Parser) -> Bool {
  var depth = 0
  var at = p.at
  while at < p.tokens.len() {
    let token = p.tokens[at]
    let symbol = spelling(token)
    return false when token == TokEnd
    if symbol == "(" { depth += 1 }
    if symbol == ")" {
      depth -= 1
      if depth == 0 {
        let after = spelling(p.tokens.get(at + 1) ?? TokEnd)
        return (p.tokens.get(at + 1) ?? TokEnd) == TokEnd or after in [";", "\n", "}", ">", ">>", "|"]
      }
    }
    at += 1
  }
  false
}
pure statement_inner(parser: Parser) -> Result[Parsed[Int]] {
  var p = skip_newlines(parser)
  return Ok(statement_node(advance(p), Block([]))) when is_at(p, ";")
  return block(p) when is_at(p, "{")
  let word = spelling(peek(p))
  if word == "if" {
    let condition = expression(require(advance(p), "(")?, 0)?
    let yes = statement(skip_newlines(require(condition.parser, ")")?))?
    p = separators(yes.parser)
    var no = null
    if is_at(p, "else") { let branch = statement(skip_newlines(advance(p)))?; p = branch.parser; no = branch.value } else { p = yes.parser }
    return Ok(statement_node(p, If(condition.value, yes.value, no)))
  }
  if word == "while" {
    let condition = expression(require(advance(p), "(")?, 0)?
    var inner = require(condition.parser, ")")?
    if is_at(inner, ";") {
      let empty = statement_node(advance(inner), Block([]))
      return Ok(statement_node(empty.parser, While(condition.value, empty.value)))
    }
    inner.loops += 1
    let body = statement(skip_newlines(inner))?
    var after = body.parser
    after.loops -= 1
    return Ok(statement_node(after, While(condition.value, body.value)))
  }
  if word == "do" {
    var inner = skip_newlines(advance(p))
    inner.loops += 1
    let body = statement(inner)?
    var after = body.parser
    after.loops -= 1
    p = require(separators(after), "while")?
    let condition = expression(require(p, "(")?, 0)?
    return finish_simple(statement_node(require(condition.parser, ")")?, Do(body.value, condition.value)))
  }
  if word == "for" {
    p = require(advance(p), "(")?
    if spelling(peek_at(p, 1)) == "in" and spelling(peek_at(p, 3)) == ")" {
      let key = name(p)?
      let array = name(require(key.parser, "in")?)?
      var inner = skip_newlines(require(array.parser, ")")?)
      inner.loops += 1
      let body = statement(inner)?
      var after = body.parser
      after.loops -= 1
      return Ok(statement_node(after, Each(key.value, array.value, body.value)))
    }
    let initial = optional_expression(p, ";")?
    let condition = optional_expression(skip_newlines(initial.parser), ";")?
    let step = optional_expression(skip_newlines(condition.parser), ")")?
    var inner = skip_newlines(step.parser)
    if is_at(inner, ";") {
      let empty = statement_node(advance(inner), Block([]))
      return Ok(statement_node(empty.parser, For(initial.value, condition.value, step.value, empty.value)))
    }
    inner.loops += 1
    let body = statement(inner)?
    var after = body.parser
    after.loops -= 1
    return Ok(statement_node(after, For(initial.value, condition.value, step.value, body.value)))
  }
  if word == "switch" and spelling(peek_at(p, 1)) == "(" { return Err(unsupported("switch statements")) }
  if word == "next" or word == "nextfile" {
    var after = advance(p)
    if p.context in ["BEGIN", "END"] { after = advance(add_error(p, f"`{word}' used in {p.context} action")) }
    return finish_simple(statement_node(after, if word == "next" { Next } else { NextFile }))
  }
  if word == "break" or word == "continue" {
    var after = advance(p)
    if p.loops == 0 {
      let message = if word == "break" { "`break' is not allowed outside a loop or switch" } else { "`continue' is not allowed outside a loop" }
      after = advance(add_error(add_error(p, message), message))
    }
    return finish_simple(statement_node(after, if word == "break" { Break } else { Continue }))
  }
  if word == "delete" {
    let target = name(advance(p))?
    p = target.parser
    var keys = null
    if is_at(p, "[") { let next = expression_list(advance(p), "]")?; p = next.parser; keys = next.value }
    return finish_simple(statement_node(p, Delete(target.value, keys)))
  }
  if word == "exit" or word == "return" {
    if word == "return" and p.context != "function" {
      return Err(syntax_error(caret_error(p.piece, token_start(p), "`return' used outside function context")))
    }
    p = advance(p)
    var value = null
    if ! terminated(p) { let next = expression(p, 0)?; p = next.parser; value = next.value }
    return finish_simple(statement_node(p, if word == "exit" { Exit(value) } else { Return(value) }))
  }
  if word in ["print", "printf"] {
    p = advance(p)
    var args = []
    if is_at(p, "(") and group_is_argument_list(p) {
      return Err(unexpected(advance(p))) when is_at(advance(p), ")")
      let next = expression_list(advance(p), ")")?
      p = next.parser
      args = next.value
    } else if ! terminated(p) and ! is_at(p, ">") and ! is_at(p, ">>") and ! is_at(p, "|") {
      loop {
        p.printing = true
        let next = expression(p, 0)?
        p = next.parser
        p.printing = false
        args += [next.value]
        break unless is_at(p, ",")
        p = skip_newlines(advance(p))
      }
    }
    var target = null
    var mode = ""
    if is_at(p, ">") or is_at(p, ">>") or is_at(p, "|") {
      if p.sandbox { return Err(AwkError.Plain(message: f"{label_here(p)}: fatal: redirection not allowed in sandbox mode", pending: "")) }
      mode = spelling(peek(p))
      let destination = expression(advance(p), 8)?
      p = destination.parser
      target = destination.value
    }
    return finish_simple(statement_node(p, Print(args, word == "printf", target, mode)))
  }
  let next = expression(p, 0)?
  finish_simple(statement_node(next.parser, ExpressionStatement(next.value)))
}

# Parses one program piece into the shared program: functions, BEGIN and END
# actions, and pattern-action rules.
pure parse_piece(program: Program, piece: Piece, sandbox: Bool, mode: Int) -> Result[Parsed[Int]] {
  let lexed = lex(piece, mode)?
  var p = Parser(tokens: lexed.tokens, starts: lexed.starts, lines: lexed.lines, at: 0, program:, printing: false, depth: 0, piece:, loops: 0, context: "", errors: [], sandbox:)
  for note in lexed.notes { p.program.notes += [note] }
  if TokWord("ENVIRON") in lexed.tokens { p.program.environ = true }
  p = skip_newlines(p)
  while peek(p) != TokEnd {
    let word = spelling(peek(p))
    if word == ";" {
      p = skip_newlines(advance(p))
      p.errors += [f"{p.piece.label}:{lookahead_line(p)}: each rule must have a pattern or an action part"]
      continue
    }
    if word in ["BEGINFILE", "ENDFILE"] and spelling(peek_at(p, 1)) == "{" {
      return Err(unsupported(f"{word} rules"))
    }
    if word in ["function", "func"] {
      let function_name = name(advance(p))?
      let location = label_here(p)
      if function_name.value in KEYWORDS or function_name.value in ["switch", "case", "default", "BEGINFILE", "ENDFILE"] {
        return Err(syntax_error(caret_error(piece, token_start(advance(p)), "syntax error")))
      }
      if function_name.value in BUILTINS {
        return Err(syntax_error(caret_error(piece, token_start(advance(p)), f"`{function_name.value}' is a built-in function, it cannot be redefined")))
      }
      p = require(function_name.parser, "(")?
      if function_name.value in SPECIAL_VARIABLES or function_name.value in ["FUNCTAB", "SYMTAB"] {
        p.errors += [f"{location}: error: function name `{function_name.value}' previously defined"]
      }
      var parameters = []
      if ! is_at(p, ")") {
        loop {
          let parameter_start = token_start(p)
          let parameter = name(p)?
          if parameter.value in KEYWORDS or parameter.value in POSIX_BUILTINS { return Err(syntax_error(caret_error(piece, parameter_start, "syntax error"))) }
          p = parameter.parser
          if parameter.value in SPECIAL_VARIABLES {
            p = add_error(p, f"function `{function_name.value}': parameter `{parameter.value}': POSIX disallows using a special variable as a function parameter")
          }
          if parameter.value == function_name.value { p = add_error(p, f"function `{function_name.value}': cannot use function name as parameter name") }
          if parameter.value in parameters {
            let first = 1 + [at for at in range(parameters.len()) if parameters[at] == parameter.value][0]
            p = add_error(p, f"function `{function_name.value}': parameter #{parameters.len() + 1}, `{parameter.value}', duplicates parameter #{first}")
          }
          parameters += [parameter.value]
          break when is_at(p, ")")
          p = skip_newlines(require(p, ",")?)
        }
      }
      p.context = "function"
      let body = block(skip_newlines(require(p, ")")?))?
      p = body.parser
      p.context = ""
      if function_name.value in p.program.functions { p.errors += [f"{location}: error: function name `{function_name.value}' previously defined"] }
      p.program.functions = p.program.functions.set(function_name.value, Function(parameters:, body: body.value, site: location))
    } else if word in ["BEGIN", "END"] {
      let after = advance(p)
      if is_at(after, "\n") or is_at(after, ";") or peek(after) == TokEnd {
        # GNU awk reports the line of the token that follows the rule's
        # terminator, or the last line of the source when none follows, and
        # keeps parsing to report further errors.
        var ahead = after
        if is_at(ahead, ";") { ahead = advance(ahead) }
        ahead = skip_newlines(ahead)
        ahead.errors += [f"{p.piece.label}:{lookahead_line(ahead)}: {word} blocks must have an action part"]
        p = ahead
        continue
      }
      var inner = after
      inner.context = word
      let body = block(inner)?
      p = body.parser
      p.context = ""
      if word == "BEGIN" { p.program.begin += [body.value] } else { p.program.end += [body.value] }
    } else {
      var pattern = null
      var end = null
      let site = label_here(p)
      if ! is_at(p, "{") { let next = expression(p, 0)?; p = next.parser; pattern = next.value }
      if is_at(p, ",") { let next = expression(skip_newlines(advance(p)), 0)?; p = next.parser; end = next.value }
      var action: Parsed[Int] = Parsed(parser: p, value: 0)
      if is_at(p, "{") {
        p.context = "main"
        action = block(p)?
        p = action.parser
        p.context = ""
      } else {
        return Err(unexpected(p)) unless terminated(p)
        action = statement_node(p, Print([], false, null, ""))
        p = action.parser
      }
      p.program.rules += [Rule(pattern:, end:, action: action.value, site:)]
    }
    # One semicolon may follow an item; newlines are free.
    p = skip_newlines(p)
    if is_at(p, ";") { p = skip_newlines(advance(p)) }
  }
  return Err(syntax_error(p.errors.join("\nawk: "))) unless p.errors.is_empty()
  Ok({parser: p, value: 0})
}

pure parse(pieces: List[Piece], sandbox: Bool, mode: Int) -> Result[Program] {
  var program = Program(expressions: [], statements: [], site: [], begin: [], end: [], rules: [], functions: {}, notes: [], uses: [], environ: false, grouped: [])
  for piece in pieces { program = parse_piece(program, piece, sandbox, mode)?.parser.program }
  var errors = []
  for seen in program.uses {
    continue when seen.name not in program.functions
    # A call with more arguments than declared draws a warning from GNU awk;
    # the BusyBox suite requires a quiet run, so it is only evaluated.
    if ! seen.call {
      errors += [f"{seen.site}: error: function `{seen.name}' called with space between name and `(',\nor used as a variable or an array"]
    }
  }
  return Err(syntax_error(errors.join("\nawk: "))) unless errors.is_empty()
  Ok(program)
}


# Input preserves spelling and numeric classification; string literals keep string
# comparison and truth semantics even when their spelling is a decimal number.
# Positive and negative NaN print differently in GNU awk, so NaN carries its sign.
enum Scalar { Empty, Numeric(Float), String(Str), Input(Str, Float?), Nan(Bool) }
type RecordField = Union[Str, Scalar]
const EMPTY_FIELD = Input("", null)

pure decimal_end(content: Str) -> Int? {
  var at = 0
  if content.byte_at(at) == 43 or content.byte_at(at) == 45 { at += 1 }
  var digits = 0
  while digit(content.byte_at(at) ?? 0) { at += 1; digits += 1 }
  if content.byte_at(at) == 46 { at += 1; while digit(content.byte_at(at) ?? 0) { at += 1; digits += 1 } }
  return null when digits == 0
  var end = at
  if content.byte_at(at) == 101 or content.byte_at(at) == 69 {
    at += 1
    if content.byte_at(at) == 43 or content.byte_at(at) == 45 { at += 1 }
    let start = at
    while digit(content.byte_at(at) ?? 0) { at += 1 }
    if at > start { end = at }
  }
  end
}
pure trimmed(content: Str) -> Str {
  var start = 0
  var end = content.byte_len()
  while start < end and (content.byte_at(start) ?? 0) in [9, 10, 11, 12, 13, 32] { start += 1 }
  while end > start and (content.byte_at(end - 1) ?? 0) in [9, 10, 11, 12, 13, 32] { end -= 1 }
  content.byte_slice(start, length: end - start)
}
# GNU awk reads "+inf", "-inf", "+nan" and "-nan" (sign required, four
# characters) as the special values; other spellings are plain strings.
# Returns 0 when plain is not special, 1 and 2 for +inf and -inf, 3 and 4 for
# +nan and -nan.
pure ieee_kind(plain: Str) -> Int {
  return 0 when plain.byte_len() != 4
  let sign = plain.byte_at(0) ?? 0
  return 0 when sign != 43 and sign != 45
  let word = plain.byte_slice(1, length: 3).lower()
  return if sign == 43 { 1 } else { 2 } when word == "inf"
  return if sign == 43 { 3 } else { 4 } when word == "nan"
  0
}
pure infinity() -> Float { let zero = 0.0; 1.0 / zero }
pure not_a_number() -> Float { let zero = 0.0; zero / zero }
pure input(content: Str) -> Result[Scalar] {
  return Ok(Input(content, content as Float)) when rx"^[ \t\n\r\x0b\x0c]*([+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?|[+-](?i:inf|nan))[ \t\n\r\x0b\x0c]*\z".matches(content)
  Ok(Input(content, null))
}
pure numeric_prefix(content: Str) -> Result[Float] {
  let plain = trimmed(content)
  let end = decimal_end(plain)
  if end == null {
    let kind = ieee_kind(plain)
    return Ok(infinity()) when kind == 1
    return Ok(-infinity()) when kind == 2
    return Ok(not_a_number()) when kind >= 3
    return Ok(0.0)
  }
  Ok(plain.byte_slice(0, length: end) as Float)
}
pure number(value: Scalar) -> Result[Float] {
  match value { Empty => Ok(0.0); Numeric(n) => Ok(n); Nan(_) => Ok(not_a_number()); String(content) => numeric_prefix(content); Input(content, n) => if n != null { Ok(n) } else { numeric_prefix(content) } }
}
pure numeric(value: Scalar) -> Bool { match value { Empty | Numeric(_) | Nan(_) => true; Input(_, n) => n != null; else => false } }
pure truth(value: Scalar) -> Result[Bool] {
  return Ok(number(value)? != 0.0) when numeric(value)
  Ok(match value { String(content) | Input(content, _) => ! content.is_empty(); else => false })
}
# NaN equals itself in XSH, so it is recognized as the non-infinite special.
pure is_nan(n: Float) -> Bool { n - n != 0.0 and ! (n > 0.0) and ! (n < 0.0) }
pure integer(value: Float) -> Result[Int] {
  if is_nan(value) or value >= 9223372036854775808.0 or value < -9223372036854775808.0 { return Ok(if is_nan(value) or value < 0.0 { -9223372036854775807 - 1 } else { 9223372036854775807 }) }
  if value < 0.0 { value.ceil() } else { value.floor() }
}
# The integer part of a float; floats this large have no fraction already.
pure truncate(n: Float) -> Float {
  return n when n - n != 0.0
  return n when n >= 4503599627370496.0 or n <= -4503599627370496.0
  let whole = (if n < 0.0 { n.ceil() } else { n.floor() }) ?? 0
  whole.float()
}
pure special_text(n: Float, negative_nan: Bool) -> Str {
  return if negative_nan { "-nan" } else { "+nan" } when is_nan(n)
  if n > 0.0 { "+inf" } else { "-inf" }
}
# Numbers print as integers when integral, and through the conversion format
# (CONVFMT or OFMT) otherwise, as GNU awk does.
pure float_text(n: Float, conversion: Str) -> Result[Str] {
  return Ok(special_text(n, true)) when n - n != 0.0
  return Ok("0") when n == 0.0 or n == -0.0
  return Ok(n.format_number("f", 0)?) when truncate(n) == n
  let parsed = parse_format(conversion, 1, [], 0)?
  let spec = parsed.format ?? DEFAULT_FORMAT
  if ! conversion.starts_with("%") or parsed.at != conversion.byte_len() or parsed.format == null or spec.conversion in ["s", "c", "%"] { return Err(runtime("invalid numeric conversion format")) }
  formatted(Numeric(n), spec, "%.6g")
}
pure plain_text(value: Scalar) -> Result[Str] {
  match value {
    Empty => Ok("")
    String(content) | Input(content, _) => Ok(content)
    Nan(positive) => Ok(if positive { "+nan" } else { "-nan" })
    Numeric(n) => float_text(n, "%.6g")
  }
}
pure scalar_text(value: Scalar, conversion: Str) -> Result[Str] {
  if let Numeric(n) = value {
    float_text(n, conversion)
  } else {
    plain_text(value)
  }
}

type Format = {conversion: Str, width: Int, precision: Int?, left: Bool, plus: Bool, space: Bool, zero: Bool, alternate: Bool, argument: Int?}
type ParsedFormat = {format: Format?, at: Int, argument: Int, literal: Str}
const DEFAULT_FORMAT: Format = Format(conversion: "s", width: 0, precision: null, left: false, plus: false, space: false, zero: false, alternate: false, argument: null)

# One conversion specification after "%". A specification GNU awk does not
# recognize is returned as literal text and printed unchanged. Stars consume
# arguments before the value; numeric rendering receives only the conversion
# and precision after flags, width and padding were interpreted here.
pure parse_format(format: Str, start: Int, values: List[Scalar], argument: Int) -> Result[ParsedFormat] {
  var at = start
  var arg = argument
  var spec = Format(conversion: "", width: 0, precision: null, left: false, plus: false, space: false, zero: false, alternate: false, argument: null)
  var look = at
  while digit(format.byte_at(look) ?? 0) { look += 1 }
  if look > at and format.byte_at(look) == 36 {
    spec.argument = format.byte_slice(at, length: look - at).parse_int_decimal()?
    at = look + 1
  }
  while at < format.byte_len() {
    let flag = format.byte_slice(at, length: 1)
    if flag == "-" { spec.left = true } else if flag == "+" { spec.plus = true } else if flag == " " { spec.space = true } else if flag == "0" { spec.zero = true } else if flag == "#" { spec.alternate = true } else if flag == "'" { } else { break }
    at += 1
  }
  if format.byte_at(at) == 42 {
    if arg >= values.len() { return Err(runtime("not enough arguments to satisfy format string")) }
    spec.width = integer(number(values[arg])?)?
    arg += 1
    at += 1
    if spec.width < 0 { spec.left = true; spec.width = -spec.width }
  } else {
    let begin = at
    while digit(format.byte_at(at) ?? 0) { at += 1 }
    if at > begin { spec.width = format.byte_slice(begin, length: at - begin).parse_int_decimal()? }
  }
  if format.byte_at(at) == 46 {
    at += 1
    if format.byte_at(at) == 42 {
      if arg >= values.len() { return Err(runtime("not enough arguments to satisfy format string")) }
      let precision = number(values[arg])? |> integer(_)?
      spec.precision = if precision < 0 { null } else { precision }
      arg += 1
      at += 1
    } else {
      let begin = at
      while digit(format.byte_at(at) ?? 0) { at += 1 }
      spec.precision = if at == begin { 0 } else { format.byte_slice(begin, length: at - begin).parse_int_decimal()? }
    }
  }
  if at < format.byte_len() and format.byte_slice(at, length: 1) in ["h", "l", "L", "q", "z", "j", "t"] { at += 1 }
  if at >= format.byte_len() { return Ok({format: null, at: at, argument: arg, literal: "%" + format.byte_slice(start)}) }
  let code = format.byte_slice(at, length: 1)
  if code not in ["s", "c", "d", "i", "o", "u", "x", "X", "f", "F", "e", "E", "g", "G", "a", "A", "%"] {
    # A character that is not a conversion (UTF-8 aware) is taken whole.
    let tail = format.byte_slice(at)
    let shown = tail[..1]
    return Ok({format: null, at: at + shown.byte_len(), argument: arg, literal: "%" + format.byte_slice(start, length: at - start) + shown})
  }
  if spec.width > 1000000 or (spec.precision ?? 0) > 1000000 { return Err(runtime("printf width or precision exceeds limit")) }
  spec.conversion = if code == "i" { "d" } else { code }
  Ok({format: spec, at: at + 1, argument: arg, literal: ""})
}
pure padding(char: Str, count: Int) -> Str {
  if count >= 0 {
    if let Ok(repeated) = char.repeat(count) { return repeated }
  }
  [char for _ in range(count)].join("")
}
pure utf8_char(code: Int) -> Str {
  return "�" when code < 0 or code > 1114111 or (code >= 55296 and code <= 57343)
  var encoded = []
  if code < 128 { encoded = [code] } else if code < 2048 { encoded = [192 + code / 64, 128 + code % 64] } else if code < 65536 { encoded = [224 + code / 4096, 128 + code / 64 % 64, 128 + code % 64] } else { encoded = [240 + code / 262144, 128 + code / 4096 % 64, 128 + code / 64 % 64, 128 + code % 64] }
  let encoded_bytes = bytes.from_ints(encoded) ?? b""
  encoded_bytes.utf8() ?? "\u{fffd}"
}
pure formatted(value: Scalar, spec: Format, conversion: Str) -> Result[Str] {
  let code = spec.conversion
  var result = ""
  var prefix = ""
  if code == "s" {
    result = scalar_text(value, conversion)?
    if spec.precision != null { result = result[..spec.precision] }
  } else if code == "c" {
    if numeric(value) {
      result = utf8_char(integer(number(value)?)?)
    } else {
      let content = scalar_text(value, conversion)?
      result = if content.is_empty() { "\0" } else { content[..1] }
    }
  } else {
    let n = number(value)?
    if n - n != 0.0 {
      result = special_text(n, if let Nan(positive) = value { ! positive } else { true })
      let count = spec.width - result.byte_len()
      if count > 0 { result = if spec.left { result + padding(" ", count) } else { padding(" ", count) + result } }
      return Ok(result)
    }
    let signed = code in ["d", "f", "F", "e", "E", "g", "G", "a", "A"]
    let precision = spec.precision ?? (if code in ["d", "o", "u", "x", "X"] { 1 } else { 6 })
    let integral_code = code in ["d", "o", "u", "x", "X"]
    if integral_code and (n >= 9223372036854775808.0 or n <= -9223372036854775808.0) {
      # Beyond the 64-bit range GNU awk prints the exact decimal digits.
      result = n.format_number("f", 0)?
    } else {
      result = n.format_number(code, precision)?
    }
    if signed {
      if result.starts_with("-") { prefix = "-"; result = result[1..] } else if spec.plus { prefix = "+" } else if spec.space { prefix = " " }
    }
    if spec.alternate {
      if code == "o" and ! result.starts_with("0") { prefix += "0" }
      if code == "x" and n != 0.0 { prefix += "0x" }
      if code == "X" and n != 0.0 { prefix += "0X" }
      if code in ["f", "F", "e", "E"] and precision == 0 {
        let exp = result.find("e") ?? result.find("E") ?? result.byte_len()
        result = result.byte_slice(0, length: exp) + "." + result.byte_slice(exp)
      }
      if code in ["g", "G"] {
        let exp = result.find("e") ?? result.find("E") ?? result.byte_len()
        var mantissa = result.byte_slice(0, length: exp)
        let digits = mantissa.delete(".")
        var leading = 0
        while leading < digits.byte_len() - 1 and digits.byte_at(leading) == 48 { leading += 1 }
        let significant = digits.byte_len() - leading
        if "." not in mantissa { mantissa += "." }
        let wanted = if precision == 0 { 1 } else { precision }
        if significant < wanted { mantissa += padding("0", wanted - significant) }
        result = mantissa + result.byte_slice(exp)
      }
    }
  }
  let count = spec.width - prefix.count_chars() - result.count_chars()
  if count > 0 {
    let zero = spec.zero and ! spec.left and code not in ["s", "c"] and (spec.precision == null or code in ["f", "F", "e", "E", "g", "G"])
    if spec.left { result += padding(" ", count) } else if zero { result = padding("0", count) + result } else { prefix = padding(" ", count) + prefix }
  }
  Ok(prefix + result)
}
pure printf(format: Str, values: List[Scalar], conversion: Str) -> Result[Str] {
  var at = 0
  var argument = 0
  var out = ""
  while at < format.byte_len() {
    guard format.byte_at(at) == 37 else {
      let next = format.find("%", at) ?? format.byte_len()
      out += format.byte_slice(at, length: next - at)
      at = next
      continue
    }
    let begin = at
    at += 1
    if format.byte_at(at) == 37 { out += "%"; at += 1; continue }
    let parsed = parse_format(format, at, values, argument)?
    let spec = parsed.format
    if spec == null { out += parsed.literal; at = parsed.at; argument = parsed.argument; continue }
    let used = spec ?? DEFAULT_FORMAT
    if used.conversion == "%" { out += "%"; at = parsed.at; continue }
    argument = parsed.argument
    at = parsed.at
    var index = argument
    if used.argument != null { index = used.argument - 1 }
    if index >= values.len() or index < 0 {
      let pad = padding(" ", begin + 1)
      return Err(runtime(f"not enough arguments to satisfy format string\n\t`{format}'\n\t{pad}^ ran out for this one"))
    }
    out += formatted(values[index], used, conversion)?
    if used.argument == null { argument += 1 }
  }
  Ok(out)
}

type Reader = {fd: Int, text: Str, at: Int, done: Bool, tail: Bytes, pollable: Bool, lossy: Bool, job: ProcessHandle?, name: Str, command: Bool}
type Writer = {fd: Int, pending: Str, job: ProcessHandle?, name: Str, command: Bool}
type Cell = {value: Scalar, seq: Int}
# kind is 1 when the first subscript was a non-negative integer, 2 for a
# negative one and 3 otherwise; size and growths track the hash table GNU awk
# would hold, which fixes the order a for-in loop visits the subscripts in.
type Table = {cells: Map[Cell], next: Int, kind: Int, size: Int, growths: List[Int]}

#
# The host POSIX engine works on bytes and does not know the GNU awk
# conventions (a leading star is literal, backslash escapes inside brackets,
# UTF-8 characters count as one). Patterns are rewritten for it, and subjects
# with non-ASCII text are matched in a one-byte-per-character alphabet whose
# offsets map back to the original bytes.

type Match = {start: Int, end: Int}
type Alphabet = {chars: Map[Str], free: List[Int], invalid: Str}

pure is_ascii_text(content: Str) -> Bool { content.byte_len() == content.count_chars() and "\0" not in content }
pure shown_char(code: Int) -> Str {
  let one = bytes.from_ints([code]) ?? b"?"
  one.utf8() ?? "?"
}
# The replacement for a pattern character: ASCII text passes through, other
# characters take their alphabet byte. Escaped when the byte is a metacharacter.
pure literal_char(character: Str, alphabet: Alphabet) -> Str {
  if character.byte_len() == 1 and character != "\0" { return if character in REGEX_SPECIAL { "\\" + character } else { character } }
  alphabet.chars.get(character) ?? character
}

pure ere_error(message: Str) -> Error { AwkError.Syntax(message) }

type ByteEscape = {value: Int, at: Int}
# An octal (\ooo) or hexadecimal (\xhh) escape at chars[at] == "\\" and the
# position after it; null for any other escape.
pure escape_byte(chars: List[Str], at: Int) -> ByteEscape? {
  return null when at + 1 >= chars.len() or chars[at] != "\\"
  let next = chars[at + 1]
  var cursor = at + 2
  if next in ["0", "1", "2", "3", "4", "5", "6", "7"] {
    var octal_value = digit_value(next.byte_at(0) ?? 48)
    var count = 1
    while count < 3 and cursor < chars.len() and chars[cursor] in ["0", "1", "2", "3", "4", "5", "6", "7"] {
      octal_value = octal_value * 8 + digit_value(chars[cursor].byte_at(0) ?? 48)
      cursor += 1
      count += 1
    }
    return {value: octal_value % 256, at: cursor}
  }
  if next == "x" {
    var hex_value = 0
    var count = 0
    while count < 2 and cursor < chars.len() and chars[cursor].byte_len() == 1 and hex_digit(chars[cursor].byte_at(0) ?? 0) {
      hex_value = hex_value * 16 + digit_value(chars[cursor].byte_at(0) ?? 48)
      cursor += 1
      count += 1
    }
    return {value: hex_value, at: cursor} when count > 0
  }
  null
}

# Translates one awk regular expression into the host's ERE dialect.
pure rx_translate(pattern: Str, alphabet: Alphabet) -> Result[Str] {
  let chars = pattern.split("")
  var out = []
  var at = 0
  var depth = 0
  var operand_start = true
  while at < chars.len() {
    let c = chars[at]
    if c == "\\" {
      return Err(ere_error("Trailing backslash")) when at + 1 >= chars.len()
      # Escaped bytes of a multibyte character, or stray bytes, stand for the same characters as in the subject.
      let first = escape_byte(chars, at)
      if first != null and first.value >= 128 {
        var raw: List[Int] = [first.value]
        var cursor = first.at
        loop {
          let more = escape_byte(chars, cursor)
          break when more == null or more.value < 128
          raw += [more.value]
          cursor = more.at
        }
        for character in decode_lossy(bytes.from_ints(raw)?)?.split("") { out += [literal_char(character, alphabet)] }
        at = cursor
        operand_start = false
        continue
      }
      let next = chars[at + 1]
      at += 2
      operand_start = false
      if next in SIMPLE_ESCAPES {
        let code = SIMPLE_ESCAPES.get(next) ?? 0
        out += [literal_char(shown_char(code), alphabet)]
      } else if next in ["0", "1", "2", "3", "4", "5", "6", "7"] {
        var octal_value = digit_value(next.byte_at(0) ?? 48)
        var count = 1
        while count < 3 and at < chars.len() and chars[at] in ["0", "1", "2", "3", "4", "5", "6", "7"] {
          octal_value = octal_value * 8 + digit_value(chars[at].byte_at(0) ?? 48)
          at += 1
          count += 1
        }
        out += [literal_char(shown_char(octal_value % 256), alphabet)]
      } else if next == "x" {
        var hex_value = 0
        var count = 0
        while count < 2 and at < chars.len() and chars[at].byte_len() == 1 and hex_digit(chars[at].byte_at(0) ?? 0) {
          hex_value = hex_value * 16 + digit_value(chars[at].byte_at(0) ?? 48)
          at += 1
          count += 1
        }
        out += [if count == 0 { "x" } else { shown_char(hex_value) |> literal_char(_, alphabet) }]
      } else if next == "`" {
        out += ["^"]
      } else if next == "'" {
        out += ["$"]
      } else if next in ["<", ">", "y", "B"] {
        out += [if next == "y" { r"\b" } else { "\\" + next }]
      } else if next in ["w", "W", "s", "S"] {
        out += ["\\" + next]
      } else if next in ["1", "2", "3", "4", "5", "6", "7", "8", "9"] {
        out += ["\\" + next]
      } else if next in REGEX_SPECIAL {
        out += ["\\" + next]
      } else if next == "/" or next == "\"" or next == "-" or next == "&" or next == "=" or next == "," or next == ";" or next == ":" or next == "'" or next == " " or next == "!" or next == "@" or next == "#" or next == "%" or next == "~" or next == "_" {
        out += [next]
      } else {
        out += [literal_char(next, alphabet)]
      }
      continue
    }
    if c == "[" {
      let translated = rx_bracket(chars, at, alphabet)?
      out += [translated.text]
      at = translated.at
      operand_start = false
      continue
    }
    if c == "(" {
      depth += 1
      out += ["("]
      at += 1
      operand_start = true
      continue
    }
    if c == ")" {
      # An unmatched close parenthesis is an ordinary character.
      if depth == 0 {
        out += ["\\)"]
        at += 1
        operand_start = false
        continue
      }
      depth -= 1
      out += [")"]
      at += 1
      operand_start = false
      continue
    }
    if c == "|" {
      out += ["|"]
      at += 1
      operand_start = true
      continue
    }
    if c == "^" or c == "$" {
      out += [c]
      at += 1
      # A repetition operator right after an anchor is literal in GNU syntax.
      operand_start = true
      continue
    }
    if c in ["*", "+", "?"] and operand_start {
      out += ["\\" + c]
      at += 1
      operand_start = false
      continue
    }
    if c == "{" {
      var end = at + 1
      var comma = false
      var low = ""
      var high = ""
      while end < chars.len() and chars[end].byte_len() == 1 and digit(chars[end].byte_at(0) ?? 0) { low += chars[end]; end += 1 }
      if end < chars.len() and chars[end] == "," {
        comma = true
        end += 1
        while end < chars.len() and chars[end].byte_len() == 1 and digit(chars[end].byte_at(0) ?? 0) { high += chars[end]; end += 1 }
      }
      if end < chars.len() and chars[end] == "}" and (! low.is_empty() or ! high.is_empty()) and ! operand_start {
        let min = if low.is_empty() { 0 } else { low.parse_int_decimal()? }
        if comma and ! high.is_empty() {
          let max = high.parse_int_decimal()?
          return Err(ere_error("Invalid content of \\{\\}")) when max < min
        }
        if min > 32767 or (high.is_empty() == false and (high.parse_int_decimal() ?? 0) > 32767) { return Err(ere_error("Regular expression too big")) }
        out += [f"{{{min}" + (if comma { "," + high } else { "" }) + "}"]
        at = end + 1
        continue
      }
      out += ["\\{"]
      at += 1
      operand_start = false
      continue
    }
    if c == "." and ! alphabet.invalid.is_empty() { out += ["[^" + alphabet.invalid + "]"] } else if c in [".", "$", "*", "+", "?", "]", "}"] { out += [c] } else { out += [literal_char(c, alphabet)] }
    at += 1
    operand_start = false
  }
  return Err(ere_error("Unmatched ( or \\(")) when depth != 0
  Ok(out.join(""))
}
type Bracket = {text: Str, at: Int}
# A bracket expression starting at chars[at] == "[". GNU awk lets a backslash
# escape inside brackets; equivalence and collating elements stand for their
# single character.
pure rx_bracket(chars: List[Str], start: Int, alphabet: Alphabet) -> Result[Bracket] {
  var at = start + 1
  var negate = false
  if at < chars.len() and chars[at] == "^" { negate = true; at += 1 }
  # A bracket with nothing after it is rejected before the matcher sees it.
  return Err(ere_error("Invalid regular expression")) when at >= chars.len()
  var items = []
  var has_close = false
  var has_dash = false
  var has_caret = false
  var first = true
  var closed = false
  while at < chars.len() {
    let c = chars[at]
    if c == "]" and ! first { closed = true; at += 1; break }
    first = false
    if c == "[" and at + 1 < chars.len() and chars[at + 1] in [":", "=", "."] {
      let kind = chars[at + 1]
      var end = at + 2
      var collation_name = ""
      while end + 1 < chars.len() and ! (chars[end] == kind and chars[end + 1] == "]") { collation_name += chars[end]; end += 1 }
      return Err(ere_error("Unmatched [, [^, [:, [., or [=")) when end + 1 >= chars.len()
      if kind == ":" { items += ["[:" + collation_name + ":]"] } else {
        return Err(ere_error("Invalid collation character")) when collation_name.count_chars() != 1
        if collation_name == "]" { has_close = true } else if collation_name == "-" { has_dash = true } else if collation_name == "^" { has_caret = true } else { items += [bracket_char(collation_name, alphabet)] }
      }
      at = end + 2
      continue
    }
    var current = c
    at += 1
    if c == "\\" and at < chars.len() {
      let next = chars[at]
      at += 1
      if next in SIMPLE_ESCAPES { current = shown_char(SIMPLE_ESCAPES.get(next) ?? 0) } else { current = next }
    }
    # A range: current-endpoint.
    if at + 1 < chars.len() and chars[at] == "-" and chars[at + 1] != "]" {
      var high = chars[at + 1]
      var after = at + 2
      if high == "\\" and after < chars.len() { high = chars[after]; after += 1 }
      if current.byte_len() > 1 or high.byte_len() > 1 {
        # A range over non-ASCII characters lists the alphabet members inside it.
        let low_code = code_point(current)
        let high_code = code_point(high)
        for pair in alphabet.chars.keys() {
          let code = code_point(pair)
          if code >= low_code and code <= high_code { items += [alphabet.chars.get(pair) ?? ""] }
        }
        if current.byte_len() == 1 and current not in ["]", "-", "^"] { items += [bracket_char(current, alphabet)] }
      } else {
        items += [bracket_char(current, alphabet) + "-" + bracket_char(high, alphabet)]
      }
      at = after
      if at + 1 < chars.len() and chars[at] == "-" and chars[at + 1] != "]" { return Err(ere_error("Invalid range end")) }
      continue
    }
    if current == "]" { has_close = true } else if current == "-" { has_dash = true } else if current == "^" { has_caret = true } else { items += [bracket_char(current, alphabet)] }
  }
  return Err(ere_error("Unmatched [, [^, [:, [., or [=")) unless closed
  let body = (if has_close { "]" } else { "" }) + items.join("") + (if negate { alphabet.invalid } else { "" }) + (if has_caret { "^" } else { "" }) + (if has_dash { "-" } else { "" })
  Ok({text: "[" + (if negate { "^" } else { "" }) + body + "]", at: at})
}
pure bracket_char(character: Str, alphabet: Alphabet) -> Str {
  return character when character.byte_len() == 1 and character != "\0"
  alphabet.chars.get(character) ?? character
}
pure code_point(character: Str) -> Int {
  let encoded = bytes.from_text(character)
  let lead = encoded.byte_at(0) ?? 0
  return lead when lead < 128
  var count = if lead >= 240 { 3 } else if lead >= 224 { 2 } else { 1 }
  var code = if lead >= 240 { lead - 240 } else if lead >= 224 { lead - 224 } else { lead - 192 }
  for index in range(1, count + 1) { code = code * 64 + ((encoded.byte_at(index) ?? 128) - 128) }
  code
}

# An alphabet mapping every distinct non-ASCII character of the pattern and
# subject to an unused control byte (all remaining ones to one shared byte).
pure make_alphabet(pattern: Str, subject: Str) -> Alphabet {
  var present = [false for _ in range(128)]
  let source = bytes.from_text(pattern + subject)
  for byte in source {
    if byte < 128 { present[byte] = true }
  }
  var free = [
    code
    for code in [1, 2, 3, 4, 5, 6, 7, 8, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 127]
    if ! present[code]
  ]
  var chars: Map[Str] = {}
  var next = 0
  for character in pattern + subject {
    if (character.byte_len() > 1 or character == "\0") and ! (character in chars) {
      if next < free.len() { chars = chars.set(character, shown_char(free[next])); next += 1 } else { chars = chars.set(character, shown_char(free[0])) }
    }
  }
  # Characters standing for invalid input bytes (U+10FF80 and up) never match
  # "." or a negated bracket expression.
  var invalid = ""
  for character in chars.keys() {
    if code_point(character) >= 1113984 { invalid += chars.get(character) ?? "" }
  }
  {chars: chars, free: free, invalid: invalid}
}

const NO_ALPHABET: Alphabet = Alphabet({}, [], "")

# The engine's word-boundary operators (\\<, \\>, \\y, \\B) know only ASCII word
# characters, as its \\w does. Beside other characters, one at the very start or
# end of a pattern without alternatives is answered by filtering its matches.
type Bounds = {lead: Str, body: Str, trail: Str}
pure split_boundaries(pattern: Str) -> Bounds {
  var body = pattern
  var lead = ""
  var trail = ""
  return {lead: lead, body: body, trail: trail} when "|" in pattern
  for operator in ["<", "y", "B"] {
    if lead.is_empty() and body.starts_with("\\" + operator) { lead = operator; body = body.byte_slice(2) }
  }
  for operator in [">", "y", "B"] {
    if trail.is_empty() and body.ends_with("\\" + operator) {
      var slashes = 0
      var at = body.byte_len() - 3
      while at >= 0 and body.byte_at(at) == 92 { slashes += 1; at -= 1 }
      if slashes % 2 == 0 { trail = operator; body = body.byte_slice(0, length: body.byte_len() - 2) }
    }
  }
  {lead: lead, body: body, trail: trail}
}
pure word_byte(byte: Int, marked: List[Bool]) -> Bool {
  return true when byte >= 128
  return true when byte >= 48 and byte <= 57
  return true when byte >= 65 and byte <= 90
  return true when byte >= 97 and byte <= 122
  return true when byte == 95
  marked[byte]
}
# Whether the lead and trail boundary conditions hold for a match.
pure boundaries_hold(subject: Bytes, start: Int, end: Int, lead: Str, trail: Str, marked: List[Bool]) -> Bool {
  if ! lead.is_empty() {
    let before = start > 0 and word_byte(subject.byte_at(start - 1) ?? 0, marked)
    let after = start < subject.len() and word_byte(subject.byte_at(start) ?? 0, marked)
    let boundary = before != after
    return false when lead == "<" and ! (! before and after)
    return false when lead == "y" and ! boundary
    return false when lead == "B" and boundary
  }
  if ! trail.is_empty() {
    let before = end > 0 and word_byte(subject.byte_at(end - 1) ?? 0, marked)
    let after = end < subject.len() and word_byte(subject.byte_at(end) ?? 0, marked)
    let boundary = before != after
    return false when trail == ">" and ! (before and ! after)
    return false when trail == "y" and ! boundary
    return false when trail == "B" and boundary
  }
  true
}
# Matches of a translated pattern over a byte subject, keeping only those
# whose boundary conditions hold.
pure engine_matches(translated: Str, subject: Bytes, bounds: Bounds, marked: List[Bool], ignore_case: Bool, first_nonempty: Bool) -> Result[List[Match]] {
  if bounds.lead.is_empty() and bounds.trail.is_empty() {
    if first_nonempty {
      let captures = regex.captures_bytes(translated, subject, 0, extended: true, ignore_case:)?
      return Ok([]) when captures.is_empty()
      if let hit = captures[0] {
        return Ok([{start: hit.start, end: hit.end}]) when hit.start < hit.end
      }
    }
    let hits = regex.find_bytes(translated, subject, extended: true, ignore_case:)?
    if first_nonempty {
      for hit in hits { return Ok([{start: hit.start, end: hit.end}]) when hit.start < hit.end }
      return Ok([])
    }
    return Ok([{start: hit.start, end: hit.end} for hit in hits])
  }
  var offset = 0
  let found: List[Match] = collect {
    while offset <= subject.len() {
      let caps = regex.captures_bytes(translated, subject, offset, extended: true, ignore_case:)?
      break when caps.is_empty()
      let span = caps[0] ?? {start: 0, end: 0}
      if boundaries_hold(subject, span.start, span.end, bounds.lead, bounds.trail, marked) {
        if ! first_nonempty or span.start < span.end {
          yield {start: span.start, end: span.end}
          break when first_nonempty
        }
        offset = if span.end > span.start { span.end } else { span.end + 1 }
      } else { offset = span.start + 1 }
    }
  }
  Ok(found)
}

# Non-overlapping leftmost-longest matches as byte offsets into the original
# text. Record splitting requests only the first nonempty match.
pure rx_matches(pattern: Str, content: Str, ignore_case: Bool, first_nonempty = false) -> Result[List[Match]] {
  if is_ascii_text(content) and is_ascii_text(pattern) {
    let translated = rx_translate(pattern, NO_ALPHABET)?
    return engine_matches(translated, bytes.from_text(content), {lead: "", body: translated, trail: ""}, [], ignore_case, first_nonempty)
  }
  let bounds = split_boundaries(pattern)
  var no_marks = [false for _ in range(128)]
  let alphabet = make_alphabet(pattern, content)
  let translated = rx_translate(bounds.body, alphabet)?
  let characters = content.split("")
  var mapped = []
  var offsets = []
  var position = 0
  for character in characters {
    offsets += [position]
    position += character.byte_len()
    if character.byte_len() == 1 and character != "\0" { mapped += [character.byte_at(0) ?? 0] } else {
      let shown = alphabet.chars.get(character) ?? "\u{80}"
      mapped += [if shown.byte_len() == 1 { shown.byte_at(0) ?? 1 } else { 1 }]
    }
  }
  offsets += [position]
  # Characters outside ASCII count as word characters for the boundary tests.
  for shown in alphabet.chars.values() {
    if shown.byte_len() == 1 { no_marks[shown.byte_at(0) ?? 0] = true }
  }
  let hits = engine_matches(translated, bytes.from_ints(mapped)?, bounds, no_marks, ignore_case, first_nonempty)?
  Ok([{start: offsets[hit.start], end: offsets[hit.end]} for hit in hits])
}
# Parse-time validation of a regular expression literal.
pure check_regex(pattern: Str) -> Result[Unit] {
  match rx_matches(pattern, "", false) {
    Ok(_) => Ok()
    Err(failure) => Err(syntax_error(f"{regex_message(failure.message)}: /{pattern}/"))
  }
}

# The wording GNU awk gives for failures the host engine words differently.
pure regex_message(message: Str) -> Str {
  return "Invalid character class name" when message == "Unknown character class name"
  return "Invalid range end" when message == "Invalid character range"
  message
}

# A bracket expression written as [:name:] outside another bracket is
# almost certainly a mistyped character class.
pure regex_warnings(pattern: Str) -> List[Str] {
  let chars = pattern.split("")
  var found = []
  var at = 0
  while at < chars.len() {
    if chars[at] == "\\" { at += 2; continue }
    if chars[at] != "[" { at += 1; continue }
    if let Ok(bracket) = rx_bracket(chars, at, NO_ALPHABET) {
      if bracket.at - at >= 4 and chars[at + 1] == ":" and chars[bracket.at - 2] == ":" {
        let component = chars[at..bracket.at].join("")
        found += [f"regexp component `{component}' should probably be `[{component}]'"]
      }
    
      at = bracket.at
    } else {
      return found
    }
  }
  found
}

# The leftmost-longest match with its parenthesized groups (index 0 is the
# whole match; null for groups that did not take part).
pure rx_captures(pattern: Str, content: Str, ignore_case: Bool) -> Result[List[Match?]] {
  if is_ascii_text(content) and is_ascii_text(pattern) {
    let translated = rx_translate(pattern, NO_ALPHABET)?
    let caps = regex.captures_bytes(translated, bytes.from_text(content), 0, extended: true, ignore_case:)?
    return Ok([if item == null { null } else { {start: item.start, end: item.end} } for item in caps])
  }
  let alphabet = make_alphabet(pattern, content)
  let translated = rx_translate(pattern, alphabet)?
  let characters = content.split("")
  var mapped = []
  var offsets = []
  var position = 0
  for character in characters {
    offsets += [position]
    position += character.byte_len()
    if character.byte_len() == 1 and character != "\0" { mapped += [character.byte_at(0) ?? 0] } else {
      let shown = alphabet.chars.get(character) ?? "\u{80}"
      mapped += [if shown.byte_len() == 1 { shown.byte_at(0) ?? 1 } else { 1 }]
    }
  }
  offsets += [position]
  let caps = regex.captures_bytes(translated, bytes.from_ints(mapped)?, 0, extended: true, ignore_case:)?
  Ok([if item == null { null } else { {start: offsets[item.start], end: offsets[item.end]} } for item in caps])
}


# How many bytes at the end of data start a UTF-8 sequence that continues in
# the next chunk (0 when the data ends on a character boundary).
pure incomplete_tail(data: Bytes) -> Int {
  let size = data.len()
  for back in range(1, 4) {
    break when back > size
    let byte = data.byte_at(size - back) ?? 0
    if byte >= 192 {
      let wanted = if byte >= 240 { 4 } else if byte >= 224 { 3 } else { 2 }
      return if wanted > back { back } else { 0 }
    }
    return 0 when byte < 128
  }
  0
}
type Chunk = {text: Str, tail: Bytes, lossy: Bool}
# Whether text holds a character standing for an input byte that is not valid UTF-8.
pure holds_mapped_bytes(text: Str) -> Bool {
  return false when text.byte_len() == text.count_chars()
  let encoded = bytes.from_text(text)
  for index in range(encoded.len() - 2) {
    if encoded.byte_at(index) == 244 and encoded.byte_at(index + 1) == 143 and (encoded.byte_at(index + 2) ?? 0) >= 190 { return true }
  }
  false
}
pure continuation(byte: Int) -> Bool { byte >= 128 and byte <= 191 }
# Text holds only valid UTF-8, so each byte of input that is not part of a valid
# sequence is kept as the private-use character U+10FF00 plus the byte (and
# turned back into that byte on output), as GNU awk keeps such bytes in place.
pure decode_lossy(data: Bytes) -> Result[Str] {
  let size = data.len()
  var at = 0
  let out = collect {
    while at < size {
      let byte = data.byte_at(at) ?? 0
      var width = 0
      if byte < 128 {
        width = 1
      } else if byte >= 194 and byte <= 223 {
        if at + 1 < size and continuation(data.byte_at(at + 1) ?? 0) { width = 2 }
      } else if byte >= 224 and byte <= 239 {
        if at + 2 < size {
          let second = data.byte_at(at + 1) ?? 0
          let lowest = if byte == 224 { 160 } else { 128 }
          let highest = if byte == 237 { 159 } else { 191 }
          if second >= lowest and second <= highest and continuation(data.byte_at(at + 2) ?? 0) { width = 3 }
        }
      } else if byte >= 240 and byte <= 244 {
        if at + 3 < size {
          let second = data.byte_at(at + 1) ?? 0
          let lowest = if byte == 240 { 144 } else { 128 }
          let highest = if byte == 244 { 143 } else { 191 }
          if second >= lowest and second <= highest and continuation(data.byte_at(at + 2) ?? 0) and continuation(
            data.byte_at(at + 3) ?? 0,
          ) {
            width = 4
          }
        }
      }

      if width > 0 {
        for index in range(width) { yield data.byte_at(at + index) ?? 0 }
        at += width
      } else {
        yield @[244, 143, 190 + (byte - 128) / 64, 128 + byte % 64]
        at += 1
      }
    }
  }
  Ok(bytes.from_ints(out)?.utf8()?)
}
pure decode_chunk(carry: Bytes, fresh: Bytes) -> Result[Chunk] {
  let data = if carry.is_empty() { fresh } else { bytes.concat([carry, fresh]) }
  if let Ok(text) = data.utf8() {
    Ok({text: text, tail: b"", lossy: false})
  } else {
    let keep = incomplete_tail(data)
    let head = if keep > 0 { data[0..data.len() - keep] } else { data }
    let rest = if keep > 0 { data[data.len() - keep..] } else { b"" }
    if let Ok(text) = head.utf8() {
      Ok({text: text, tail: rest, lossy: false})
    } else {
      Ok({text: decode_lossy(head)?, tail: rest, lossy: true})
    }
  }
}
# The bytes to write for text that may hold mapped input bytes.
pure output_bytes(text: Str, lossy: Bool) -> Bytes {
  let encoded = bytes.from_text(text)
  return encoded unless lossy
  let size = encoded.len()
  var at = 0
  let out = collect {
    while at < size {
      let byte = encoded.byte_at(at) ?? 0
      if byte == 244 and at + 3 < size and encoded.byte_at(at + 1) == 143 and (encoded.byte_at(at + 2) ?? 0) >= 190 and (encoded.byte_at(
        at + 2,
      ) ?? 0) <= 191 {
        yield 128 + ((encoded.byte_at(at + 2) ?? 190) - 190) * 64 + (encoded.byte_at(at + 3) ?? 128) - 128
        at += 4
      } else {
        yield byte
        at += 1
      }
    }
  }
  bytes.from_ints(out) ?? encoded
}
# Reads another chunk into the reader's buffer; sets done at end of input.
proc fill(source: Reader) -> Result[Reader] {
  var r = source
  return Ok(r) when r.done
  if r.at > 0 and r.at >= 1048576 {
    r.text = r.text.byte_slice(r.at)
    r.at = 0
  }
  loop {
    if r.pollable {
      let ready = unix.poll_fd(r.fd, ["readable"], 3600000)?
      continue when ready.is_empty()
    }
    let chunk = unix.read_fd(r.fd, 65536)?
    if chunk.is_empty() {
      r.done = true
      if ! r.tail.is_empty() {
        r.text += decode_lossy(r.tail)?
        r.tail = b""
        r.lossy = true
      }
      return Ok(r)
    }
    let decoded = decode_chunk(r.tail, chunk)?
    r.tail = decoded.tail
    if decoded.lossy { r.lossy = true }
    continue when decoded.text.is_empty()
    r.text += decoded.text
    return Ok(r)
  }
}

type Scan = {kind: Int, content: Str, next: Int, terminator: Str}
# kind: 0 = need more input, 1 = a record, 2 = end of input.
pure scan_record(text: Str, position: Int, separator: Str, done: Bool, ignore_case: Bool) -> Result[Scan] {
  let size = text.byte_len()
  if position >= size {
    return Ok({kind: if done { 2 } else { 0 }, content: "", next: position, terminator: ""})
  }
  if separator.is_empty() {
    var at = position
    while at < size and text.byte_at(at) == 10 { at += 1 }
    if at >= size { return Ok({kind: if done { 2 } else { 0 }, content: "", next: at, terminator: ""}) }
    let blank = text.find("\n\n", at)
    if blank == null {
      return Ok({kind: 0, content: "", next: at, terminator: ""}) unless done
      var end = size
      while end > at and text.byte_at(end - 1) == 10 { end -= 1 }
      return Ok({kind: 1, content: text.byte_slice(at, length: end - at), next: size, terminator: ""})
    }
    let first = blank
    var after = first + 2
    while after < size and text.byte_at(after) == 10 { after += 1 }
    if after >= size and ! done { return Ok({kind: 0, content: "", next: at, terminator: ""}) }
    return Ok({kind: 1, content: text.byte_slice(at, length: first - at), next: after, terminator: text.byte_slice(first, length: after - first)})
  }
  if separator.count_chars() == 1 and ! ignore_case {
    let found = text.find(separator, position)
    if found == null {
      return Ok({kind: 0, content: "", next: position, terminator: ""}) unless done
      return Ok({kind: 1, content: text.byte_slice(position), next: size, terminator: ""})
    }
    let at = found
    return Ok({kind: 1, content: text.byte_slice(position, length: at - position), next: at + separator.byte_len(), terminator: separator})
  }
  let rest = text.byte_slice(position)
  let hits = rx_matches(separator, rest, ignore_case, first_nonempty: true)?
  if let Ok(hit) = hits.get(0) {
    # A match that reaches the end of the buffered text might extend with more input.
    if hit.end >= rest.byte_len() and ! done { return Ok({kind: 0, content: "", next: position, terminator: ""}) }
    return Ok({kind: 1, content: rest.byte_slice(0, length: hit.start), next: position + hit.end, terminator: rest.byte_slice(hit.start, length: hit.end - hit.start)})
  }
  return Ok({kind: 0, content: "", next: position, terminator: ""}) unless done
  Ok({kind: 1, content: rest, next: size, terminator: ""})
}
type Read = {reader: Reader, record: Str?, terminator: Str}
proc finish_literal_record(source: Reader, separator: Str) -> Result[Read] {
  var r = source
  var terminator = ""
  let pieces: List[Str] = collect {
    yield r.text.byte_slice(r.at)
    loop {
      r.text = ""
      r.at = 0
      r = fill(r)?
      if let at = r.text.find(separator) {
        yield r.text.byte_slice(0, length: at)
        r.at = at + separator.byte_len()
        terminator = separator
        break
      }
      yield r.text
      break when r.done
    }
  }
  if terminator.is_empty() { r.at = r.text.byte_len() }
  Ok({reader: r, record: pieces.join(""), terminator: terminator})
}
proc read_record(source: Reader, separator: Str, ignore_case: Bool) -> Result[Read] {
  var r = source
  loop {
    let scanned = scan_record(r.text, r.at, separator, r.done, ignore_case)?
    if scanned.kind == 1 {
      r.at = scanned.next
      return Ok({reader: r, record: scanned.content, terminator: scanned.terminator})
    }
    return Ok({reader: r, record: null, terminator: ""}) when scanned.kind == 2
    if r.at < r.text.byte_len() and ! ignore_case and separator.count_chars() == 1 {
      return finish_literal_record(r, separator)
    }
    r = fill(r)?
  }
}

#
pure next_table_size(size: Int) -> Int {
  for candidate in TABLE_SIZES { return candidate when candidate > size }
  size
}
# 1 for a non-negative integer subscript, 2 for a negative one, 3 otherwise.
pure subscript_kind(key: Str) -> Int {
  let size = key.byte_len()
  return 3 when size == 0 or size > 18
  var at = 0
  var negative = false
  if key.byte_at(0) == 45 { negative = true; at = 1 }
  return 3 when at >= size
  return 3 when (key.byte_at(at) ?? 0) == 48 and (size - at > 1 or negative)
  for position in range(at, size) { return 3 unless digit(key.byte_at(position) ?? 0) }
  return 2 when negative
  return 2 when size - at > 10
  return 2 when size - at == 10 and (key.parse_int() ?? 0) > 2147483647
  1
}
pure xor32(a: Int, b: Int) -> Int { a + b - 2 * a.bit_and(b) }
# The hash of a string subscript (sdbm, 32 bits).
pure string_code(key: Str) -> Int {
  var h = 0
  for byte in bytes.from_text(key) { h = (byte + h * 65599) % MODULUS }
  h
}
# The hash of an integer subscript (the final mixing step of SuperFastHash).
pure integer_code(value: Int) -> Int {
  var k = (value % MODULUS + MODULUS) % MODULUS
  k = xor32(k, k * 8 % MODULUS)
  k = (k + k / 32) % MODULUS
  k = xor32(k, k * 16 % MODULUS)
  k = (k + k / 131072) % MODULUS
  k = xor32(k, k * 33554432 % MODULUS)
  k = (k + k / 64) % MODULUS
  k
}
# Hash chains of string subscripts, newest first. `events` are the insertion
# sequence numbers at which the table grew; null simulates growth from counts.
pure string_order(keys: List[Str], seqs: List[Int], events: List[Int]?) -> List[Str] {
  return [] when keys.is_empty()
  var codes = [string_code(key) for key in keys]
  var size = 13
  var chains: List[List[Int]] = [[] for _ in range(size)]
  var pointer = 0
  for at in range(keys.len()) {
    var grow = false
    if events == null { grow = (at + 1) / size > 10 } else {
      let recorded = events
      if pointer < recorded.len() and recorded[pointer] <= seqs[at] { grow = true; pointer += 1 }
    }
    if grow {
      let bigger = next_table_size(size)
      var rehashed: List[List[Int]] = [[] for _ in range(bigger)]
      for index in range(size) {
        for item in chains[index] { rehashed[codes[item] % bigger] = [item, @rehashed[codes[item] % bigger]] }
      }
      chains = rehashed
      size = bigger
    }
    chains[codes[at] % size] = [at, @chains[codes[at] % size]]
  }
  let listing = collect {
    for chain in chains { for item in chain { yield keys[item] } }
  }
  listing
}
# Integer subscripts hash into buckets of two, newest bucket first.
pure integer_order(keys: List[Str], seqs: List[Int], events: List[Int]?) -> List[Str] {
  return [] when keys.is_empty()
  let values = collect {
    for key in keys { yield key.parse_int() ?? 0 }
  }
  var size = 13
  var chains: List[List[List[Int]]] = [[] for _ in range(size)]
  var pointer = 0
  for at in range(keys.len()) {
    var grow = false
    if events == null { grow = (at + 1) / size > 10 } else {
      let recorded = events
      if pointer < recorded.len() and recorded[pointer] <= seqs[at] { grow = true; pointer += 1 }
    }
    if grow {
      let bigger = next_table_size(size)
      var rehashed: List[List[List[Int]]] = [[] for _ in range(bigger)]
      for index in range(size) {
        for bucket in chains[index] {
          for item in bucket {
            let slot = integer_code(values[item]) % bigger
            if rehashed[slot].is_empty() or rehashed[slot][0].len() >= 2 { rehashed[slot] = [[item], @rehashed[slot]] } else { rehashed[slot][0] = [@rehashed[slot][0], item] }
          }
        }
      }
      chains = rehashed
      size = bigger
    }
    let slot = integer_code(values[at]) % size
    if chains[slot].is_empty() or chains[slot][0].len() >= 2 { chains[slot] = [[at], @chains[slot]] } else { chains[slot][0] = [@chains[slot][0], at] }
  }
  let listing = collect {
    for chain in chains { for bucket in chain { for item in bucket { yield keys[item] } } }
  }
  listing
}
# Non-negative integer subscripts in ascending order.
pure ascending_integers(keys: List[Str]) -> List[Str] {
  return keys when keys.len() <= 1
  let numbers = collect {
    for key in keys { yield key.parse_int() ?? 0 }
  }
  let ordered = merge_integers(numbers)
  [f"{value}" for value in ordered]
}
pure merge_integers(values: List[Int]) -> List[Int] {
  return values when values.len() <= 1
  let middle = values.len() / 2
  let left = merge_integers(values[..middle])
  let right = merge_integers(values[middle..])
  let merged = collect {
    var i = 0
    var j = 0
    while i < left.len() and j < right.len() {
      if right[j] < left[i] { yield right[j]; j += 1 } else { yield left[i]; i += 1 }
    }
    while i < left.len() { yield left[i]; i += 1 }
    while j < right.len() { yield right[j]; j += 1 }
  }
  merged
}

# Non-negative integer subscripts live in power-of-two blocks of leaf arrays;
# one that would waste too much allocated capacity overflows to the hash table.
# Returns, for each key in insertion order, whether it stayed in the blocks.
pure leaf_blocks(keys: List[Str]) -> List[Bool] {
  var capacity = 0
  var count = 0
  var leaves: Set[Str] = set.empty()
  let stays = collect {
    for key in keys {
      let k = key.parse_int() ?? 0
      var width = 0
      var remaining = k
      while remaining > 0 { width += 1; remaining = remaining / 2 }
      let h1 = if width - 1 < 10 { 10 } else { width }
      let m = h1 - 1
      var estimate = if m > 10 { m } else { 10 }
      while estimate >= 10 { estimate = (estimate + 1) / 2 }
      var allocated = 1
      for _ in range(estimate) { allocated *= 2 }
      if capacity + allocated - count > 2048 {
        yield false
        continue
      }
      count += 1
      yield true
      var level = if m < 10 { 10 } else { m }
      var base = 0
      if m >= 10 { base = 1; for _ in range(m) { base *= 2 } }
      var trail = f"{h1}"
      loop {
        let n = (level + 1) / 2
        var size = 1
        for _ in range(n) { size *= 2 }
        let index = (k - base) / size
        if n > 10 {
          trail += f"/{index}"
          base = base + size * index
          level = n
        } else {
          let leaf = f"{trail}:{index}"
          if leaf not in leaves {
            leaves = leaves.add(leaf)
            capacity += size
          }
          break
        }
      }
    }
  }
  stays
}
type Subscripts = {keys: List[Str], seqs: List[Int]}

# Growth events still refer to the original insertion numbers. Collect only
# the live numbers when deletions have left most of that range empty.
pure insertion_order(table: Table) -> Subscripts {
  if table.next / table.cells.len() >= 8 {
    let live = [{key: key, seq: table.cells[key].seq} for key in table.cells.keys()] |> sort-by .seq
    return {keys: [item.key for item in live], seqs: [item.seq for item in live]}
  }
  var slots: List[Str] = ["" for _ in range(table.next)]
  var present: List[Bool] = [false for _ in range(table.next)]
  for key in table.cells.keys() {
    let seq = table.cells[key].seq
    slots[seq] = key
    present[seq] = true
  }
  var keys = []
  var seqs = []
  for at in range(table.next) { if present[at] { keys += [slots[at]]; seqs += [at] } }
  {keys: keys, seqs: seqs}
}

# The subscripts of a table in GNU awk's for-in order.
pure array_order(table: Table) -> List[Str] {
  return [] when table.cells.is_empty()
  let ordered = insertion_order(table)
  let {keys, seqs, ..} = ordered
  let events: List[Int]? = if table.size > 0 { table.growths } else { null }
  return string_order(keys, seqs, events) when table.kind == 3
  var strings = []
  var string_seqs = []
  var integers = []
  var integer_seqs = []
  var naturals = []
  for at in range(keys.len()) {
    let kind = subscript_kind(keys[at])
    if kind == 1 { naturals += [keys[at]] }
    if kind == 2 { integers += [keys[at]]; integer_seqs += [seqs[at]] }
    if kind == 3 { strings += [keys[at]]; string_seqs += [seqs[at]] }
  }
  if table.kind == 2 {
    # Every integer subscript is in the integer table, strings in its overflow.
    let all_seqs = collect {
      for at in range(keys.len()) { yield seqs[at] when subscript_kind(keys[at]) != 3 }
    }
    let in_order = collect {
      for at in range(keys.len()) { yield keys[at] when subscript_kind(keys[at]) != 3 }
    }
    return string_order(strings, string_seqs, null) + integer_order(in_order, all_seqs, events)
  }
  # Non-negative integers still held by the blocks list ascending after the
  # overflow table, which is an integer table when its first subscript was an
  # integer, else a string table.
  let natural_keys = collect {
    for at in range(keys.len()) { yield keys[at] when subscript_kind(keys[at]) == 1 }
  }
  let stays = leaf_blocks(natural_keys)
  var held = []
  var overflow = []
  var overflow_seqs = []
  var first_overflow_kind = 0
  var natural_at = 0
  for at in range(keys.len()) {
    let kind = subscript_kind(keys[at])
    var kept = false
    if kind == 1 {
      kept = stays[natural_at]
      natural_at += 1
    }
    if kept { held += [keys[at]] } else {
      if overflow.is_empty() { first_overflow_kind = if kind == 3 { 3 } else { 2 } }
      overflow += [keys[at]]
      overflow_seqs += [seqs[at]]
    }
  }
  var head = []
  if first_overflow_kind == 2 {
    var overflow_strings = []
    var overflow_string_seqs = []
    var overflow_integers = []
    var overflow_integer_seqs = []
    for at in range(overflow.len()) {
      if subscript_kind(overflow[at]) == 3 { overflow_strings += [overflow[at]]; overflow_string_seqs += [overflow_seqs[at]] } else { overflow_integers += [overflow[at]]; overflow_integer_seqs += [overflow_seqs[at]] }
    }
    head = string_order(overflow_strings, overflow_string_seqs, null) + integer_order(overflow_integers, overflow_integer_seqs, null)
  } else { head = string_order(overflow, overflow_seqs, null) }
  head + ascending_integers(held)
}

# A table built in one step from cells numbered in insertion order.
pure grown_table(cells: Map[Cell], first_key: Str) -> Table {
  let count = cells.len()
  let kind = if count == 0 { 0 } else { subscript_kind(first_key) }
  var size = 0
  let growths = collect {
    if kind != 1 and count > 0 {
      size = 13
      for seq in range(count) { if (seq + 1) / size > 10 { size = next_table_size(size); yield seq } }
    }
  }
  Table(cells:, next: count, kind:, size:, growths:)
}
pure empty_table() -> Table { Table(cells: {}, next: 0, kind: 0, size: 0, growths: []) }

#
# The program is compiled to a flat list of stack-machine operations and run by
# one loop that owns every piece of interpreter state as a local variable, so
# state is updated in place instead of copied through each evaluation step.

# A storage place named by an operation. Field indexes and array subscripts
# are on the operand stack, below any value being stored.
enum Spot {
  SpotGlobal(Str), SpotLocal(Int, Str), SpotField, SpotIndexGlobal(Str, Int), SpotIndexLocal(Int, Str, Int),
  SpotRecord, SpotNF, SpotNone,
}
# How a user-function argument is passed: a computed value (on the stack), or
# the name of a variable that may turn out to be an array.
enum Arg { ArgValue, ArgGlobal(Str), ArgLocal(Int) }
# Jump offsets are relative to the following operation, so code fragments can
# be concatenated without patching.
enum Op {
  OpPushNumber(Float), OpPushText(Str),
  OpLoadGlobal(Str), OpLoadLocal(Int, Str), OpLoadField(Int?), OpLoadIndexGlobal(Str, Int), OpLoadIndexLocal(Int, Str, Int),
  OpMatchRecord(Str),
  OpStore(Spot), OpArith(Spot, Str), OpIncrement(Spot, Float, Bool),
  OpAdd, OpSubtract, OpMultiply, OpDivide, OpModulo, OpPower, OpConcat,
  OpLess, OpLessEqual, OpEqual, OpNotEqual, OpGreater, OpGreaterEqual,
  OpMatch, OpNotMatch, OpMatchLiteral(Str), OpNotMatchLiteral(Str),
  OpNegate, OpPlus, OpNot, OpTruth,
  OpJump(Int), OpJumpFalse(Int), OpJumpTrue(Int), OpShortAnd(Int), OpShortOr(Int), OpPop,
  OpJumpUnless(Int, Int), OpStoreGlobal(Str), OpIncGlobal(Str, Float),
  OpMember(Spot), OpDelete(Spot), OpDeleteAll(Spot),
  OpForInStart(Spot), OpForInNext(Int, Spot), OpForInEnd,
  OpCall(Str, List[Arg]), OpReturn, OpReturnEmpty,
  OpBuiltin(Str, Int),
  OpArrayBuiltin(Str, List[Spot], Int),
  OpPrint(Int, Int, Bool, Bool),
  OpGetlineMain(Spot), OpGetlineFile(Spot), OpGetlineCommand(Spot),
  OpReadMain(Int), OpNext, OpNextFile, OpExit(Bool),
  OpSetSite(Int), OpRangeActive(Int, Int), OpSetRange(Int, Bool),
  OpHalt, OpBreakMarker, OpContinueMarker,
}
# One user function activation: parameters by value, and for array use an
# alias naming the array the parameter stands for.
type Frame = {slots: List[Scalar], aliases: List[Str], return_to: Int, base: Int, iterators: Int, site: Int}
type Iteration = {keys: List[Str], at: Int}
type Linked = {ops: List[Op], entries: Map[Int], labels: List[Str], loop_at: Int, end_at: Int, rules: Int}

pure slot_of(names: List[Str], symbol: Str) -> Int {
  for at in range(names.len()) { return at when names[at] == symbol }
  -1
}
pure variable_spot(names: List[Str], symbol: Str) -> Spot {
  return SpotNF when symbol == "NF"
  let slot = slot_of(names, symbol)
  if slot >= 0 { SpotLocal(slot, symbol) } else { SpotGlobal(symbol) }
}
pure array_spot(names: List[Str], symbol: Str) -> Spot {
  let slot = slot_of(names, symbol)
  if slot >= 0 { SpotLocal(slot, symbol) } else { SpotGlobal(symbol) }
}
type Place = {ops: List[Op], spot: Spot}

# The code evaluating subscripts or a field index, and the Spot to use.
pure compile_place(x: List[Expression], names: List[Str], id: Int) -> Result[Place] {
  match x[id] {
    Variable(symbol) => Ok({ops: [], spot: variable_spot(names, symbol)})
    Field(child) => {
      return Ok({ops: [], spot: SpotRecord}) when is_dollar_zero(x, child)
      Ok({ops: compile_expression(x, names, child)?, spot: SpotField})
    }
    Index(symbol, keys) => {
      let ops: List[Op] = collect {
        for key in keys { yield @compile_expression(x, names, key)? }
      }
      let slot = slot_of(names, symbol)
      Ok({ops: ops, spot: if slot >= 0 { SpotIndexLocal(slot, symbol, keys.len()) } else { SpotIndexGlobal(symbol, keys.len()) }})
    }
    else => Err(syntax_error("assignment requires variable, field, or array element"))
  }
}
pure is_dollar_zero(x: List[Expression], id: Int) -> Bool {
  if let Number(n) = x[id] { n == 0.0 } else { false }
}

# Regular expression operands that are literals push their pattern text
# rather than the result of matching the record.
pure compile_regex_source(x: List[Expression], names: List[Str], id: Int) -> Result[List[Op]] {
  if let RegexLiteral(pattern) = x[id] {
    Ok([OpPushText(pattern)])
  } else {
    compile_expression(x, names, id)
  }
}

pure compile_expression(x: List[Expression], names: List[Str], id: Int) -> Result[List[Op]] {
  match x[id] {
    Number(n) => Ok([OpPushNumber(n)])
    Text(content) => Ok([OpPushText(content)])
    RegexLiteral(pattern) => Ok([OpMatchRecord(pattern)])
    Variable(symbol) => {
      let slot = slot_of(names, symbol)
      Ok([if slot >= 0 { OpLoadLocal(slot, symbol) } else { OpLoadGlobal(symbol) }])
    }
    Field(child) => {
      if let Number(value) = x[child] {
        if let Ok(index) = integer(value) {
          return Ok([OpLoadField(index)]) when index >= 0 and index <= MAX_FIELD_INDEX
        }
      }
      Ok(compile_expression(x, names, child)? + [OpLoadField(null)])
    }
    Index(symbol, keys) => {
      let ops: List[Op] = collect {
        for key in keys { yield @compile_expression(x, names, key)? }
      }
      let slot = slot_of(names, symbol)
      Ok(ops + [if slot >= 0 { OpLoadIndexLocal(slot, symbol, keys.len()) } else { OpLoadIndexGlobal(symbol, keys.len()) }])
    }
    Unary(op, child) => Ok(compile_expression(x, names, child)? + [if op == "!" { OpNot } else if op == "-" { OpNegate } else { OpPlus }])
    Increment(target, delta, post) => {
      let place = compile_place(x, names, target)?
      Ok(place.ops + [OpIncrement(place.spot, delta, post)])
    }
    Assign(op, target, right) => {
      let place = compile_place(x, names, target)?
      let value = compile_expression(x, names, right)?
      Ok(place.ops + value + [if op == "=" { OpStore(place.spot) } else { OpArith(place.spot, op.byte_slice(0, length: 1)) }])
    }
    Conditional(condition, yes, no) => {
      let cond_ops = compile_expression(x, names, condition)?
      let then_part = compile_expression(x, names, yes)?
      let else_part = compile_expression(x, names, no)?
      Ok(cond_ops + [OpJumpFalse(then_part.len() + 1)] + then_part + [OpJump(else_part.len())] + else_part)
    }
    Binary(op, left, right) => {
      if op == "&&" or op == "||" {
        let first = compile_expression(x, names, left)?
        let second = compile_expression(x, names, right)?
        return Ok(first + [if op == "&&" { OpShortAnd(second.len() + 1) } else { OpShortOr(second.len() + 1) }] + second + [OpTruth])
      }
      if op == "~" or op == "!~" {
        let subject = compile_expression(x, names, left)?
        if let RegexLiteral(pattern) = x[right] {
          return Ok(subject + [if op == "~" { OpMatchLiteral(pattern) } else { OpNotMatchLiteral(pattern) }])
        } else {
          return Ok(subject + compile_expression(x, names, right)? + [if op == "~" { OpMatch } else { OpNotMatch }])
        }
      }
      let first = compile_expression(x, names, left)?
      let second = compile_expression(x, names, right)?
      let operation = if op == "+" { OpAdd } else if op == "-" { OpSubtract } else if op == "*" { OpMultiply } else if op == "/" { OpDivide } else if op == "%" { OpModulo } else if op == "^" { OpPower } else if op == "concat" { OpConcat } else if op == "<" { OpLess } else if op == "<=" { OpLessEqual } else if op == "==" { OpEqual } else if op == "!=" { OpNotEqual } else if op == ">" { OpGreater } else { OpGreaterEqual }
      Ok(first + second + [operation])
    }
    Member(keys, array) => {
      let ops: List[Op] = collect {
        for key in keys { yield @compile_expression(x, names, key)? }
      }
      let slot = slot_of(names, array)
      Ok(ops + [OpMember(if slot >= 0 { SpotIndexLocal(slot, array, keys.len()) } else { SpotIndexGlobal(array, keys.len()) })])
    }
    CommandInput(command, target) => {
      let source = compile_expression(x, names, command)?
      return Ok(source + [OpGetlineCommand(SpotRecord)]) when target == null
      let place = compile_place(x, names, target)?
      Ok(source + place.ops + [OpGetlineCommand(place.spot)])
    }
    GetlineMain(target) => {
      return Ok([OpGetlineMain(SpotRecord)]) when target == null
      let place = compile_place(x, names, target)?
      Ok(place.ops + [OpGetlineMain(place.spot)])
    }
    GetlineFile(target, file) => {
      let source = compile_expression(x, names, file)?
      return Ok(source + [OpGetlineFile(SpotRecord)]) when target == null
      let place = compile_place(x, names, target)?
      Ok(source + place.ops + [OpGetlineFile(place.spot)])
    }
    Call(call_name, args) => compile_call(x, names, call_name, args)
  }
}

# A user function, a builtin that takes values, or one that names arrays or
# assignable targets.
pure compile_call(x: List[Expression], names: List[Str], call_name: Str, args: List[Int]) -> Result[List[Op]] {
  var ops: List[Op] = []
  if call_name in BUILTINS {
    if call_name in ["sub", "gsub"] {
      if args.len() < 2 or args.len() > 3 { return Err(fatal_error(f"{call_name}: wrong number of arguments")) }
      ops += compile_regex_source(x, names, args[0])? + compile_expression(x, names, args[1])?
      return Ok(ops + [OpArrayBuiltin(call_name, [SpotRecord], 2)]) when args.len() == 2
      match x[args[2]] {
        Variable(_) | Field(_) | Index(_, _) => { let place = compile_place(x, names, args[2])?; return Ok(ops + place.ops + [OpArrayBuiltin(call_name, [place.spot], 2)]) }
        else => { return Ok(ops + compile_expression(x, names, args[2])? + [OpArrayBuiltin(call_name, [SpotNone], 2)]) }
      }
    }
    if call_name == "split" {
      if args.len() < 2 or args.len() > 4 { return Err(fatal_error("split: wrong number of arguments")) }
      ops += compile_expression(x, names, args[0])?
      var literal = false
      if args.len() >= 3 {
        ops += compile_regex_source(x, names, args[2])?
        match x[args[2]] { RegexLiteral(_) => { literal = true }; else => {} }
      }
      let array = if let Variable(variable) = x[args[1]] {
        array_spot(names, variable)
      } else {
        SpotNone
      }
      var spots = [array]
      if args.len() == 4 { spots += [if let Variable(variable) = x[args[3]] {
        array_spot(names, variable)
      } else {
        SpotNone
      }] }
      return Ok(ops + [OpArrayBuiltin(if literal { "split_regex" } else { "split" }, spots, args.len())])
    }
    if call_name == "match" {
      if args.len() < 2 or args.len() > 3 { return Err(fatal_error("match: wrong number of arguments")) }
      ops += compile_expression(x, names, args[0])? + compile_regex_source(x, names, args[1])?
      let spots: List[Spot] = collect {
        if args.len() == 3 {
          yield if let Variable(variable) = x[args[2]] {
            array_spot(names, variable)
          } else {
            SpotNone
          }
        }
      }
      return Ok(ops + [OpArrayBuiltin("match", spots, args.len())])
    }
    if call_name == "gensub" {
      if args.len() < 3 or args.len() > 4 { return Err(fatal_error("gensub: wrong number of arguments")) }
      ops += compile_regex_source(x, names, args[0])?
      for child in args[1..] { ops += compile_expression(x, names, child)? }
      return Ok(ops + [OpBuiltin("gensub", args.len())])
    }
    if call_name in ["patsplit", "asort", "asorti", "typeof", "isarray", "length"] and args.len() >= 1 {
      var spots: List[Spot] = []
      var plain = []
      for at in range(args.len()) {
        let is_array_position = (call_name == "patsplit" and (at == 1 or at == 3)) or (call_name in ["asort", "asorti"] and at <= 1) or (call_name in ["typeof", "isarray", "length"] and at == 0)
        match x[args[at]] {
          Variable(variable) => {
            if is_array_position { spots += [array_spot(names, variable)] } else { plain += [at] }
          }
          Index(_, _) | Field(_) => {
            if call_name in ["typeof", "isarray"] and at == 0 {
              let place = compile_place(x, names, args[at])?
              ops += place.ops
              spots += [place.spot]
            } else { plain += [at] }
          }
          else => { plain += [at] }
        }
      }
      if call_name == "length" and args.len() == 1 and ! spots.is_empty() { return Ok([OpArrayBuiltin("length", spots, 1)]) }
      if call_name in ["typeof", "isarray"] and ! spots.is_empty() { return Ok(ops + [OpArrayBuiltin(call_name, spots, 1)]) }
      if call_name in ["asort", "asorti"] {
        var how_ops: List[Op] = []
        if args.len() == 3 { how_ops = compile_expression(x, names, args[2])? }
        return Err(fatal_error(f"{call_name}: first argument is not an array")) when spots.len() < 1
        return Ok(how_ops + [OpArrayBuiltin(call_name, spots, args.len())])
      }
      if call_name == "patsplit" {
        var value_ops = compile_expression(x, names, args[0])?
        if args.len() >= 3 { value_ops += compile_regex_source(x, names, args[2])? }
        return Ok(value_ops + [OpArrayBuiltin("patsplit", spots, args.len())])
      }
    }
    for child in args { ops += compile_expression(x, names, child)? }
    return Ok(ops + [OpBuiltin(call_name, args.len())])
  }
  # Anything else is a user function, resolved when the call runs.
  let kinds: List[Arg] = collect {
    for child in args {
      if let Variable(variable) = x[child] {
        let slot = slot_of(names, variable)
        yield if slot >= 0 { ArgLocal(slot) } else { ArgGlobal(variable) }
      } else {
        ops += compile_expression(x, names, child)?
        yield ArgValue
      }
    }
  }
  Ok(ops + [OpCall(call_name, kinds)])
}

# Statements. Loop bodies carry BreakMarker and ContinueMarker placeholders
# that the enclosing loop turns into jumps once its layout is known.
pure patch_markers(body: List[Op], break_to: Int, continue_to: Int) -> List[Op] {
  let out: List[Op] = collect {
    for at in range(body.len()) {
      match body[at] {
        OpBreakMarker => { yield OpJump(break_to - (at + 1)) }
        OpContinueMarker => { yield OpJump(continue_to - (at + 1)) }
        else => { yield body[at] }
      }
    }
  }
  out
}
# A condition's code followed by the jump taken when it is false; a relational
# comparison fuses into one operation.
pure compile_condition(x: List[Expression], names: List[Str], id: Int, offset: Int) -> Result[List[Op]] {
  if let Binary(op, left, right) = x[id] {
    let code = if op == "<" {
      0
    } else if op == "<=" {
      1
    } else if op == "==" {
      2
    } else if op == "!=" {
      3
    } else if op == ">" {
      4
    } else if op == ">=" {
      5
    } else {
      -1
    }
    if code >= 0 {
      return Ok(compile_expression(x, names, left)? + compile_expression(x, names, right)? + [OpJumpUnless(code, offset)])
    }
  }

  Ok(compile_expression(x, names, id)? + [OpJumpFalse(offset)])
}
pure compile_statement(x: List[Expression], s: List[Statement], names: List[Str], id: Int) -> Result[List[Op]] {
  let site = [OpSetSite(id)]
  match s[id] {
    Block(body) => {
      let ops: List[Op] = collect {
        for child in body { yield @compile_statement(x, s, names, child)? }
      }
      Ok(ops)
    }
    ExpressionStatement(child) => {
      # An increment or plain assignment to a global whose value is not used.
      match x[child] {
        Increment(target, delta, _) => {
          if let Variable(symbol) = x[target] {
            if slot_of(names, symbol) < 0 and symbol != "NF" { return Ok(site + [OpIncGlobal(symbol, delta)]) }
          }
        }
        Assign(op, target, right) => {
          if let Variable(symbol) = x[target] {
            if op == "=" and slot_of(names, symbol) < 0 and symbol != "NF" {
              return Ok(site + compile_expression(x, names, right)? + [OpStoreGlobal(symbol)])
            }
          }
        }
        else => {}
      }
      Ok(site + compile_expression(x, names, child)? + [OpPop])
    }
    Print(args, formatted_output, target, mode) => {
      var ops = site
      for child in args { ops += compile_expression(x, names, child)? }
      var redirect = 0
      if target != null {
        ops += compile_expression(x, names, target)?
        redirect = if mode == ">" { 1 } else if mode == ">>" { 2 } else { 3 }
      }
      Ok(ops + [OpPrint(args.len(), redirect, target != null, formatted_output)])
    }
    If(condition, yes, no) => {
      let then_part = compile_statement(x, s, names, yes)?
      if no == null { return Ok(site + compile_condition(x, names, condition, then_part.len())? + then_part) }
      let else_part = compile_statement(x, s, names, no)?
      Ok(site + compile_condition(x, names, condition, then_part.len() + 1)? + then_part + [OpJump(else_part.len())] + else_part)
    }
    While(condition, body) => {
      let inner = compile_statement(x, s, names, body)?
      let gate = compile_condition(x, names, condition, inner.len() + 1)?
      let total = gate.len() + inner.len() + 1
      let patched = patch_markers(inner, total - gate.len(), 0 - gate.len())
      Ok(site + gate + patched + [OpJump(0 - total)])
    }
    Do(body, condition) => {
      let inner = compile_statement(x, s, names, body)?
      let cond_ops = compile_expression(x, names, condition)?
      let total = inner.len() + cond_ops.len() + 1
      let patched = patch_markers(inner, total, inner.len())
      Ok(site + patched + cond_ops + [OpJumpTrue(0 - total)])
    }
    For(initial, condition, step, body) => {
      var init_ops: List[Op] = []
      if initial != null { init_ops = compile_expression(x, names, initial)? + [OpPop] }
      var step_ops: List[Op] = []
      if step != null {
        if let Increment(target, delta, _) = x[step] {
          if let Variable(symbol) = x[target] {
            if slot_of(names, symbol) < 0 and symbol != "NF" { step_ops = [OpIncGlobal(symbol, delta)] }
          }
        }

        if step_ops.is_empty() { step_ops = compile_expression(x, names, step)? + [OpPop] }
      }
      let inner = compile_statement(x, s, names, body)?
      # [condition + jump] [body] [step] [Jump back]
      var gate: List[Op] = []
      if condition != null { gate = compile_condition(x, names, condition, inner.len() + step_ops.len() + 1)? }
      let total = gate.len() + inner.len() + step_ops.len() + 1
      let patched = patch_markers(inner, total - gate.len(), inner.len())
      Ok(site + init_ops + gate + patched + step_ops + [OpJump(0 - total)])
    }
    Each(variable, array, body) => {
      let inner = compile_statement(x, s, names, body)?
      let loop_variable = variable_spot(names, variable)
      let source = array_spot(names, array)
      # [ForInStart] [ForInNext exit] [body] [Jump back] [ForInEnd]; break
      # lands on ForInEnd so the key snapshot is dropped.
      let patched = patch_markers(inner, inner.len() + 1, 0 - 1)
      Ok(site + [OpForInStart(source), OpForInNext(inner.len() + 1, loop_variable)] + patched + [OpJump(0 - (inner.len() + 2)), OpForInEnd])
    }
    Delete(array, keys) => {
      let slot = slot_of(names, array)
      if keys == null { return Ok(site + [OpDeleteAll(if slot >= 0 { SpotLocal(slot, array) } else { SpotGlobal(array) })]) }
      var ops = site
      for key in keys { ops += compile_expression(x, names, key)? }
      let count = keys.len()
      Ok(ops + [OpDelete(if slot >= 0 { SpotIndexLocal(slot, array, count) } else { SpotIndexGlobal(array, count) })])
    }
    Next => Ok(site + [OpNext])
    NextFile => Ok(site + [OpNextFile])
    Break => Ok([OpBreakMarker])
    Continue => Ok([OpContinueMarker])
    Exit(child) => {
      return Ok(site + [OpExit(false)]) when child == null
      Ok(site + compile_expression(x, names, child)? + [OpExit(true)])
    }
    Return(child) => {
      return Ok(site + [OpReturnEmpty]) when child == null
      Ok(site + compile_expression(x, names, child)? + [OpReturn])
    }
  }
}


# Lays out BEGIN code, the record loop with its rules, END code, and the
# functions after a final Halt.
pure link(program: Program) -> Result[Linked] {
  let {expressions: x, statements: s, ..} = program
  var labels = program.site
  let begin_ops: List[Op] = collect {
    for id in program.begin { yield @compile_statement(x, s, [], id)? }
  }
  var rule_ops: List[Op] = []
  var range_index = 0
  for rule in program.rules {
    let label = labels.len()
    labels += [rule.site]
    let action = compile_statement(x, s, [], rule.action)?
    if rule.pattern == null { rule_ops += [OpSetSite(label)] + action; continue }
    let cond_ops = compile_expression(x, [], rule.pattern)?
    if rule.end == null {
      rule_ops += [OpSetSite(label)] + compile_condition(x, [], rule.pattern, action.len())? + action
      continue
    }
    let stop = compile_expression(x, [], rule.end)?
    let index = range_index
    range_index += 1
    # [RangeActive -> check] [start] [JumpFalse skip] [SetRange true]
    # check: [stop] [JumpTrue close] [Jump act] close: [SetRange false] act: [action]
    let tail = stop + [OpJumpTrue(1), OpJump(1), OpSetRange(index, false)] + action
    rule_ops += [OpSetSite(label), OpRangeActive(index, cond_ops.len() + 2)] + cond_ops + [OpJumpFalse(1 + tail.len()), OpSetRange(index, true)] + tail
  }
  let end_ops: List[Op] = collect {
    for id in program.end { yield @compile_statement(x, s, [], id)? }
  }
  let main_section = ! program.rules.is_empty() or ! program.end.is_empty()
  var ops = begin_ops
  var loop_at = begin_ops.len()
  var end_at = begin_ops.len()
  if main_section {
    ops += [OpReadMain(rule_ops.len() + 1)] + rule_ops + [OpJump(0 - (rule_ops.len() + 2))]
    end_at = ops.len()
  }
  ops += end_ops + [OpHalt]
  var entries: Map[Int] = {}
  for function_name in program.functions.keys() {
    let function = program.functions.get(function_name) ?? Function([], 0, "")
    entries = entries.set(function_name, ops.len())
    ops += compile_statement(x, s, function.parameters, function.body)? + [OpReturnEmpty]
  }
  Ok({ops: ops, entries: entries, labels: labels, loop_at: loop_at, end_at: end_at, rules: program.rules.len()})
}



pure no_reader() -> Reader { Reader(fd: -1, text: "", at: 0, done: true, tail: b"", pollable: false, lossy: false, job: null, name: "", command: false) }
pure no_writer() -> Writer { Writer(fd: -1, pending: "", job: null, name: "", command: false) }

# The shell-style reason of a host error without its path and errno suffix.
pure reason_of(failure: Error) -> Str {
  var text = failure.message
  let cut = text.find(" (os error")
  if cut != null { text = text.byte_slice(0, length: cut) }
  var tail = text
  loop {
    let at = tail.find(": ")
    break when at == null
    tail = tail.byte_slice(at + 2)
  }
  tail
}
pure fatal_error(text: Str) -> Error { AwkError.Fatal(message: f"fatal: {text}", pending: "") }
# A failure reported without a source location.
pure bare_fatal(text: Str) -> Error { AwkError.Plain(message: f"fatal: {text}", pending: "") }

proc write_all(fd: Int, data: Bytes) {
  var rest = data
  while ! rest.is_empty() {
    let count = unix.write_fd(fd, rest)?
    return error.fail("write failed") when count <= 0
    rest = rest[count..]
  }
}
proc warn_plain(text: Str) {
  write_all(2, bytes.from_text(f"awk: warning: {text}\n"))
}

# A child's exit status as awk numbers it: the exit code, or 256 plus the
# signal number.
pure status_code(status: Status) -> Int {
  return 256 + (status.signal_number() ?? 0) when status.signaled()
  status.exit_code() ?? 0
}

# What the program has written but not yet handed to standard output, and the
# open streams, are flushed together before a child process starts.
type Flushed = {writers: Map[Writer], failure: Str}
proc flush_writers(streams: Map[Writer], lossy: Bool) -> Result[Flushed] {
  var writers = streams
  for key in writers.keys() {
    let writer = writers.get(key) ?? no_writer()
    if writer.fd >= 0 and ! writer.pending.is_empty() {
      let data = writer.pending
      writers[key].pending = ""
      match write_all(writer.fd, output_bytes(data, lossy)) {
        Ok(_) => {}
        Err(failure) => { return Ok({writers: writers, failure: f"file flush of `{writer.name}' failed: {reason_of(failure)}"}) }
      }
    }
  }
  Ok({writers: writers, failure: ""})
}

# A shell prefix that exports the changes the program made to ENVIRON, so
# children see them as they do under GNU awk.
proc environment_prefix(arrays: Map[Table]) -> Str {
  return "" when "ENVIRON" not in arrays
  var prefix = ""
  let table = arrays.get("ENVIRON") ?? empty_table()
  var current: Map[Str] = {}
  for entry in env.list() ?? [] { current = current.set(entry.name, entry.value) }
  for variable_name in table.cells.keys() {
    continue unless binding_name(variable_name)
    let wanted = plain_text((table.cells.get(variable_name) ?? Cell(Empty, 0)).value) ?? ""
    continue when variable_name in current and (current.get(variable_name) ?? "") == wanted
    prefix += f"export {variable_name}='{wanted.replace("'", with: "'\\''")}'; "
  }
  for variable_name in current.keys() {
    if variable_name not in table.cells and binding_name(variable_name) { prefix += f"unset {variable_name}; " }
  }
  prefix
}

type Temporary = {root: FsRoot?, base: Path?, count: Int}
type Started = {temporary: Temporary, fifo: Path}
proc next_fifo(temporary: Temporary) -> Result[Started] {
  var state = temporary
  if state.root == null {
    let root = fs.tempdir()?
    state.base = root.host_path()?
    state.root = root
  }
  state.count += 1
  let base = state.base ?? fp"/tmp"
  let made = fp"{base}/c{state.count}"
  fs.mkfifo(made, 0o600)
  Ok({temporary: state, fifo: made})
}
type OpenedReader = {reader: Reader, temporary: Temporary}
type OpenedWriter = {writer: Writer, temporary: Temporary}
# Starts `sh -c command` with standard output into a FIFO this process reads.
proc open_command_reader(temporary: Temporary, command: Str, prefix: Str) -> Result[OpenedReader] {
  let started = next_fifo(temporary)?
  let pipe_path = started.fifo
  let fd = unix.open_fd(pipe_path, nonblock: true)?
  let job = spawn run.status sh -c ${prefix + command} > $pipe_path ?
  Ok({reader: Reader(fd:, text: "", at: 0, done: false, tail: b"", pollable: true, lossy: false, job:, name: command, command: true), temporary: started.temporary})
}
# Starts `sh -c command` with standard input from a FIFO this process writes.
proc open_command_writer(temporary: Temporary, command: Str, prefix: Str) -> Result[OpenedWriter] {
  let started = next_fifo(temporary)?
  let pipe_path = started.fifo
  # Holding the read end open lets the write end open at once; the child then
  # inherits the read side and the held descriptor is released.
  let hold = unix.open_fd(pipe_path, nonblock: true)?
  let fd = unix.open_fd(pipe_path, write: true)?
  let job = spawn run.status sh -c ${prefix + command} < $pipe_path ?
  unix.close_fd(hold)
  Ok({writer: Writer(fd:, pending: "", job:, name: command, command: true), temporary: started.temporary})
}
# Opens a file for output: truncated, or appended to (and created when missing).
# A pipe is only opened, once, and waits for its reader: that one takes the first close for the end.
proc open_output(target: Path, append: Bool) -> Result[Int] {
  if let Ok(found) = fs.stat(target, follow_symlinks: true) {
    return tio.open_pipe_writer(target) when found.kind != "file" and found.kind != "dir"
  }
  if append {
    if ! target.exists() { target.write("") }
    return unix.open_fd(target, write: true, flags: ["append"])
  }
  target.write("")
  unix.open_fd(target, write: true)
}
proc open_file_reader(path_text: Str, stdin_reader: Reader) -> Result[Reader] {
  return Ok(stdin_reader) when path_text == "-" or path_text == "/dev/stdin"
  let metadata = fs.stat(fp"{path_text}", follow_symlinks: true)?
  return Err(error.failure("is a directory")) when metadata.kind == "dir"
  let fd = unix.open_fd(fp"{path_text}", nonblock: false)?
  Ok(Reader(fd:, text: "", at: 0, done: false, tail: b"", pollable: false, lossy: false, job: null, name: path_text, command: false))
}

## True when the text is a valid awk variable name.
export pure binding_name(content: Str) -> Bool {
  return false when content.is_empty() or ! letter(content.byte_at(0) ?? 0)
  for at in range(1, content.byte_len()) { if ! letter(content.byte_at(at) ?? 0) and ! digit(content.byte_at(at) ?? 0) { return false } }
  true
}
# Whether an ARGV entry is a var=value assignment operand.
pure assignment_operand(argument: Str) -> Bool {
  let equals = argument.find("=")
  return false when equals == null
  binding_name(argument.byte_slice(0, length: equals))
}


type Generator = {words: List[Int], front: Int, rear: Int}
# GNU awk's random(): an additive feedback generator seeded by a linear
# congruential recurrence, with the first 630 outputs discarded.
pure seed_generator(seed: Int) -> Generator {
  var words = [0 for _ in range(63)]
  var word = seed % 4294967296
  if word < 0 { word += 4294967296 }
  words[0] = word
  for index in range(1, 63) {
    let previous = if words[index - 1] >= 2147483648 { words[index - 1] - 4294967296 } else { words[index - 1] }
    let high = previous / 127773
    let low = previous % 127773
    var value = 16807 * low - 2836 * high
    if value < 0 { value += 2147483647 }
    words[index] = value % 4294967296
  }
  var front = 1
  var rear = 0
  for _ in range(630) {
    words[front] = (words[front] + words[rear]) % 4294967296
    front += 1
    if front >= 63 { front = 0; rear += 1 } else { rear += 1; if rear >= 63 { rear = 0 } }
  }
  {words: words, front: front, rear: rear}
}


# The field separator in force: with RS = "" newline separates fields too.
pure field_separator(globals: Map[Scalar]) -> Result[Str] {
  var separator = plain_text(globals.get("FS") ?? Empty)?
  if (plain_text(globals.get("RS") ?? Empty)?).is_empty() and separator != " " and ! separator.is_empty() {
    if separator.count_chars() == 1 and separator in REGEX_SPECIAL { separator = "\\" + separator }
    if separator == "\\" { separator = "\\\\" }
    separator = f"({separator})|\n"
  }
  Ok(separator)
}
# The variable a -v or operand assignment sets: GNU-only names are ordinary
# variables outside GNU awk's own dialect.
pure assigned_name(variable_name: Str, mode: Int) -> Str {
  if mode != 0 and variable_name in GNU_VARIABLES { "\u{1}" + variable_name } else { variable_name }
}
# Outside GNU awk's own dialect, setting these draws a one-time warning.
pure extension_variable(variable_name: Str) -> Bool { variable_name == "\u{1}IGNORECASE" or variable_name == "BINMODE" }
# A name as the program wrote it.
pure shown_name(variable_name: Str) -> Str { if variable_name.starts_with("\u{1}") { variable_name.byte_slice(1) } else { variable_name } }
# The record separator; only its first character counts outside GNU awk's own dialect.
pure record_separator(globals: Map[Scalar], mode: Int) -> Result[Str] {
  let text = plain_text(globals.get("RS") ?? Empty)?
  return Ok(text[..1]) when mode != 0
  Ok(text)
}
pure fold_case(globals: Map[Scalar]) -> Bool {
  return false when "IGNORECASE" not in globals
  truth(globals.get("IGNORECASE") ?? Empty) ?? false
}
# Splits a record into fields by the current FS rules: " " is runs of blanks
# and newlines, "" is single characters, one other character is literal, and
# anything longer is a regular expression (regex_mode forces that for regex
# literals).
pure split_fields(content: Str, separator: Str, regex_mode: Bool, ignore_case: Bool) -> Result[List[Str]] {
  return Ok([]) when content.is_empty()
  if separator == " " and ! regex_mode {
    return Ok(content.words()) unless rx"[\x0b-\x0d]|[^\x00-\x7f]".matches(content)
    return Ok([piece for piece in content.replace("\n", with: " ").replace("\t", with: " ").split(" ") if ! piece.is_empty()])
  }
  return Ok([piece for piece in content]) when separator.is_empty() and ! regex_mode
  return Ok(content.split(separator)) when separator.count_chars() == 1 and ! regex_mode
  var start = 0
  let fields: List[Str] = collect {
    for hit in rx_matches(separator, content, ignore_case)? {
      continue when hit.start == hit.end
      yield content.byte_slice(start, length: hit.start - start)
      start = hit.end
    }
  }
  Ok([@fields, content.byte_slice(start)])
}
# How records are cut into fields: by FS (0), FIELDWIDTHS (1) or FPAT (2),
# whichever of the three variables was assigned last.
pure mode_after(variable_name: Str, current: Int) -> Int {
  return 0 when variable_name == "FS"
  return 1 when variable_name == "FIELDWIDTHS"
  return 2 when variable_name == "FPAT"
  current
}
# The mode after variable `name` takes `value`; FIELDWIDTHS is checked when
# assigned.
pure field_mode_after(variable_name: Str, value: Scalar, current: Int) -> Result[Int] {
  if variable_name == "FIELDWIDTHS" {
    let _ = parse_field_widths(plain_text(value)?)?
    return Ok(1)
  }
  if variable_name == "FPAT" {
    let _ = dynamic_matches(plain_text(value)?, "", false)?
    return Ok(2)
  }
  Ok(mode_after(variable_name, current))
}
# One FIELDWIDTHS designator: characters to skip, then the width (-1 for the rest).
type FieldWidth = {skip: Int, width: Int}
pure invalid_field_widths(index: Int, near: Str) -> Error {
  fatal_error(f"invalid FIELDWIDTHS value, for field {index}, near `{near}'")
}
pure parse_field_widths(spec: Str) -> Result[List[FieldWidth]] {
  let size = spec.byte_len()
  var at = 0
  var index = 0
  let widths: List[FieldWidth] = collect {
    loop {
      while at < size and (spec.byte_at(at) ?? 0) in [32, 9, 10] { at += 1 }
      break when at >= size
      index += 1
      var skip = 0
      var begin = at
      var digits = 0
      var value = 0
      while at < size and (spec.byte_at(at) ?? 0) >= 48 and (spec.byte_at(at) ?? 0) <= 57 {
        value = value * 10 + ((spec.byte_at(at) ?? 48) - 48)
        at += 1
        digits += 1
      }
      if digits > 0 and at < size and spec.byte_at(at) == 58 {
        skip = value
        at += 1
        begin = at
        value = 0
        digits = 0
        while at < size and (spec.byte_at(at) ?? 0) >= 48 and (spec.byte_at(at) ?? 0) <= 57 {
          value = value * 10 + ((spec.byte_at(at) ?? 48) - 48)
          at += 1
          digits += 1
        }
      }
      if digits == 0 and at < size and spec.byte_at(at) == 42 {
        at += 1
        while at < size and (spec.byte_at(at) ?? 0) in [32, 9, 10] { at += 1 }
        return Err(fatal_error("`*' must be the last designator in FIELDWIDTHS")) when at < size
        yield {skip: skip, width: -1}
        break
      }
      if digits == 0 or value <= 0 or (at < size and ! ((spec.byte_at(at) ?? 0) in [32, 9, 10])) {
        return Err(invalid_field_widths(index, spec.byte_slice(begin)))
      }
      yield {skip: skip, width: value}
    }
  }
  Ok(widths)
}
# The fields of a record cut at fixed character positions.
pure cut_fields(record: Str, widths: List[FieldWidth]) -> Result[List[Str]] {
  let size = record.count_chars()
  let bytewise = size == record.byte_len()
  let characters = if bytewise { [] } else { record.split("") }
  var at = 0
  let fields: List[Str] = collect {
    for designator in widths {
      at += designator.skip
      break when at >= size
      let available = size - at
      let take = if designator.width < 0 or designator.width > available { available } else { designator.width }
      yield if bytewise { record.byte_slice(at, length: take) } else { characters[at..at + take].join("") }
      at += take
    }
  }
  Ok(fields)
}
# The fields of a record as the text its FPAT pattern matches; an empty match
# is a field unless it directly follows the match before it.
# FPAT is matched without case folding even when IGNORECASE is set.
pure pattern_fields(record: Str, pattern: Str) -> Result[List[Str]] {
  return Ok([]) when record.is_empty()
  var previous_end = -1
  let fields: List[Str] = collect {
    for hit in dynamic_matches(pattern, record, false)? {
      continue when hit.start == hit.end and previous_end == hit.start
      yield record.byte_slice(hit.start, length: hit.end - hit.start)
      previous_end = hit.end
    }
  }
  Ok(fields)
}
# The fields and the separator texts between them, for split's fourth argument.
type Split = {fields: List[Str], separators: List[Str]}
pure split_with_separators(content: Str, separator: Str, regex_mode: Bool, ignore_case: Bool) -> Result[Split] {
  return Ok({fields: [], separators: []}) when content.is_empty()
  var pattern = separator
  if separator == " " and ! regex_mode { pattern = "[ \t\n]+" } else if separator.is_empty() and ! regex_mode {
    let characters = content.split("")
    return Ok({fields: characters, separators: ["" for _ in range(characters.len() - 1)]})
  } else if separator.count_chars() == 1 and ! regex_mode {
    pattern = if separator in REGEX_SPECIAL { "\\" + separator } else { separator }
  }
  var fields = []
  var seps = []
  var start = 0
  var leading = ""
  for hit in rx_matches(pattern, content, ignore_case)? {
    continue when hit.start == hit.end
    if separator == " " and ! regex_mode and hit.start == 0 {
      leading = content.byte_slice(0, length: hit.end)
      start = hit.end
      continue
    }
    fields += [content.byte_slice(start, length: hit.start - start)]
    seps += [content.byte_slice(hit.start, length: hit.end - hit.start)]
    start = hit.end
  }
  let rest = content.byte_slice(start)
  if ! (separator == " " and ! regex_mode and rest.is_empty()) { fields += [rest] }
  Ok({fields: fields, separators: if leading.is_empty() { seps } else { [leading, @seps] }})
}
# Rebuilds $0 from the fields.
pure joined_fields(fields: List[RecordField], separator: Str, conversion: Str) -> Result[Str] {
  let pieces = collect {
    for field in fields {
      match field {
        text is Str => yield text
        value is Scalar => yield scalar_text(value, conversion)?
      }
    }
  }
  Ok(pieces.join(separator))
}


type MainState = {reader: Reader, active: Bool, index: Int, opened: Bool, stdin_used: Bool, finished: Bool}
type Advanced = {state: MainState, stdin: Reader, record: Str?, terminator: Str, filename: Str?, bindings: List[Str], argind: Int}

# The next record of the main input, opening files named by ARGV on demand.
# ARGV and ARGC are consulted live, so the program can edit the operand list.
proc advance_main(start: MainState, standard_input: Reader, operands: Table, count: Int, separator: Str, ignore_case: Bool) -> Result[Advanced] {
  var state = start
  var stdin = standard_input
  var bindings = []
  var filename = null
  var argind = 0
  loop {
    if state.finished { return Ok({state: state, stdin: stdin, record: null, terminator: "", filename: filename, bindings: bindings, argind: argind}) }
    if state.active {
      let uses_stdin = state.reader.fd == 0
      let current = if uses_stdin { stdin } else { state.reader }
      let got = read_record(current, separator, ignore_case)?
      if uses_stdin { stdin = got.reader }
      state.reader = got.reader
      if got.record != null { return Ok({state: state, stdin: stdin, record: got.record, terminator: got.terminator, filename: filename, bindings: bindings, argind: argind}) }
      if got.reader.fd > 0 { unix.close_fd(got.reader.fd) }
      state.active = false
      continue
    }
    var opened = false
    while state.index < count {
      let index = state.index
      state.index += 1
      let key = f"{index}"
      continue when key not in operands.cells
      let argument = plain_text((operands.cells.get(key) ?? Cell(Empty, 0)).value)?
      continue when argument.is_empty()
      if assignment_operand(argument) { bindings += [argument]; continue }
      state.opened = true
      argind = index
      if argument == "-" or argument == "/dev/stdin" {
        filename = argument
        state.reader = stdin
        state.active = true
        opened = true
        break
      }
      match fs.stat(fp"{argument}", follow_symlinks: true) {
        Ok(info) => {
          if info.kind == "dir" {
            warn_plain(f"command line argument `{argument}' is a directory: skipped")
            continue
          }
        }
        Err(failure) => { return Err(fatal_error(f"cannot open file `{argument}' for reading: {reason_of(failure)}")) }
      }
      match unix.open_fd(fp"{argument}", nonblock: false) {
        Ok(fd) => {
          filename = argument
          state.reader = Reader(fd:, text: "", at: 0, done: false, tail: b"", pollable: false, lossy: false, job: null, name: argument, command: false)
          state.active = true
          opened = true
        }
        Err(failure) => { return Err(fatal_error(f"cannot open file `{argument}' for reading: {reason_of(failure)}")) }
      }
      break
    }
    continue when opened
    if ! state.opened and ! state.stdin_used {
      state.stdin_used = true
      state.opened = true
      filename = "-"
      state.reader = stdin
      state.active = true
      continue
    }
    state.finished = true
  }
}


type Closing = {readers: Map[Reader], writers: Map[Writer], code: Int}
# close(name): finishes a reader or writer with that name and returns its
# status: 0 for files, the command's exit status for commands, -1 when
# nothing by that name is open.
proc close_stream(open_readers: Map[Reader], open_writers: Map[Writer], target: Str, lossy: Bool) -> Result[Closing] {
  var readers = open_readers
  var writers = open_writers
  var code = -1
  var found = false
  for key in [f">{target}", f"|{target}"] {
    continue when key not in writers
    let writer = writers.get(key) ?? no_writer()
    writers = writers.remove(key)
    found = true
    if writer.fd >= 0 and ! writer.pending.is_empty() {
      match write_all(writer.fd, output_bytes(writer.pending, lossy)) {
        Ok(_) => {}
        Err(failure) => { return Err(fatal_error(f"flush to \"{writer.name}\" failed: {reason_of(failure)}")) }
      }
    }
    if writer.fd >= 0 { unix.close_fd(writer.fd) }
    code = 0
    if writer.command {
      if let handle = writer.job {
        let status = wait handle ?
        code = status_code(status)
      }
    }
  }
  for key in [f"<{target}", f"|{target}"] {
    continue when key not in readers
    let reader = readers.get(key) ?? no_reader()
    readers = readers.remove(key)
    found = true
    if reader.fd > 0 { unix.close_fd(reader.fd) }
    code = 0
    if reader.command {
      if let handle = reader.job {
        let status = wait handle ?
        code = status_code(status)
      }
    }
  }
  Ok({readers: readers, writers: writers, code: if found { code } else { -1 }})
}
# Everything still open is closed at exit: files and commands first (waiting
# for the commands); standard output is flushed by the caller afterwards.
proc close_all(open_readers: Map[Reader], open_writers: Map[Writer], lossy: Bool) {
  for key in open_writers.keys() {
    let writer = open_writers.get(key) ?? no_writer()
    if writer.fd >= 0 and ! writer.pending.is_empty() {
      match write_all(writer.fd, output_bytes(writer.pending, lossy)) {
        Ok(_) => {}
        Err(failure) => { return Err(bare_fatal(f"flush to \"{writer.name}\" failed: {reason_of(failure)}")) }
      }
    }
    if writer.fd >= 0 { unix.close_fd(writer.fd) }
    if writer.command {
      if let handle = writer.job { let _ = wait handle ? }
    }
  }
  for key in open_readers.keys() {
    let reader = open_readers.get(key) ?? no_reader()
    if reader.fd > 0 { unix.close_fd(reader.fd) }
    if reader.command {
      if let handle = reader.job { let _ = wait handle ? }
    }
  }
}

# Dynamic regular expressions fail at run time with the engine's message.
pure dynamic_matches(pattern: Str, content: Str, ignore_case: Bool) -> Result[List[Match]] {
  match rx_matches(pattern, content, ignore_case) {
    Ok(hits) => Ok(hits)
    Err(failure) => Err(error.failure(f"fatal: invalid regexp: {regex_message(failure.message)}: /{pattern}/"))
  }
}

type SortItem = {rank: Int, number: Float, text: Str, value: Scalar}

pure upper_text(content: Str) -> Str {
  return content.upper() when is_ascii_text(content)
  [convert_case(character, true) for character in content].join("")
}
pure lower_text(content: Str) -> Str {
  return content.lower() when is_ascii_text(content)
  [convert_case(character, false) for character in content].join("")
}
# One character at a time, as towupper does: a conversion that would change
# the length (other than sharp s) leaves the character alone.
pure convert_case(character: Str, upper: Bool) -> Str {
  return if upper { "ẞ" } else { character } when character == "ß"
  return "�" when code_point(character) >= 1113984
  let changed = if upper { character.upper() } else { character.lower() }
  if changed.count_chars() == 1 { changed } else { character }
}
# Replacement text of sub and gsub with GNU awk's backslash rules: "\\\&" is a
# literal backslash and ampersand, "\\&" a backslash followed by the matched
# text, "\&" a literal ampersand; any other backslash stays.
pure substitute(replacement: Str, matched: Str) -> Str {
  var out = ""
  var at = 0
  while at < replacement.byte_len() {
    let byte = replacement.byte_at(at) ?? 0
    if byte == 38 { out += matched; at += 1 } else if byte == 92 {
      if replacement.byte_slice(at, length: 4) == "\\\\\\&" {
        out += "\\&"
        at += 4
      } else if replacement.byte_slice(at, length: 3) == "\\\\&" {
        out += "\\" + matched
        at += 3
      } else if replacement.byte_slice(at, length: 2) == "\\&" {
        out += "&"
        at += 2
      } else {
        out += "\\"
        at += 1
      }
    } else {
      let ampersand = replacement.find("&", at) ?? replacement.byte_len()
      let slash = replacement.find("\\", at) ?? replacement.byte_len()
      let end = if ampersand < slash { ampersand } else { slash }
      out += replacement.byte_slice(at, length: end - at)
      at = end
    }
  }
  out
}
pure strtonum(text: Str) -> Result[Float] {
  let plain = trimmed(text)
  var negative = false
  var body = plain
  if body.starts_with("-") { negative = true; body = body.byte_slice(1) } else if body.starts_with("+") { body = body.byte_slice(1) }
  var value = 0.0
  # A sign takes the number out of the hexadecimal and octal notations.
  let signed = plain != body
  if ! signed and (body.starts_with("0x") or body.starts_with("0X")) and body.byte_len() > 2 {
    var at = 2
    while at < body.byte_len() and hex_digit(body.byte_at(at) ?? 0) { value = value * 16.0 + digit_value(body.byte_at(at) ?? 48).float(); at += 1 }
  } else if ! signed and body.starts_with("0") and body.byte_len() > 1 and octal_literal(body) {
    for at in range(body.byte_len()) { value = value * 8.0 + digit_value(body.byte_at(at) ?? 48).float() }
  } else {
    value = numeric_prefix(body)?
  }
  Ok(if negative { -value } else { value })
}
pure type_name(value: Scalar) -> Str {
  match value {
    Empty => "unassigned"
    Numeric(_) | Nan(_) => "number"
    String(_) => "string"
    Input(_, n) => if n != null { "strnum" } else { "string" }
  }
}
# Sort keys follow the requested order: numbers sort before strings for the
# value-type orders, and a numeric order compares numeric value only.
pure sort_item(value: Scalar, subscript: Str, how: Str) -> Result[SortItem] {
  let text = plain_text(value)?
  let numeric_order = how.starts_with("@ind_num") or how.starts_with("@val_num")
  if how.starts_with("@val_str") or how.starts_with("@ind_str") { return Ok({rank: 0, number: 0.0, text: text, value: value}) }
  if how.starts_with("@ind_num") { return Ok({rank: 0, number: number(input(subscript)?)?, text: subscript, value: value}) }
  if numeric_order or numeric(value) { return Ok({rank: 0, number: number(value)?, text: text, value: value}) }
  Ok({rank: 1, number: 0.0, text: text, value: value})
}
pure item_before(a: SortItem, b: SortItem, descending: Bool) -> Bool {
  var less = false
  if a.rank != b.rank { less = a.rank < b.rank } else if a.rank == 0 and (a.number < b.number or a.number > b.number) { less = a.number < b.number } else { less = a.text < b.text }
  if descending { return ! less and (a.rank != b.rank or a.number < b.number or a.number > b.number or a.text != b.text) }
  less
}
pure merge_sort(items: List[SortItem], descending: Bool) -> List[SortItem] {
  return items when items.len() <= 1
  let middle = items.len() / 2
  let left = merge_sort(items[..middle], descending)
  let right = merge_sort(items[middle..], descending)
  let merged = collect {
    var i = 0
    var j = 0
    while i < left.len() and j < right.len() {
      if item_before(right[j], left[i], descending) { yield right[j]; j += 1 } else { yield left[i]; i += 1 }
    }
    while i < left.len() { yield left[i]; i += 1 }
    while j < right.len() { yield right[j]; j += 1 }
  }
  merged
}
# Days since 1970-01-01 of a proleptic Gregorian date.
pure days_from_civil(year: Int, month: Int, day: Int) -> Int {
  let shifted = if month <= 2 { year - 1 } else { year }
  let era = if shifted >= 0 { shifted / 400 } else { (shifted - 399) / 400 }
  let year_of_era = shifted - era * 400
  let month_index = if month > 2 { month - 3 } else { month + 9 }
  let day_of_year = (153 * month_index + 2) / 5 + day - 1
  let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year
  era * 146097 + day_of_era - 719468
}
# mktime("YYYY MM DD HH MM SS [DST]"): out-of-range fields roll over; the
# result is local time as seconds since the epoch, or -1 for malformed text.
# An optionally signed decimal integer; zero padding is allowed.
pure leading_integer(word: Str) -> Int? {
  let negative = word.starts_with("-")
  let digits = if negative or word.starts_with("+") { word.byte_slice(1) } else { word }
  return null when digits.is_empty()
  var value = 0
  for index in range(digits.byte_len()) {
    let byte = digits.byte_at(index) ?? 0
    return null when byte < 48 or byte > 57
    value = value * 10 + (byte - 48)
  }
  if negative { 0 - value } else { value }
}
proc make_time(spec: Str, utc: Bool) -> Result[Int] {
  let parts = collect {
    for word in spec.replace("\t", with: " ").replace("\n", with: " ").split(" ") {
      continue when word.is_empty()
      let parsed_number = leading_integer(word)
      return Ok(-1) when parsed_number == null
      yield parsed_number
    }
  }
  return Ok(-1) when parts.len() < 6
  var year = parts[0]
  var month = parts[1] - 1
  year += month / 12
  month = month % 12
  if month < 0 { month += 12; year -= 1 }
  let days = days_from_civil(year, month + 1, 1) + parts[2] - 1
  let seconds = days * 86400 + parts[3] * 3600 + parts[4] * 60 + parts[5]
  return Ok(seconds) when utc
  let calendar = time.to_calendar(seconds * 1000000000, true)?
  if let Ok(stamp) = time.from_calendar(
    calendar.year,
    calendar.month,
    calendar.day,
    calendar.hour,
    calendar.minute,
    calendar.second,
  ) {
    Ok(stamp / 1000000000)
  } else {
    Ok(-1)
  }
}
# gensub: how is "g"/"G" for all matches or the number of the match to replace;
# \\0 and & stand for the match, \\1 to \\9 for groups, \\\\ and \\& for literals.
proc gensub(globals: Map[Scalar], pattern: Str, replacement: Str, how: Scalar, target: Str) -> Result[Str] {
  let mode = plain_text(globals.get("CONVFMT") ?? Empty)? |> scalar_text(how, _)?
  var global = false
  var which = 1
  if mode.starts_with("g") or mode.starts_with("G") { global = true } else {
    which = integer(number(how)?)?
    if which < 1 { which = 1 }
  }
  var out = ""
  var copied = 0
  var counted = 0
  var previous_end = -1
  for hit in rx_matches(pattern, target, fold_case(globals))? {
    continue when hit.start == hit.end and previous_end == hit.start
    counted += 1
    previous_end = hit.end
    continue when ! global and counted != which
    let matched = target.byte_slice(hit.start, length: hit.end - hit.start)
    var groups: List[Str] = [matched]
    if "\\" in replacement {
      let caps = rx_captures(pattern, matched, fold_case(globals))?
      for item in caps[1..] {
        if item == null { groups += [""] } else {
          let span = item ?? Match(start: 0, end: 0)
          groups += [matched.byte_slice(span.start, length: span.end - span.start)]
        }
      }
    }
    var piece = ""
    let chars = replacement.split("")
    var at = 0
    while at < chars.len() {
      let c = chars[at]
      if c == "\\" and at + 1 < chars.len() {
        let next = chars[at + 1]
        if next.byte_len() == 1 and digit(next.byte_at(0) ?? 0) {
          let index = (next.byte_at(0) ?? 48) - 48
          piece += if index < groups.len() { groups[index] } else { "" }
          at += 2
        } else if next == "&" { piece += "&"; at += 2 } else if next == "\\" { piece += "\\"; at += 2 } else { piece += "\\"; at += 1 }
      } else if c == "&" { piece += matched; at += 1 } else { piece += c; at += 1 }
    }
    out += target.byte_slice(copied, length: hit.start - copied) + piece
    copied = hit.end
    break unless global
  }
  Ok(out + target.byte_slice(copied))
}
pure to_bit_operand(operation_name: Str, position: Int, value: Float) -> Result[Float] {
  guard ! (value < 0.0) else { return Err(fatal_error(f"{operation_name}: argument {position} negative value {float_text(value, "%.6g") ?? ""} is not allowed")) }
  Ok(truncate(value))
}
# and, or and xor over unsigned 64-bit operands. A value that does not fit is
# taken as zero. The result is handed back as a double: when its set bits span
# more than 53 positions GNU awk keeps only the low 53 bits.
pure bit_fold(operation_name: Str, operands: List[Float]) -> Float {
  var rest = [if value >= 18446744073709551616.0 { 0.0 } else { value } for value in operands]
  var kept = 0.0
  var whole = 0.0
  var weight = 1.0
  var lowest = -1
  var highest = -1
  for position in range(64) {
    var combined = -1.0
    for index in range(rest.len()) {
      let bit = rest[index] - 2.0 * truncate(rest[index] / 2.0)
      rest[index] = truncate(rest[index] / 2.0)
      if combined < 0.0 { combined = bit } else if operation_name == "and" { combined = combined * bit } else if operation_name == "or" { combined = if combined + bit > 0.0 { 1.0 } else { 0.0 } } else { combined = if combined != bit { 1.0 } else { 0.0 } }
    }
    if combined > 0.0 {
      whole += weight
      if position < 53 { kept += weight }
      if lowest < 0 { lowest = position }
      highest = position
    }
    weight *= 2.0
  }
  if highest - lowest + 1 <= 53 { whole } else { kept }
}
pure arith(op: Str, a: Float, b: Float) -> Result[Float] {
  return Ok(a + b) when op == "+"
  return Ok(a - b) when op == "-"
  return Ok(a * b) when op == "*"
  return Ok(a / b) when op == "/"
  return Ok(a.pow(b)) when op == "^"
  if op == "%" {
    let q = truncate(a / b)
    return Ok(a - q * b)
  }
  Err(unsupported(f"operator {op}"))
}
pure compare(left: Scalar, right: Scalar, conversion: Str, fold: Bool) -> Result[Int] {
  if numeric(left) and numeric(right) {
    # Negative zero equals zero in awk although it orders before it here.
    var a = number(left)?
    var b = number(right)?
    if a == -0.0 { a = 0.0 }
    if b == -0.0 { b = 0.0 }
    return Ok(if a < b { -1 } else if a > b { 1 } else { 0 })
  }
  var a = scalar_text(left, conversion)?
  var b = scalar_text(right, conversion)?
  if fold { a = lower_text(a); b = lower_text(b) }
  Ok(if a < b { -1 } else if a > b { 1 } else { 0 })
}


pure context_text(globals: Map[Scalar]) -> Str {
  let fnr = number(globals.get("FNR") ?? Empty) ?? 0.0
  if fnr > 0.0 {
    let filename = plain_text(globals.get("FILENAME") ?? Empty) ?? ""
    let line = float_text(fnr, "%.6g") ?? "0"
    return f"(FILENAME={filename} FNR={line}) "
  }
  ""
}
# Relational operators on numbers where NaN is unordered; op is 0 for <, 1 for
# <=, 2 for ==, 3 for !=, 4 for >, 5 for >=.
pure relation(op: Int, left: Scalar, right: Scalar, conversion: Str, fold: Bool) -> Result[Bool] {
  if numeric(left) and numeric(right) {
    let x = number(left)?
    let y = number(right)?
    return Ok(op == 3) when is_nan(x) or is_nan(y)
  }
  let order = compare(left, right, conversion, fold)?
  Ok(if op == 0 { order < 0 } else if op == 1 { order <= 0 } else if op == 2 { order == 0 } else if op == 3 { order != 0 } else if op == 4 { order > 0 } else { order >= 0 })
}
# The fields of a record under the current field-splitting variable.
pure record_fields(record: Str, globals: Map[Scalar], mode: Int, separator: Str, ignore_case: Bool) -> Result[List[RecordField]] {
  let pieces = if mode == 1 {
    cut_fields(record, parse_field_widths(plain_text(globals.get("FIELDWIDTHS") ?? Empty)?)?)?
  } else if mode == 2 {
    plain_text(globals.get("FPAT") ?? Empty)? |> pattern_fields(record, _)?
  } else {
    split_fields(record, separator, false, ignore_case)?
  }
  Ok([@pieces])
}
# Subscripts on the stack joined with SUBSEP.
pure subscript_key(stack: List[Scalar], top: Int, count: Int, globals: Map[Scalar]) -> Result[Str] {
  if count == 1 {
    let value = stack[top - 1]
    return match value {
      String(content) | Input(content, _) => Ok(content)
      else => scalar_text(value, plain_text(globals.get("CONVFMT") ?? Empty)?)
    }
  }
  let separator = plain_text(globals.get("SUBSEP") ?? Empty)?
  let conversion = plain_text(globals.get("CONVFMT") ?? Empty)?
  let pieces = collect {
    for at in range(top - count, top) { yield scalar_text(stack[at], conversion)? }
  }
  Ok(pieces.join(separator))
}
pure no_cell() -> Cell { Cell(Empty, -1) }
# A failure with its source position and context, and the output the program
# had produced but not yet written.
pure placed(labels: List[Str], site: Int, globals: Map[Scalar], out: Str, failure: Error) -> Error {
  AwkError.Fatal(message: f"{labels[site]}: {context_text(globals)}{failure.message}", pending: out)
}

# A resolved assignment target. kind: 1 global, 2 NF, 3 local slot, 4 field
# (slot is the field index), 5 array element (name is the array), 6 $0, 7
# nowhere (a constant). `used` is how many operands the target took off the
# stack, and `current` its present value.
type Target = {kind: Int, name: Str, slot: Int, key: Str, used: Int, current: Scalar}
# The failure for a scalar used as an array; a function parameter is named as one.
pure scalar_as_array(variable_name: Str, parameter: Bool) -> Error {
  fatal_error(f"attempt to use scalar {if parameter { "parameter " } else { "" }}`{variable_name}' as an array")
}
pure array_target(array: Str, variable_name: Str, parameter: Bool, key: Str, used: Int, arrays: Map[Table], globals: Map[Scalar]) -> Result[Target] {
  return Err(scalar_as_array(variable_name, parameter)) when array in globals
  var current: Scalar = Empty
  if array in arrays { current = (arrays[array].cells.get(key) ?? no_cell()).value }
  Ok({kind: 5, name: array, slot: 0, key: key, used: used, current: current})
}
# top is the stack height with any value to store already removed.
pure resolve_target(spot: Spot, stack: List[Scalar], top: Int, globals: Map[Scalar], arrays: Map[Table], slots: List[Scalar], aliases: List[Str], fields: List[RecordField], record: Str) -> Result[Target] {
  match spot {
    SpotGlobal(variable_name) => {
      if variable_name in arrays { return Err(fatal_error(f"attempt to use array `{variable_name}' in a scalar context")) }
      Ok({kind: 1, name: variable_name, slot: 0, key: "", used: 0, current: globals.get(variable_name) ?? Empty})
    }
    SpotNF => Ok({kind: 2, name: "NF", slot: 0, key: "", used: 0, current: globals.get("NF") ?? Empty})
    SpotLocal(slot, variable_name) => {
      if aliases[slot] != "" and aliases[slot] in arrays { return Err(fatal_error(f"attempt to use array `{variable_name} (from {aliases[slot]})' in a scalar context")) }
      Ok({kind: 3, name: variable_name, slot: slot, key: "", used: 0, current: slots[slot]})
    }
    SpotField => {
        let index = number(stack[top - 1])? |> integer(_)?
      if index < 0 or index > MAX_FIELD_INDEX { return Err(fatal_error(f"attempt to access field {index}")) }
      let current = if index == 0 { Input(record, null) } else {
        match fields.get(index - 1) ?? EMPTY_FIELD {
          text is Str => input(text)?
          value is Scalar => value
        }
      }
      Ok({kind: 4, name: "", slot: index, key: "", used: 1, current: current})
    }
    SpotRecord => Ok({kind: 6, name: "", slot: 0, key: "", used: 0, current: Input(record, null)})
    SpotIndexGlobal(variable_name, count) => array_target(variable_name, variable_name, false, subscript_key(stack, top, count, globals)?, count, arrays, globals)
    SpotIndexLocal(slot, variable_name, count) => {
      let array = aliases[slot]
      return Err(scalar_as_array(variable_name, true)) when array == "" or slots[slot] != Empty
      array_target(array, variable_name, true, subscript_key(stack, top, count, globals)?, count, arrays, globals)
    }
    SpotNone => Ok({kind: 7, name: "", slot: 0, key: "", used: 0, current: Empty})
  }
}
# The array a spot names, for operations on whole arrays.
pure array_of(spot: Spot, slots: List[Scalar], aliases: List[Str], globals: Map[Scalar]) -> Result[Str] {
  match spot {
    SpotGlobal(variable_name) => {
      return Err(scalar_as_array(variable_name, false)) when variable_name in globals
      Ok(variable_name)
    }
    SpotLocal(slot, variable_name) => {
      return Err(scalar_as_array(variable_name, true)) when aliases[slot] == "" or slots[slot] != Empty
      Ok(aliases[slot])
    }
    else => Err(fatal_error("an array name is required"))
  }
}

# Writes the program's pending standard output to the host.
proc emit_stdout(text: Str, lossy: Bool) -> Result[Unit] {
  return when text.is_empty()
  match io.write_stdout_bytes(output_bytes(text, lossy)) {
    Ok(_) => {}
    Err(failure) => { return Err(fatal_error(f"print to \"standard output\" failed ({reason_of(failure)})")) }
  }
  match io.flush_stdout() {
    Ok(_) => Ok()
    Err(failure) => Err(fatal_error(f"print to \"standard output\" failed ({reason_of(failure)})"))
  }
}

pure invariant_record_setup(program: Program) -> Bool {
  for seen in program.uses { return false when seen.name in RECORD_VARIABLES }
  for node in program.statements {
    # A for-in key is assigned by the loop and is absent from program.uses.
    if let Each(key, _, _) = node { return false when key in RECORD_VARIABLES }
  }
  true
}

# Runs a linked program over ARGV-selected input and returns the exit status.
proc run_machine(program: Program, linked: Linked, arguments: List[Str], assignments: List[Str], interactive: Bool, mode: Int) -> Result[Int] {
  let {ops, labels, entries, ..} = linked
  let functions = program.functions
  var globals: Map[Scalar] = {FS: String(" "), OFS: String(" "), RS: String("\n"), RT: String(""), ORS: String("\n"), SUBSEP: String("\u{1c}"), OFMT: String("%.6g"), CONVFMT: String("%.6g"), NR: Numeric(0.0), FNR: Numeric(0.0), NF: Numeric(0.0), RSTART: Numeric(0.0), RLENGTH: Numeric(0.0), FILENAME: String(""), ARGIND: Numeric(0.0), BINMODE: Numeric(0.0), LINT: Numeric(0.0), TEXTDOMAIN: String("messages"), IGNORECASE: Numeric(0.0), FPAT: String("[^[:space:]]+"), FIELDWIDTHS: String(""), ERRNO: String(""), PREC: Numeric(53.0), ROUNDMODE: String("N")}
  var arrays: Map[Table] = {}
  var operand_cells: Map[Cell] = {"0": Cell(String("awk"), 0)}
  for at in range(arguments.len()) { operand_cells = operand_cells.set(f"{at + 1}", Cell(input(arguments[at])?, at + 1)) }
  arrays = arrays.set("ARGV", grown_table(operand_cells, "0"))
  globals["ARGC"] = Numeric((arguments.len() + 1).float())
  if program.environ {
    var environment: Map[Cell] = {}
    var count = 0
    var first_name = ""
    for entry in env.list()? {
      if count == 0 { first_name = entry.name }
      environment = environment.set(entry.name, Cell(input(entry.value)?, count))
      count += 1
    }
    arrays = arrays.set("ENVIRON", grown_table(environment, first_name))
  }
  var assigned_mapped = false
  var warned_extension = false
  var field_mode = 0
  for item in assignments {
    let equals = item.find("=") ?? 0
    let variable = assigned_name(item.byte_slice(0, length: equals), mode)
    let decoded = escaped(bytes.from_text(item.byte_slice(equals + 1)), 0, -1, mode != 2)?
    if holds_mapped_bytes(decoded.content) { assigned_mapped = true }
    field_mode = field_mode_after(variable, input(decoded.content)?, field_mode)?
    for note in decoded.notes { warn_plain(note) }
    if mode != 0 and ! warned_extension and extension_variable(variable) {
      warned_extension = true
      warn_plain(f"`{shown_name(variable)}' is a gawk extension")
    }
    globals[variable] = input(decoded.content)?
  }
  var fields: List[RecordField] = []
  var record = ""
  var stack: List[Scalar] = [Empty for _ in range(512)]
  var sp = 0
  var slots: List[Scalar] = []
  var aliases = []
  var frames: List[Frame] = []
  var iterators: List[Iteration] = []
  var readers: Map[Reader] = {}
  var writers: Map[Writer] = {}
  var stdin_reader = Reader(fd: 0, text: "", at: 0, done: false, tail: b"", pollable: false, lossy: false, job: null, name: "-", command: false)
  var out = ""
  var lossy = assigned_mapped
  for node in program.expressions {
    if let Text(content) = node { if holds_mapped_bytes(content) { lossy = true } }
  }
  var status = 0
  var site = 0
  var located = false
  var pc = 0
  var phase = 0
  var main = MainState(reader: no_reader(), active: false, index: 1, opened: false, stdin_used: false, finished: false)
  let invariant_setup = invariant_record_setup(program)
  var prepared_input = false
  var prepared_split = false
  var input_count = 0
  var input_separator = ""
  var input_ignore_case = false
  var split_separator = ""
  var split_ignore_case = false
  var ranges = [false for _ in range(linked.rules)]
  var rng = seed_generator(1)
  var seed_value = 1.0
  var temporary = Temporary(root: null, base: null, count: 0)
  var calls = 0
  var result: Scalar = Empty
  var produced = false
  var pending = 0
  var pending_name = ""
  var pending_slot = 0
  var pending_key = ""
  var pending_value: Scalar = Empty
  let outcome = try {
    loop {
      let op = ops[pc]
      pc += 1
      produced = false
      pending = 0
      match op {
        OpPushNumber(n) => { result = Numeric(n); produced = true }
        OpPushText(content) => { result = String(content); produced = true }
        OpLoadGlobal(variable_name) => {
          if variable_name in globals { result = globals.get(variable_name) ?? Empty } else {
            if variable_name in arrays { Err(fatal_error(f"attempt to use array `{variable_name}' in a scalar context"))? }
            # Reading an untyped variable settles it as a scalar for good.
            globals[variable_name] = Empty
            result = Empty
          }
          produced = true
        }
        OpLoadLocal(slot, variable_name) => {
          result = slots[slot]
          if aliases[slot] != "" and aliases[slot] in arrays { Err(fatal_error(f"attempt to use array `{variable_name} (from {aliases[slot]})' in a scalar context"))? }
          if aliases[slot] != "" and slots[slot] == Empty and ! (aliases[slot] in globals) { globals[aliases[slot]] = Empty }
          produced = true
        }
        OpLoadField(literal) => {
          let index = if literal == null {
            let computed = number(stack[sp - 1])? |> integer(_)?
            sp -= 1
            if computed < 0 or computed > MAX_FIELD_INDEX { Err(fatal_error(f"attempt to access field {computed}"))? }
            computed
          } else { literal }
          if index == 0 {
            result = input(record)?
          } else {
            match fields.get(index - 1) ?? EMPTY_FIELD {
              text is Str => {
                result = input(text)?
                fields[index - 1] = result
              }
              value is Scalar => { result = value }
            }
          }
          produced = true
        }
        OpLoadIndexGlobal(variable_name, count) => {
          let key = subscript_key(stack, sp, count, globals)?
          sp -= count
          if variable_name in globals { Err(scalar_as_array(variable_name, false))? }
          if variable_name not in arrays { arrays[variable_name] = empty_table() }
          let cell = arrays[variable_name].cells.get(key) ?? no_cell()
          if cell.seq >= 0 { result = cell.value } else {
            pending = 5
            pending_name = variable_name
            pending_key = key
            pending_value = Empty
            result = Empty
          }
          produced = true
        }
        OpLoadIndexLocal(slot, variable_name, count) => {
          let key = subscript_key(stack, sp, count, globals)?
          sp -= count
          let array = aliases[slot]
          if array == "" or slots[slot] != Empty { Err(scalar_as_array(variable_name, true))? }
          if array not in arrays { arrays[array] = empty_table() }
          let cell = arrays[array].cells.get(key) ?? no_cell()
          if cell.seq >= 0 { result = cell.value } else {
            pending = 5
            pending_name = array
            pending_key = key
            pending_value = Empty
            result = Empty
          }
          produced = true
        }
        OpMatchRecord(pattern) => {
          result = Numeric(if dynamic_matches(pattern, record, fold_case(globals))?.is_empty() { 0.0 } else { 1.0 })
          produced = true
        }
        OpStore(spot) => {
          let target = resolve_target(spot, stack, sp - 1, globals, arrays, slots, aliases, fields, record)?
          pending_value = stack[sp - 1]
          pending = target.kind
          pending_name = target.name
          pending_slot = target.slot
          pending_key = target.key
          # The value replaces the operands of its target and stays as the result.
          stack[sp - 1 - target.used] = pending_value
          sp -= target.used
        }
        OpArith(spot, operator) => {
          let operand = number(stack[sp - 1])?
          if (operator == "/" or operator == "%") and operand == 0.0 { Err(fatal_error(f"division by zero attempted in `{operator}='"))? }
          let target = resolve_target(spot, stack, sp - 1, globals, arrays, slots, aliases, fields, record)?
          pending_value = Numeric(arith(operator, number(target.current)?, operand)?)
          pending = target.kind
          pending_name = target.name
          pending_slot = target.slot
          pending_key = target.key
          stack[sp - 1 - target.used] = pending_value
          sp -= target.used
        }
        OpIncrement(spot, delta, post) => {
          let target = resolve_target(spot, stack, sp, globals, arrays, slots, aliases, fields, record)?
          let old = number(target.current)?
          pending_value = Numeric(old + delta)
          pending = target.kind
          pending_name = target.name
          pending_slot = target.slot
          pending_key = target.key
          sp -= target.used
          result = if post { Numeric(old) } else { pending_value }
          produced = true
        }
        OpAdd => { let b = number(stack[sp - 1])?; let a = number(stack[sp - 2])?; sp -= 2; result = Numeric(a + b); produced = true }
        OpSubtract => { let b = number(stack[sp - 1])?; let a = number(stack[sp - 2])?; sp -= 2; result = Numeric(a - b); produced = true }
        OpMultiply => { let b = number(stack[sp - 1])?; let a = number(stack[sp - 2])?; sp -= 2; result = Numeric(a * b); produced = true }
        OpDivide => {
          let b = number(stack[sp - 1])?
          let a = number(stack[sp - 2])?
          sp -= 2
          if b == 0.0 { Err(fatal_error("division by zero attempted"))? }
          result = Numeric(a / b)
          produced = true
        }
        OpModulo => {
          let b = number(stack[sp - 1])?
          let a = number(stack[sp - 2])?
          sp -= 2
          if b == 0.0 { Err(fatal_error("division by zero attempted in `%'"))? }
          result = Numeric(arith("%", a, b)?)
          produced = true
        }
        OpPower => { let b = number(stack[sp - 1])?; let a = number(stack[sp - 2])?; sp -= 2; result = Numeric(a.pow(b)); produced = true }
        OpConcat => {
          let conversion = plain_text(globals.get("CONVFMT") ?? Empty)?
          let b = scalar_text(stack[sp - 1], conversion)?
          let a = scalar_text(stack[sp - 2], conversion)?
          sp -= 2
          result = String(a + b)
          produced = true
        }
        OpLess => { result = Numeric(if relation(0, stack[sp - 2], stack[sp - 1], plain_text(globals.get("CONVFMT") ?? Empty)?, fold_case(globals)) { 1.0 } else { 0.0 }); sp -= 2; produced = true }
        OpLessEqual => { result = Numeric(if relation(1, stack[sp - 2], stack[sp - 1], plain_text(globals.get("CONVFMT") ?? Empty)?, fold_case(globals)) { 1.0 } else { 0.0 }); sp -= 2; produced = true }
        OpEqual => { result = Numeric(if relation(2, stack[sp - 2], stack[sp - 1], plain_text(globals.get("CONVFMT") ?? Empty)?, fold_case(globals)) { 1.0 } else { 0.0 }); sp -= 2; produced = true }
        OpNotEqual => { result = Numeric(if relation(3, stack[sp - 2], stack[sp - 1], plain_text(globals.get("CONVFMT") ?? Empty)?, fold_case(globals)) { 1.0 } else { 0.0 }); sp -= 2; produced = true }
        OpGreater => { result = Numeric(if relation(4, stack[sp - 2], stack[sp - 1], plain_text(globals.get("CONVFMT") ?? Empty)?, fold_case(globals)) { 1.0 } else { 0.0 }); sp -= 2; produced = true }
        OpGreaterEqual => { result = Numeric(if relation(5, stack[sp - 2], stack[sp - 1], plain_text(globals.get("CONVFMT") ?? Empty)?, fold_case(globals)) { 1.0 } else { 0.0 }); sp -= 2; produced = true }
        OpMatch => {
          let conversion = plain_text(globals.get("CONVFMT") ?? Empty)?
          let pattern = scalar_text(stack[sp - 1], conversion)?
          let subject = scalar_text(stack[sp - 2], conversion)?
          sp -= 2
          result = Numeric(if dynamic_matches(pattern, subject, fold_case(globals))?.is_empty() { 0.0 } else { 1.0 })
          produced = true
        }
        OpNotMatch => {
          let conversion = plain_text(globals.get("CONVFMT") ?? Empty)?
          let pattern = scalar_text(stack[sp - 1], conversion)?
          let subject = scalar_text(stack[sp - 2], conversion)?
          sp -= 2
          result = Numeric(if dynamic_matches(pattern, subject, fold_case(globals))?.is_empty() { 1.0 } else { 0.0 })
          produced = true
        }
        OpMatchLiteral(pattern) => {
          let subject = scalar_text(stack[sp - 1], plain_text(globals.get("CONVFMT") ?? Empty)?)?
          sp -= 1
          result = Numeric(if dynamic_matches(pattern, subject, fold_case(globals))?.is_empty() { 0.0 } else { 1.0 })
          produced = true
        }
        OpNotMatchLiteral(pattern) => {
          let subject = scalar_text(stack[sp - 1], plain_text(globals.get("CONVFMT") ?? Empty)?)?
          sp -= 1
          result = Numeric(if dynamic_matches(pattern, subject, fold_case(globals))?.is_empty() { 1.0 } else { 0.0 })
          produced = true
        }
        OpNegate => {
          let value = stack[sp - 1]
          sp -= 1
          if let Nan(positive) = value {
            result = Nan(! positive)
          } else {
            let n = number(value)?
            result = if is_nan(n) { Nan(true) } else { Numeric(-n) }
          }

          produced = true
        }
        OpPlus => {
          let value = stack[sp - 1]
          sp -= 1
          match value {
            Nan(_) => { result = value }
            else => {
              let n = number(value)?
              result = if is_nan(n) { Nan(false) } else { Numeric(n) }
            }
          }
          produced = true
        }
        OpNot => {
          let yes = truth(stack[sp - 1])?
          sp -= 1
          result = Numeric(if yes { 0.0 } else { 1.0 })
          produced = true
        }
        OpTruth => {
          let yes = truth(stack[sp - 1])?
          sp -= 1
          result = Numeric(if yes { 1.0 } else { 0.0 })
          produced = true
        }
        OpJumpUnless(code, offset) => {
          sp -= 2
          let left = stack[sp]
          let right = stack[sp + 1]
          var holds = false
          if let Numeric(a) = left {
            if let Numeric(b) = right {
              holds = if code == 0 {
                a < b
              } else if code == 1 {
                a <= b
              } else if code == 2 {
                a == b
              } else if code == 3 {
                a != b
              } else if code == 4 {
                a > b
              } else {
                a >= b
              }
              if a == -0.0 or b == -0.0 { holds = relation(code, left, right, "%.6g", false)? }
            } else {
              holds = relation(code, left, right, plain_text(globals.get("CONVFMT") ?? Empty)?, fold_case(globals))?
            }
          } else {
            holds = relation(code, left, right, plain_text(globals.get("CONVFMT") ?? Empty)?, fold_case(globals))?
          }

          if ! holds { pc += offset }
        }
        OpStoreGlobal(variable_name) => {
          if variable_name in arrays { Err(fatal_error(f"attempt to use array `{variable_name}' in a scalar context"))? }
          field_mode = field_mode_after(variable_name, stack[sp - 1], field_mode)?
          if mode != 0 and ! warned_extension and extension_variable(variable_name) {
            warned_extension = true
            write_all(2, bytes.from_text(f"awk: {labels[site]}: {context_text(globals)}warning: `{shown_name(variable_name)}' is a gawk extension\n"))
          }
          globals[variable_name] = stack[sp - 1]
          sp -= 1
        }
        OpIncGlobal(variable_name, delta) => {
          if mode != 0 and ! warned_extension and extension_variable(variable_name) {
            warned_extension = true
            write_all(2, bytes.from_text(f"awk: {labels[site]}: {context_text(globals)}warning: `{shown_name(variable_name)}' is a gawk extension\n"))
          }
          if variable_name in arrays { Err(fatal_error(f"attempt to use array `{variable_name}' in a scalar context"))? }
          let current = globals.get(variable_name) ?? Empty
          if let Numeric(n) = current {
            globals[variable_name] = Numeric(n + delta)
          } else {
            globals[variable_name] = Numeric(number(current)? + delta)
          }
        }
        OpJump(offset) => { pc += offset }
        OpJumpFalse(offset) => {
          sp -= 1
          if ! truth(stack[sp]) { pc += offset }
        }
        OpJumpTrue(offset) => {
          sp -= 1
          if truth(stack[sp]) { pc += offset }
        }
        OpShortAnd(offset) => {
          sp -= 1
          if ! truth(stack[sp]) { result = Numeric(0.0); produced = true; pc += offset }
        }
        OpShortOr(offset) => {
          sp -= 1
          if truth(stack[sp]) { result = Numeric(1.0); produced = true; pc += offset }
        }
        OpPop => { sp -= 1 }
        OpSetSite(index) => { site = index; located = true }
        OpHalt => { break }
        OpRangeActive(index, offset) => { if ranges[index] { pc += offset } }
        OpSetRange(index, active) => { ranges[index] = active }
        OpMember(spot) => {
          let target = resolve_target(spot, stack, sp, globals, arrays, slots, aliases, fields, record)?
          sp -= target.used
          if target.kind == 5 and target.name not in arrays { arrays[target.name] = empty_table() }
          result = Numeric(if target.kind == 5 and target.name in arrays and target.key in arrays[target.name].cells { 1.0 } else { 0.0 })
          produced = true
        }
        OpDelete(spot) => {
          let target = resolve_target(spot, stack, sp, globals, arrays, slots, aliases, fields, record)?
          sp -= target.used
          if target.name in arrays and target.key in arrays[target.name].cells {
            arrays[target.name].cells = arrays[target.name].cells.remove(target.key)
            if arrays[target.name].cells.is_empty() { arrays[target.name] = empty_table() }
          }
        }
        OpDeleteAll(spot) => {
          let array = array_of(spot, slots, aliases, globals)?
          arrays[array] = empty_table()
        }
        OpForInStart(spot) => {
          let array = array_of(spot, slots, aliases, globals)?
          if array not in arrays { arrays[array] = empty_table() }
          iterators += [Iteration(array_order(arrays[array]), 0)]
        }
        OpForInNext(offset, spot) => {
          let top = iterators.len() - 1
          if iterators[top].at >= iterators[top].keys.len() { pc += offset } else {
            pending_value = String(iterators[top].keys[iterators[top].at])
            iterators[top].at += 1
            match spot {
              SpotGlobal(variable_name) => { pending = 1; pending_name = variable_name }
              SpotLocal(slot, variable_name) => { pending = 3; pending_slot = slot; pending_name = variable_name }
              SpotNF => { pending = 2 }
              else => {}
            }
          }
        }
        OpForInEnd => { iterators = iterators[..iterators.len() - 1] }
        OpCall(function_name, kinds) => {
          if function_name not in entries { Err(fatal_error(f"function `{shown_name(function_name)}' not defined"))? }
          let function = functions.get(function_name) ?? Function([], 0, "")
          calls += 1
          # Arguments computed as values sit on the stack in order; names are
          # passed as references so the callee may use them as arrays.
          var computed = 0
          for kind in kinds {
            match kind {
              ArgValue => { computed += 1 }
              else => {}
            }
          }
          var taken = sp - computed
          var new_slots: List[Scalar] = []
          var new_aliases = []
          for at in range(function.parameters.len()) {
            if at >= kinds.len() {
              new_slots += [Empty]
              new_aliases += [f"\0{calls}:{at}"]
              continue
            }
            match kinds[at] {
              ArgValue => {
                new_slots += [stack[taken]]
                new_aliases += [""]
                taken += 1
              }
              ArgGlobal(variable) => {
                if variable in arrays {
                  new_slots += [Empty]
                  new_aliases += [variable]
                } else if variable in globals {
                  new_slots += [globals.get(variable) ?? Empty]
                  new_aliases += [""]
                } else {
                  new_slots += [Empty]
                  new_aliases += [variable]
                }
              }
              ArgLocal(slot) => {
                if aliases[slot] != "" and slots[slot] == Empty {
                  new_slots += [Empty]
                  new_aliases += [aliases[slot]]
                } else {
                  new_slots += [slots[slot]]
                  new_aliases += [""]
                }
              }
            }
          }
          sp = sp - computed
          if frames.len() > 2000 { Err(fatal_error("function call nesting too deep"))? }
          frames += [Frame(slots:, aliases:, return_to: pc, base: sp, iterators: iterators.len(), site:)]
          slots = new_slots
          aliases = new_aliases
          pc = entries.get(function_name) ?? 0
        }
        OpReturn => {
          let value = stack[sp - 1]
          let frame = frames[-1]
          frames = frames[..frames.len() - 1]
          sp = frame.base
          slots = frame.slots
          aliases = frame.aliases
          iterators = iterators[..frame.iterators]
          pc = frame.return_to
          site = frame.site
          result = value
          produced = true
        }
        OpReturnEmpty => {
          let frame = frames[-1]
          frames = frames[..frames.len() - 1]
          sp = frame.base
          slots = frame.slots
          aliases = frame.aliases
          iterators = iterators[..frame.iterators]
          pc = frame.return_to
          site = frame.site
          result = Empty
          produced = true
        }
        OpReadMain(offset) => {
          phase = 1
          let operands = arrays.get("ARGV") ?? empty_table()
          if ! prepared_input {
            input_count = integer(number(globals.get("ARGC") ?? Empty)?)?
            input_separator = record_separator(globals, mode)?
            input_ignore_case = fold_case(globals)
            prepared_input = invariant_setup
          }
          let got = advance_main(main, stdin_reader, operands, input_count, input_separator, input_ignore_case)?
          main = got.state
          stdin_reader = got.stdin
          if got.state.reader.lossy or got.stdin.lossy { lossy = true }
          if got.filename != null {
            globals["FILENAME"] = String(got.filename)
            globals["ARGIND"] = Numeric(got.argind.float())
            globals["FNR"] = Numeric(0.0)
          }
          for item in got.bindings {
            prepared_input = false
            prepared_split = false
            let equals = item.find("=") ?? 0
            let decoded = escaped(bytes.from_text(item.byte_slice(equals + 1)), 0, -1, mode != 2)?
            if holds_mapped_bytes(decoded.content) { lossy = true }
            for note in decoded.notes { warn_plain(note) }
            let variable = assigned_name(item.byte_slice(0, length: equals), mode)
            field_mode = field_mode_after(variable, input(decoded.content)?, field_mode)?
            if mode != 0 and ! warned_extension and extension_variable(variable) {
              warned_extension = true
              warn_plain(f"`{shown_name(variable)}' is a gawk extension")
            }
            globals[variable] = input(decoded.content)?
          }
          if got.record == null { pc += offset } else {
            globals["NR"] = Numeric(number(globals.get("NR") ?? Empty)? + 1.0)
            globals["FNR"] = Numeric(number(globals.get("FNR") ?? Empty)? + 1.0)
            globals["RT"] = String(got.terminator)
            pending = 6
            pending_value = String(got.record)
          }
        }
        OpNext => {
          if phase == 0 { Err(fatal_error("`next' cannot be called from a `BEGIN' rule"))? }
          if phase == 2 { Err(fatal_error("`next' cannot be called from an `END' rule"))? }
          frames = []
          sp = 0
          iterators = []
          slots = []
          aliases = []
          pc = linked.loop_at
        }
        OpNextFile => {
          if phase == 0 { Err(fatal_error("`nextfile' cannot be called from a `BEGIN' rule"))? }
          if phase == 2 { Err(fatal_error("`nextfile' cannot be called from an `END' rule"))? }
          if main.active {
            if main.reader.fd > 0 { unix.close_fd(main.reader.fd) }
            main.active = false
          }
          frames = []
          sp = 0
          iterators = []
          slots = []
          aliases = []
          pc = linked.loop_at
        }
        OpExit(has_value) => {
          if has_value {
            status = integer(number(stack[sp - 1])?)?
            sp -= 1
          }
          frames = []
          sp = 0
          iterators = []
          slots = []
          aliases = []
          break when phase == 2
          phase = 2
          pc = linked.end_at
        }
        OpPrint(count, redirect, has_destination, is_printf) => {
          var destination = ""
          if has_destination {
            destination = scalar_text(stack[sp - 1], plain_text(globals.get("CONVFMT") ?? Empty)?)?
            sp -= 1
          }
          let conversion = plain_text(globals.get("CONVFMT") ?? Empty)?
          var text = ""
          if is_printf {
            if count == 0 { Err(fatal_error("printf: no arguments"))? }
            text = printf(scalar_text(stack[sp - count], conversion)?, stack[sp - count + 1..sp], conversion)?
          } else {
            if count == 0 { text = record } else {
              let output_format = plain_text(globals.get("OFMT") ?? Empty)?
              let pieces = collect {
                for at in range(sp - count, sp) { yield scalar_text(stack[at], output_format)? }
              }
              text = pieces.join(plain_text(globals.get("OFS") ?? Empty)?)
            }
            text += plain_text(globals.get("ORS") ?? Empty)?
          }
          sp -= count
          if ! has_destination or (redirect != 3 and (destination == "/dev/stdout" or destination == "/dev/fd/1")) {
            out += text
            if interactive or out.byte_len() > 8192 {
              emit_stdout(out, lossy)
              out = ""
            }
          } else if redirect != 3 and (destination == "/dev/stderr" or destination == "/dev/fd/2") {
            write_all(2, output_bytes(text, lossy))
          } else {
            if destination.is_empty() { Err(fatal_error(f"expression for `{if redirect == 1 { ">" } else if redirect == 2 { ">>" } else { "|" }}' redirection has null string value"))? }
            # The first `>` or `>>` opens a file, and later ones of either kind write on.
            let key = f"{if redirect == 3 { "|" } else { ">" }}{destination}"
            if key not in writers {
              if redirect == 3 {
                # Output commands synchronize everything written so far first.
                let flushed = flush_writers(writers, lossy)?
                writers = flushed.writers
                if ! flushed.failure.is_empty() { Err(fatal_error(flushed.failure))? }
                emit_stdout(out, lossy)
                out = ""
                let started = open_command_writer(temporary, destination, environment_prefix(arrays))?
                writers[key] = started.writer
                temporary = started.temporary
              } else {
                match open_output(fp"{destination}", redirect == 2) {
                  Ok(fd) => { writers[key] = Writer(fd:, pending: "", job: null, name: destination, command: false) }
                  Err(failure) => { Err(fatal_error(f"cannot redirect to `{destination}': {reason_of(failure)}"))? }
                }
              }
            }
            writers[key].pending += text
            # Plain files are written out in blocks, as stdio does, so a full disk is reported at the print that overflows the buffer.
            if ! writers[key].command and writers[key].pending.byte_len() >= 4096 {
              let held = writers[key]
              writers[key].pending = ""
              match write_all(held.fd, output_bytes(held.pending, lossy)) {
                Ok(_) => {}
                Err(failure) => { Err(fatal_error(f"print to \"{destination}\" failed: {reason_of(failure)}"))? }
              }
            }
          }
        }
        OpGetlineMain(spot) => {
          let target = resolve_target(spot, stack, sp, globals, arrays, slots, aliases, fields, record)?
          sp -= target.used
          phase = if phase == 0 { 0 } else { phase }
          let operands = arrays.get("ARGV") ?? empty_table()
          let got = advance_main(main, stdin_reader, operands, integer(number(globals.get("ARGC") ?? Empty)?)?, record_separator(globals, mode)?, fold_case(globals))?
          main = got.state
          stdin_reader = got.stdin
          if got.state.reader.lossy or got.stdin.lossy { lossy = true }
          if got.filename != null {
            globals["FILENAME"] = String(got.filename)
            globals["ARGIND"] = Numeric(got.argind.float())
            globals["FNR"] = Numeric(0.0)
          }
          for item in got.bindings {
            prepared_input = false
            prepared_split = false
            let equals = item.find("=") ?? 0
            let decoded = escaped(bytes.from_text(item.byte_slice(equals + 1)), 0, -1, mode != 2)?
            if holds_mapped_bytes(decoded.content) { lossy = true }
            for note in decoded.notes { warn_plain(note) }
            let variable = assigned_name(item.byte_slice(0, length: equals), mode)
            field_mode = field_mode_after(variable, input(decoded.content)?, field_mode)?
            if mode != 0 and ! warned_extension and extension_variable(variable) {
              warned_extension = true
              warn_plain(f"`{shown_name(variable)}' is a gawk extension")
            }
            globals[variable] = input(decoded.content)?
          }
          if got.record == null { result = Numeric(0.0) } else {
            globals["NR"] = Numeric(number(globals.get("NR") ?? Empty)? + 1.0)
            globals["FNR"] = Numeric(number(globals.get("FNR") ?? Empty)? + 1.0)
            globals["RT"] = String(got.terminator)
            pending = if target.kind == 7 { 0 } else { target.kind }
            pending_name = target.name
            pending_slot = target.slot
            pending_key = target.key
            pending_value = if target.kind == 6 { String(got.record) } else { input(got.record)? }
            result = Numeric(1.0)
          }
          produced = true
        }
        OpGetlineFile(spot) => {
          let target = resolve_target(spot, stack, sp, globals, arrays, slots, aliases, fields, record)?
          sp -= target.used
          let input_name = scalar_text(stack[sp - 1], plain_text(globals.get("CONVFMT") ?? Empty)?)?
          sp -= 1
          if input_name.is_empty() { Err(fatal_error("expression for `<' redirection has null string value"))? }
          result = Numeric(-1.0)
          var reader = no_reader()
          var usable = true
          var uses_stdin = input_name == "-" or input_name == "/dev/stdin"
          if uses_stdin { reader = stdin_reader } else {
            let key = f"<{input_name}"
            if key not in readers {
              match open_file_reader(input_name, stdin_reader) {
                Ok(opened) => { readers[key] = opened }
                Err(failure) => {
                  usable = false
                  globals["ERRNO"] = String(reason_of(failure))
                }
              }
            }
            if usable { reader = readers.get(key) ?? no_reader() }
          }
          if usable {
            if let Ok(got) = read_record(reader, record_separator(globals, mode)?, fold_case(globals)) {
              if got.reader.lossy { lossy = true }
              if uses_stdin { stdin_reader = got.reader } else { readers[f"<{input_name}"] = got.reader }
              if got.record == null {
                result = Numeric(0.0)
              } else {
                globals["RT"] = String(got.terminator)
                pending = if target.kind == 7 { 0 } else { target.kind }
                pending_name = target.name
                pending_slot = target.slot
                pending_key = target.key
                pending_value = if target.kind == 6 { String(got.record) } else { input(got.record)? }
                result = Numeric(1.0)
              }
            } else {
              result = Numeric(-1.0)
            }
          }
          produced = true
        }
        OpGetlineCommand(spot) => {
          let target = resolve_target(spot, stack, sp, globals, arrays, slots, aliases, fields, record)?
          sp -= target.used
          let command = scalar_text(stack[sp - 1], plain_text(globals.get("CONVFMT") ?? Empty)?)?
          sp -= 1
          if command.is_empty() { Err(fatal_error("expression for `|' redirection has null string value"))? }
          let key = f"|{command}"
          if key not in readers {
            let started = open_command_reader(temporary, command, environment_prefix(arrays))?
            readers[key] = started.reader
            temporary = started.temporary
          }
          result = Numeric(-1.0)
          if let Ok(got) = read_record(readers.get(key) ?? no_reader(), record_separator(globals, mode)?, fold_case(globals)) {
            if got.reader.lossy { lossy = true }
            readers[key] = got.reader
            if got.record == null {
              result = Numeric(0.0)
            } else {
              globals["RT"] = String(got.terminator)
              pending = if target.kind == 7 { 0 } else { target.kind }
              pending_name = target.name
              pending_slot = target.slot
              pending_key = target.key
              pending_value = if target.kind == 6 { String(got.record) } else { input(got.record)? }
              result = Numeric(1.0)
            }
          } else {
            result = Numeric(-1.0)
          }

          produced = true
        }
        OpBuiltin(builtin_name, count) => {
          let base = sp - count
          let values = stack[base..sp]
          sp = base
          let conversion = plain_text(globals.get("CONVFMT") ?? Empty)?
          result = Empty
          if builtin_name == "length" {
            result = Numeric((if count == 0 { record } else { scalar_text(values[0], conversion)? }).count_chars().float())
          } else if builtin_name == "substr" {
            if count < 2 or count > 3 { Err(fatal_error("substr: wrong number of arguments"))? }
            let content = scalar_text(values[0], conversion)?
            let given = number(values[1])? |> truncate(_)
            let size = content.count_chars()
            let first = if is_nan(given) or given < 1.0 { 0 } else if given > size.float() { size } else { integer(given - 1.0)? }
            var length = size
            if count == 3 {
              let wanted = number(values[2])? |> truncate(_)
              length = if is_nan(wanted) or wanted < 0.0 { 0 } else if wanted > size.float() { size } else { integer(wanted)? }
            }
            let end = if first + length > size { size } else { first + length }
            # An AWK array can keep this substring after the input record is gone.
            result = String(if first == 0 and end == size { content } else { content[first..end].byte_slice(0) })
          } else if builtin_name == "index" {
            if count != 2 { Err(fatal_error("index: wrong number of arguments"))? }
            var content = scalar_text(values[0], conversion)?
            var wanted = scalar_text(values[1], conversion)?
            if fold_case(globals) { content = lower_text(content); wanted = lower_text(wanted) }
            let found = content.find(wanted)
            result = Numeric(if found == null { 0.0 } else { (content.byte_slice(0, length: found).count_chars() + 1).float() })
          } else if builtin_name == "tolower" or builtin_name == "toupper" {
            if count != 1 { Err(fatal_error(f"{builtin_name}: wrong number of arguments"))? }
            let text = scalar_text(values[0], conversion)?
            result = String(if builtin_name == "tolower" { lower_text(text) } else { upper_text(text) })
          } else if builtin_name == "sprintf" {
            if count == 0 { Err(fatal_error("sprintf: no arguments"))? }
            result = String(printf(scalar_text(values[0], conversion)?, values[1..], conversion)?)
          } else if builtin_name == "int" or builtin_name == "sqrt" or builtin_name == "exp" or builtin_name == "log" or builtin_name == "sin" or builtin_name == "cos" {
            if count != 1 { Err(fatal_error(f"{builtin_name}: wrong number of arguments"))? }
            let n = number(values[0])?
            var computed = 0.0
            if builtin_name == "int" { computed = truncate(n) } else if builtin_name == "sqrt" {
              if n < 0.0 { write_all(2, bytes.from_text(f"awk: {labels[site]}: {context_text(globals)}warning: sqrt: received negative argument {float_text(n, conversion)?}\n")) }
              computed = n.sqrt()
            } else if builtin_name == "log" {
              if n < 0.0 { write_all(2, bytes.from_text(f"awk: {labels[site]}: {context_text(globals)}warning: log: received negative argument {float_text(n, conversion)?}\n")) }
              computed = n.ln()
            } else if builtin_name == "exp" { computed = n.exp() } else if builtin_name == "sin" { computed = n.sin() } else { computed = n.cos() }
            result = Numeric(computed)
          } else if builtin_name == "atan2" {
            if count != 2 { Err(fatal_error("atan2: wrong number of arguments"))? }
            result = Numeric(number(values[0])?.atan2(number(values[1])?))
          } else if builtin_name == "rand" {
            var high = 0
            var low = 0
            rng.words[rng.front] = (rng.words[rng.front] + rng.words[rng.rear]) % 4294967296
            high = rng.words[rng.front] / 2 % 2147483648
            rng.front += 1
            if rng.front >= 63 { rng.front = 0; rng.rear += 1 } else { rng.rear += 1; if rng.rear >= 63 { rng.rear = 0 } }
            rng.words[rng.front] = (rng.words[rng.front] + rng.words[rng.rear]) % 4294967296
            low = rng.words[rng.front] / 2 % 2147483648
            rng.front += 1
            if rng.front >= 63 { rng.front = 0; rng.rear += 1 } else { rng.rear += 1; if rng.rear >= 63 { rng.rear = 0 } }
            var draw = 0.5 + (high.float() / 2147483648.0 + low.float()) / 2147483648.0
            draw = draw - 0.5
            if draw == 1.0 { draw = 0.0 }
            result = Numeric(draw)
          } else if builtin_name == "srand" {
            let previous = seed_value
            seed_value = if count == 0 { (time.now() / 1000).float() } else { number(values[0])? }
            rng = seed_generator(integer(truncate(seed_value))?)
            result = Numeric(previous)
          } else if builtin_name == "system" {
            if count != 1 { Err(fatal_error("system: wrong number of arguments"))? }
            let command = scalar_text(values[0], conversion)?
            let flushed = flush_writers(writers, lossy)?
            writers = flushed.writers
            if ! flushed.failure.is_empty() { Err(fatal_error(flushed.failure))? }
            emit_stdout(out, lossy)
            out = ""
            let finished = run.status sh -c ${environment_prefix(arrays) + command}
            result = Numeric(status_code(finished).float())
          } else if builtin_name == "close" {
            if count < 1 or count > 2 { Err(fatal_error("close: wrong number of arguments"))? }
            if count == 2 and scalar_text(values[1], conversion)?.lower() not in ["to", "from"] { Err(fatal_error("close: second argument must be `to' or `from'"))? }
            let closed = close_stream(readers, writers, scalar_text(values[0], conversion)?, lossy)?
            readers = closed.readers
            writers = closed.writers
            result = Numeric(closed.code.float())
          } else if builtin_name == "fflush" {
            if count > 1 { Err(fatal_error("fflush: wrong number of arguments"))? }
            let target = if count == 0 { "" } else { scalar_text(values[0], conversion)? }
            if target.is_empty() {
              let flushed = flush_writers(writers, lossy)?
              writers = flushed.writers
              if ! flushed.failure.is_empty() { Err(fatal_error(flushed.failure))? }
              emit_stdout(out, lossy)
              out = ""
              result = Numeric(0.0)
            } else {
              var found = false
              for key in [f">{target}", f"|{target}"] {
                if key in writers {
                  found = true
                  let held = writers[key]
                  if held.fd >= 0 and ! held.pending.is_empty() {
                    match write_all(held.fd, output_bytes(held.pending, lossy)) {
                      Ok(_) => { writers[key].pending = "" }
                      Err(failure) => { Err(fatal_error(f"fflush: cannot flush file `{target}': {reason_of(failure)}"))? }
                    }
                  }
                }
              }
              if target in ["/dev/stdout", "-"] {
                found = true
                emit_stdout(out, lossy)
                out = ""
              }
              if found { result = Numeric(0.0) } else {
                write_all(2, bytes.from_text(f"awk: {labels[site]}: {context_text(globals)}warning: fflush: `{target}' is not an open file, pipe or co-process\n"))
                result = Numeric(-1.0)
              }
            }
          } else if builtin_name == "and" or builtin_name == "or" or builtin_name == "xor" {
            if count < 2 { Err(fatal_error(f"{builtin_name}: called with less than two arguments"))? }
            let operands = collect {
              for at in range(count) { yield to_bit_operand(builtin_name, at + 1, number(values[at])?)? }
            }
            result = Numeric(bit_fold(builtin_name, operands))
          } else if builtin_name == "lshift" or builtin_name == "rshift" {
            if count != 2 { Err(fatal_error(f"{builtin_name}: wrong number of arguments"))? }
            let a = number(values[0])?
            let b = number(values[1])?
            if a < 0.0 or b < 0.0 { Err(fatal_error(f"{builtin_name}({a.format_number("f", 6)?}, {b.format_number("f", 6)?}): negative values are not allowed"))? }
            # Counts wrap at 64 and results at 2^64, as the machine shift does.
            let width = truncate(b) |> arith("%", _, 64.0)?
            let moved = if a >= 18446744073709551616.0 { 0.0 } else { truncate(a) }
            result = Numeric(if builtin_name == "lshift" { arith("%", moved * 2.0.pow(width), 18446744073709551616.0)? } else { truncate(moved / 2.0.pow(width)) })
          } else if builtin_name == "compl" {
            if count != 1 { Err(fatal_error("compl: wrong number of arguments"))? }
            let value = number(values[0])?
            if value < 0.0 { Err(fatal_error(f"compl({value.format_number("f", 6)?}): negative value is not allowed"))? }
            # GNU awk complements in 64 bits and keeps the low 53 bits above the
            # lowest set bit of the successor, so the width of the result varies.
            var whole = truncate(value)
            if whole >= 18446744073709551616.0 { whole = 0.0 }
            if whole >= 9007199254740992.0 {
              result = Numeric(9007199254740991.0 - arith("%", whole, 9007199254740992.0)?)
            } else {
              let successor = whole + 1.0
              var rest = integer(successor)?
              var zeros = 0
              while rest % 2 == 0 and zeros < 63 { rest = rest / 2; zeros += 1 }
              result = Numeric(2.0.pow((if 53 + zeros > 64 { 64 } else { 53 + zeros }).float()) - successor)
            }
          } else if builtin_name == "strtonum" {
            if count != 1 { Err(fatal_error("strtonum: wrong number of arguments"))? }
            result = Numeric(strtonum(scalar_text(values[0], conversion)?)?)
          } else if builtin_name == "typeof" {
            if count == 2 { Err(fatal_error("typeof: second argument is not an array"))? }
            result = String(type_name(values[0]))
          } else if builtin_name == "isarray" {
            result = Numeric(0.0)
          } else if builtin_name == "systime" {
            result = Numeric((time.now() / 1000).float())
          } else if builtin_name == "strftime" {
            var format = "%a %b %e %H:%M:%S %Z %Y"
            if count >= 1 { format = scalar_text(values[0], conversion)? }
            var stamp = time.now() / 1000
            if count >= 2 { stamp = integer(truncate(number(values[1])?))? }
            var utc = false
            if count >= 3 { utc = truth(values[2])? }
            result = String(time.format(stamp * 1000000000, format, utc)?)
          } else if builtin_name == "mktime" {
            result = Numeric(make_time(scalar_text(values[0], conversion)?, count == 2 and truth(values[1])?)?.float())
          } else if builtin_name == "gensub" {
            var target = record
            if count == 4 { target = scalar_text(values[3], conversion)? }
            let how_text = scalar_text(values[2], conversion)?
            if ! how_text.starts_with("g") and ! how_text.starts_with("G") and number(values[2])? < 1.0 {
              write_all(2, bytes.from_text(f"awk: {labels[site]}: {context_text(globals)}warning: gensub: third argument `{how_text}' treated as 1\n"))
            }
            result = String(gensub(globals, scalar_text(values[0], conversion)?, scalar_text(values[1], conversion)?, values[2], target)?)
          } else {
            Err(fatal_error(f"function `{shown_name(builtin_name)}' not defined"))?
          }
          produced = true
        }
        OpArrayBuiltin(builtin_name, spots, count) => {
          let conversion = plain_text(globals.get("CONVFMT") ?? Empty)?
          let ignore_case = fold_case(globals)
          result = Empty
          if builtin_name == "length" {
            var size = -1
            match spots[0] {
              SpotGlobal(variable) => {
                if variable in arrays {
                  if mode == 2 { Err(fatal_error("length: received array argument"))? }
                  size = arrays[variable].cells.len()
                } else {
                  # Measuring an untyped global makes it a scalar for good, as in GNU awk.
                  if ! (variable in globals) { globals[variable] = Empty }
                  result = Numeric((scalar_text(globals.get(variable) ?? Empty, conversion)?).count_chars().float())
                }
              }
              SpotLocal(slot, _) => {
                if aliases[slot] != "" and slots[slot] == Empty {
                  if aliases[slot] in arrays {
                    if mode == 2 { Err(fatal_error("length: received array argument"))? }
                    size = arrays[aliases[slot]].cells.len()
                  } else {
                    # Measuring an untyped parameter fixes the variable it was bound to as a scalar.
                    if ! (aliases[slot] in globals) { globals[aliases[slot]] = Empty }
                    size = 0
                  }
                } else { result = Numeric((scalar_text(slots[slot], conversion)?).count_chars().float()) }
              }
              else => {}
            }
            if size >= 0 { result = Numeric(size.float()) }
          } else if builtin_name == "typeof" or builtin_name == "isarray" {
            var kind = "untyped"
            var is_array = false
            match spots[0] {
              SpotGlobal(variable) => {
                if variable in arrays { kind = "array"; is_array = true } else if variable in globals { kind = type_name(globals.get(variable) ?? Empty) }
              }
              SpotLocal(slot, _) => {
                if aliases[slot] != "" and slots[slot] == Empty {
                  if aliases[slot] in arrays { kind = "array"; is_array = true }
                } else { kind = type_name(slots[slot]) }
              }
              else => {
                let target = resolve_target(spots[0], stack, sp, globals, arrays, slots, aliases, fields, record)?
                sp -= target.used
                let present = target.name in arrays and target.key in arrays[target.name].cells
                if target.kind == 4 or target.kind == 6 {
                  kind = if target.kind == 4 and target.slot > fields.len() and target.slot > 0 { "unassigned" } else { type_name(target.current) }
                } else {
                  # A subscripted element nobody assigned has no type yet.
                  kind = if present and target.current != Empty { type_name(target.current) } else { "untyped" }
                }
              }
            }
            result = if builtin_name == "isarray" { Numeric(if is_array { 1.0 } else { 0.0 }) } else { String(kind) }
          } else if builtin_name == "sub" or builtin_name == "gsub" {
            var target = resolve_target(spots[0], stack, sp, globals, arrays, slots, aliases, fields, record)?
            sp -= target.used
            var current = target.current
            match spots[0] {
              SpotNone => { current = stack[sp - 1]; sp -= 1 }
              else => {}
            }
            let replacement = scalar_text(stack[sp - 1], conversion)?
            let pattern = scalar_text(stack[sp - 2], conversion)?
            sp -= 2
            let content = scalar_text(current, conversion)?
            var rebuilt = ""
            var copied = 0
            var changes = 0
            var previous_end = -1
            for hit in dynamic_matches(pattern, content, ignore_case)? {
              continue when hit.start == hit.end and previous_end == hit.start
              rebuilt += content.byte_slice(copied, length: hit.start - copied) + substitute(replacement, content.byte_slice(hit.start, length: hit.end - hit.start))
              copied = hit.end
              previous_end = hit.end
              changes += 1
              break when builtin_name == "sub"
            }
            rebuilt += content.byte_slice(copied)
            if changes > 0 and target.kind != 7 {
              pending = target.kind
              pending_name = target.name
              pending_slot = target.slot
              pending_key = target.key
              pending_value = String(rebuilt)
            }
            result = Numeric(changes.float())
          } else if builtin_name == "split" or builtin_name == "split_regex" {
            let base = sp - (if count >= 3 { 2 } else { 1 })
            let content = scalar_text(stack[base], conversion)?
            var separator = plain_text(globals.get("FS") ?? Empty)?
            if count >= 3 { separator = scalar_text(stack[base + 1], conversion)? }
            sp = base
            let regex_mode = builtin_name == "split_regex"
            var array = ""
            if let Ok(named) = array_of(spots[0], slots, aliases, globals) {
              array = named
            } else {
              Err(fatal_error("split: second argument is not an array"))?
            }

            if count == 4 {
              let seps_array = array_of(spots[1], slots, aliases, globals)?
              let parts = split_with_separators(content, separator, regex_mode, ignore_case)?
              var cells: Map[Cell] = {}
              for at in range(parts.fields.len()) { cells = cells.set(f"{at + 1}", Cell(input(parts.fields[at])?, at)) }
              arrays[array] = grown_table(cells, "1")
              var separator_cells: Map[Cell] = {}
              for at in range(parts.separators.len()) { separator_cells = separator_cells.set(f"{at + 1}", Cell(String(parts.separators[at]), at)) }
              arrays[seps_array] = grown_table(separator_cells, "1")
              result = Numeric(parts.fields.len().float())
            } else {
              let pieces = split_fields(content, separator, regex_mode, ignore_case)?
              var cells: Map[Cell] = {}
              for at in range(pieces.len()) { cells = cells.set(f"{at + 1}", Cell(input(pieces[at])?, at)) }
              arrays[array] = grown_table(cells, "1")
              result = Numeric(pieces.len().float())
            }
          } else if builtin_name == "match" {
            let pattern = scalar_text(stack[sp - 1], conversion)?
            let content = scalar_text(stack[sp - 2], conversion)?
            sp -= 2
            let hits = dynamic_matches(pattern, content, ignore_case)?
            let first = if hits.is_empty() { Match(start: 0, end: 0) } else { hits[0] }
            let start = if hits.is_empty() { 0 } else { content.byte_slice(0, length: first.start).count_chars() + 1 }
            let length = if hits.is_empty() { -1 } else { content.byte_slice(first.start, length: first.end - first.start).count_chars() }
            globals["RSTART"] = Numeric(start.float())
            globals["RLENGTH"] = Numeric(length.float())
            if count == 3 {
              let array = array_of(spots[0], slots, aliases, globals)?
              var cells: Map[Cell] = {}
              if ! hits.is_empty() {
                let caps = rx_captures(pattern, content, ignore_case)?
                let separator = plain_text(globals.get("SUBSEP") ?? Empty)?
                var number_of = 0
                for at in range(caps.len()) {
                  continue when caps[at] == null
                  let span = caps[at] ?? Match(start: 0, end: 0)
                  let text = content.byte_slice(span.start, length: span.end - span.start)
                  let from = content.byte_slice(0, length: span.start).count_chars() + 1
                  cells = cells.set(f"{at}", Cell(input(text)?, number_of))
                  cells = cells.set(f"{at}{separator}start", Cell(Numeric(from.float()), number_of + 1))
                  cells = cells.set(f"{at}{separator}length", Cell(Numeric(text.count_chars().float()), number_of + 2))
                  number_of += 3
                }
              }
              arrays[array] = grown_table(cells, "0")
            }
            result = Numeric(start.float())
          } else if builtin_name == "asort" or builtin_name == "asorti" {
            var how = if builtin_name == "asorti" { "@ind_str_asc" } else { "@val_type_asc" }
            if count == 3 {
              how = scalar_text(stack[sp - 1], conversion)?
              sp -= 1
            }
            var source = ""
            if let Ok(found) = array_of(spots[0], slots, aliases, globals) {
              source = found
            } else {
              Err(fatal_error(f"{builtin_name}: first argument is not an array"))?
            }

            var destination = source
            if spots.len() >= 2 {
              if let Ok(found) = array_of(spots[1], slots, aliases, globals) {
                destination = found
              } else {
                Err(fatal_error(f"{builtin_name}: second argument is not an array"))?
              }
            }
            let items: List[SortItem] = collect {
              if source in arrays {
                for subscript in arrays[source].cells.keys() {
                  let held = (arrays[source].cells.get(subscript) ?? no_cell()).value
                  let shown = if builtin_name == "asorti" { input(subscript)? } else { held }
                  yield sort_item(shown, subscript, how)?
                }
              }
            }
            let ordered = merge_sort(items, how.ends_with("_desc"))
            var cells: Map[Cell] = {}
            for at in range(ordered.len()) { cells = cells.set(f"{at + 1}", Cell(if builtin_name == "asorti" { String(ordered[at].text) } else { ordered[at].value }, at)) }
            arrays[destination] = grown_table(cells, "1")
            result = Numeric(ordered.len().float())
          } else if builtin_name == "patsplit" {
            let base = sp - (if count >= 3 { 2 } else { 1 })
            let content = scalar_text(stack[base], conversion)?
            var pattern = plain_text(globals.get("FPAT") ?? Empty)?
            if count >= 3 {
              pattern = scalar_text(stack[base + 1], conversion)?
              if pattern.is_empty() { Err(fatal_error("patsplit: third argument must be non-null"))? }
            }
            sp = base
            if pattern.is_empty() { pattern = "[^[:space:]]+" }
            let array = array_of(spots[0], slots, aliases, globals)?
            var cells: Map[Cell] = {}
            var separator_cells: Map[Cell] = {}
            var matched = 0
            var cursor = 0
            var previous_end = -1
            for hit in dynamic_matches(pattern, if content.is_empty() { "" } else { content }, ignore_case)? {
              break when content.is_empty()
              continue when hit.end == hit.start and previous_end == hit.start
              previous_end = hit.end
              matched += 1
              separator_cells = separator_cells.set(f"{matched - 1}", Cell(String(content.byte_slice(cursor, length: hit.start - cursor)), matched))
              cells = cells.set(f"{matched}", Cell(input(content.byte_slice(hit.start, length: hit.end - hit.start))?, matched))
              cursor = hit.end
            }
            separator_cells = separator_cells.set(f"{matched}", Cell(String(content.byte_slice(cursor)), matched + 1))
            arrays[array] = grown_table(cells, "1")
            if count == 4 {
              let seps_array = array_of(spots[1], slots, aliases, globals)?
              arrays[seps_array] = grown_table(separator_cells, "0")
            }
            result = Numeric(matched.float())
          } else {
            Err(fatal_error(f"function `{shown_name(builtin_name)}' not defined"))?
          }
          produced = true
        }
        else => { Err(fatal_error("unimplemented operation"))? }
      }
      if produced {
        stack[sp] = result
        sp += 1
      }
      if pending != 0 {
        if pending == 1 {
          if pending_name in arrays { Err(fatal_error(f"attempt to use array `{pending_name}' in a scalar context"))? }
          field_mode = field_mode_after(pending_name, pending_value, field_mode)?
          if mode != 0 and ! warned_extension and extension_variable(pending_name) {
            warned_extension = true
            write_all(2, bytes.from_text(f"awk: {labels[site]}: {context_text(globals)}warning: `{shown_name(pending_name)}' is a gawk extension\n"))
          }
          globals[pending_name] = pending_value
        } else if pending == 3 {
          if aliases[pending_slot] != "" and aliases[pending_slot] in arrays {
            Err(fatal_error(f"attempt to use array `{pending_name} (from {aliases[pending_slot]})' in a scalar context"))?
          }
          slots[pending_slot] = pending_value
        } else if pending == 5 {
          if pending_name not in arrays { arrays[pending_name] = empty_table() }
          let cell = arrays[pending_name].cells.get(pending_key) ?? no_cell()
          if cell.seq >= 0 { arrays[pending_name].cells[pending_key].value = pending_value } else {
            if arrays[pending_name].cells.is_empty() {
              arrays[pending_name].kind = subscript_kind(pending_key)
              arrays[pending_name].size = 0
              arrays[pending_name].growths = []
            }
            if arrays[pending_name].kind != 1 {
              if arrays[pending_name].size == 0 { arrays[pending_name].size = 13 }
              if (arrays[pending_name].cells.len() + 1) / arrays[pending_name].size > 10 {
                arrays[pending_name].size = next_table_size(arrays[pending_name].size)
                arrays[pending_name].growths += [arrays[pending_name].next]
              }
            }
            arrays[pending_name].cells[pending_key] = Cell(pending_value, arrays[pending_name].next)
            arrays[pending_name].next += 1
          }
        } else if pending == 2 {
          let count = number(pending_value)? |> integer(_)?
          if count < 0 { Err(fatal_error("NF set to negative value"))? }
          if count > MAX_FIELD_INDEX { Err(fatal_error(f"NF set to too large a value {count}"))? }
          if count < fields.len() { fields = fields[..count] } else { while fields.len() < count { fields += [EMPTY_FIELD] } }
          record = joined_fields(fields, plain_text(globals.get("OFS") ?? Empty)?, plain_text(globals.get("CONVFMT") ?? Empty)?)?
          globals["NF"] = Numeric(count.float())
        } else if pending == 6 or (pending == 4 and pending_slot == 0) {
          record = scalar_text(pending_value, plain_text(globals.get("CONVFMT") ?? Empty)?)?
          if field_mode == 0 and ! prepared_split {
            split_separator = field_separator(globals)?
            split_ignore_case = fold_case(globals)
            prepared_split = invariant_setup
          }
          fields = record_fields(record, globals, field_mode, split_separator, ignore_case: split_ignore_case)?
          globals["NF"] = Numeric(fields.len().float())
        } else if pending == 4 {
          if pending_slot < 0 or pending_slot > MAX_FIELD_INDEX { Err(fatal_error(f"attempt to access field {pending_slot}"))? }
          while fields.len() < pending_slot { fields += [EMPTY_FIELD] }
          fields[pending_slot - 1] = pending_value
          record = joined_fields(fields, plain_text(globals.get("OFS") ?? Empty)?, plain_text(globals.get("CONVFMT") ?? Empty)?)?
          globals["NF"] = Numeric(fields.len().float())
        }
      }
    }
    close_all(readers, writers, lossy)
    emit_stdout(out, lossy)
    out = ""
    (status % 256 + 256) % 256
  }
  match outcome {
    Ok(value) => Ok(value)
    Err(AwkError.Plain {message}) => Err(AwkError.Plain(message:, pending: out))
    # Before any statement has run there is no source position to name.
    Err(failure) => if located { Err(placed(labels, site, globals, out, failure)) } else { Err(AwkError.Plain(message: failure.message, pending: out)) }
  }
}


## Parse and execute a program; the pieces are the command-line text or -f files
## in order, and variable items (name=value, escapes undecoded) are applied
## before BEGIN. Returns the exit status.
export proc execute(pieces: List[Piece], arguments: List[Str], variables: List[Str] = [], sandbox = false, mode = 0) -> Result[Int, Error] {
  let program = parse(pieces, sandbox, mode)?
  for item in variables {
    let equals = item.find("=") ?? 0
    let variable_name = item.byte_slice(0, length: equals)
    if variable_name in program.functions {
      let function = program.functions.get(variable_name) ?? Function([], 0, "cmd. line:1")
      return Err(AwkError.Syntax(f"{function.site}: error: function name `{variable_name}' previously defined"))
    }
  }
  for note in program.notes { write_all(2, bytes.from_text(f"awk: {note}\n")) }
  let linked = link(program)?
  run_machine(program, linked, arguments, variables, unix.isatty(1), mode)
}
