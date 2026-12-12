/-! Generated from `src/syntax/token.rs` and `src/syntax/grammar.rs`.
Do not edit: change the Rust definition and run the ignored test
`syntax::grammar::lean::tests::write_lean_grammar_modules`. -/

namespace Xsh.Syntax.Grammar

/-- The lexer's token kinds (`TokenTag`). -/
inductive TokenTag where
  | ident
  | procIdent
  | keyword
  | int
  | float
  | duration
  | string
  | pathString
  | globString
  | envString
  | fmtString
  | pathFmtString
  | bytes
  | regex
  | comment
  | newline
  | lParen
  | rParen
  | lBrace
  | rBrace
  | lBracket
  | rBracket
  | comma
  | colon
  | semicolon
  | dot
  | at
  | question
  | questionQuestion
  | lastStatus
  | dollarLBrace
  | dollarIdent
  | arrow
  | fatArrow
  | equals
  | eqEq
  | bang
  | bangEq
  | lt
  | le
  | gt
  | ge
  | plus
  | minus
  | star
  | slash
  | percent
  | pipe
  | pipeGt
  | amp
  | gtGt
  | errorGt
  | errorGtGt
  | eof
  deriving DecidableEq, Repr, Inhabited

def TokenTag.all : List TokenTag :=
  [.ident, .procIdent, .keyword, .int, .float, .duration, .string, .pathString, .globString, .envString, .fmtString, .pathFmtString, .bytes, .regex, .comment, .newline, .lParen, .rParen, .lBrace, .rBrace, .lBracket, .rBracket, .comma, .colon, .semicolon, .dot, .at, .question, .questionQuestion, .lastStatus, .dollarLBrace, .dollarIdent, .arrow, .fatArrow, .equals, .eqEq, .bang, .bangEq, .lt, .le, .gt, .ge, .plus, .minus, .star, .slash, .percent, .pipe, .pipeGt, .amp, .gtGt, .errorGt, .errorGtGt, .eof]

/-- The fixed spelling of a punctuation token. -/
def TokenTag.fixedText? : TokenTag → Option String
  | .lParen => some "("
  | .rParen => some ")"
  | .lBrace => some "{"
  | .rBrace => some "}"
  | .lBracket => some "["
  | .rBracket => some "]"
  | .comma => some ","
  | .colon => some ":"
  | .semicolon => some ";"
  | .dot => some "."
  | .at => some "@"
  | .question => some "?"
  | .questionQuestion => some "??"
  | .lastStatus => some "$?"
  | .dollarLBrace => some "${"
  | .arrow => some "->"
  | .fatArrow => some "=>"
  | .equals => some "="
  | .eqEq => some "=="
  | .bang => some "!"
  | .bangEq => some "!="
  | .lt => some "<"
  | .le => some "<="
  | .gt => some ">"
  | .ge => some ">="
  | .plus => some "+"
  | .minus => some "-"
  | .star => some "*"
  | .slash => some "/"
  | .percent => some "%"
  | .pipe => some "|"
  | .pipeGt => some "|>"
  | .amp => some "&"
  | .gtGt => some ">>"
  | .errorGt => some "E>"
  | .errorGtGt => some "E>>"
  | .eof => some ""
  | _ => none

/-- The reserved words (`Keyword`). -/
inductive Keyword where
  | «and»
  | «assert»
  | «atomically»
  | «backoff»
  | «break»
  | «continue»
  | «defer»
  | «else»
  | «enum»
  | «errdefer»
  | «every»
  | «export»
  | «false»
  | «for»
  | «guard»
  | «if»
  | «in»
  | «let»
  | «const»
  | «loop»
  | «match»
  | «not»
  | «null»
  | «or»
  | «proc»
  | «pure»
  | «retry»
  | «try»
  | «return»
  | «run»
  | «spawn»
  | «stream»
  | «true»
  | «type»
  | «unless»
  | «until»
  | «use»
  | «var»
  | «wait»
  | «when»
  | «while»
  | «with»
  | «within»
  | «yield»
  deriving DecidableEq, Repr, Inhabited

def Keyword.all : List Keyword :=
  [.«and», .«assert», .«atomically», .«backoff», .«break», .«continue», .«defer», .«else», .«enum», .«errdefer», .«every», .«export», .«false», .«for», .«guard», .«if», .«in», .«let», .«const», .«loop», .«match», .«not», .«null», .«or», .«proc», .«pure», .«retry», .«try», .«return», .«run», .«spawn», .«stream», .«true», .«type», .«unless», .«until», .«use», .«var», .«wait», .«when», .«while», .«with», .«within», .«yield»]

def Keyword.spelling : Keyword → String
  | .«and» => "and"
  | .«assert» => "assert"
  | .«atomically» => "atomically"
  | .«backoff» => "backoff"
  | .«break» => "break"
  | .«continue» => "continue"
  | .«defer» => "defer"
  | .«else» => "else"
  | .«enum» => "enum"
  | .«errdefer» => "errdefer"
  | .«every» => "every"
  | .«export» => "export"
  | .«false» => "false"
  | .«for» => "for"
  | .«guard» => "guard"
  | .«if» => "if"
  | .«in» => "in"
  | .«let» => "let"
  | .«const» => "const"
  | .«loop» => "loop"
  | .«match» => "match"
  | .«not» => "not"
  | .«null» => "null"
  | .«or» => "or"
  | .«proc» => "proc"
  | .«pure» => "pure"
  | .«retry» => "retry"
  | .«try» => "try"
  | .«return» => "return"
  | .«run» => "run"
  | .«spawn» => "spawn"
  | .«stream» => "stream"
  | .«true» => "true"
  | .«type» => "type"
  | .«unless» => "unless"
  | .«until» => "until"
  | .«use» => "use"
  | .«var» => "var"
  | .«wait» => "wait"
  | .«when» => "when"
  | .«while» => "while"
  | .«with» => "with"
  | .«within» => "within"
  | .«yield» => "yield"

/-- Core command names (`CoreCommand`). -/
def coreCommandNames : List String :=
  ["print", "eprint"]

end Xsh.Syntax.Grammar
