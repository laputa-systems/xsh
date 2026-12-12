/-! Generated from `src/syntax/token.rs` and `src/syntax/node.rs`.
Do not edit: change the Rust definition and run the ignored test
`syntax::grammar::lean::tests::write_lean_token_module`. -/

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

/-- The Rust variant of a token kind. -/
def TokenTag.rustName : TokenTag → String
  | .ident => "Ident"
  | .procIdent => "ProcIdent"
  | .keyword => "Keyword"
  | .int => "Int"
  | .float => "Float"
  | .duration => "Duration"
  | .string => "String"
  | .pathString => "PathString"
  | .globString => "GlobString"
  | .envString => "EnvString"
  | .fmtString => "FmtString"
  | .pathFmtString => "PathFmtString"
  | .bytes => "Bytes"
  | .regex => "Regex"
  | .comment => "Comment"
  | .newline => "Newline"
  | .lParen => "LParen"
  | .rParen => "RParen"
  | .lBrace => "LBrace"
  | .rBrace => "RBrace"
  | .lBracket => "LBracket"
  | .rBracket => "RBracket"
  | .comma => "Comma"
  | .colon => "Colon"
  | .semicolon => "Semicolon"
  | .dot => "Dot"
  | .at => "At"
  | .question => "Question"
  | .questionQuestion => "QuestionQuestion"
  | .lastStatus => "LastStatus"
  | .dollarLBrace => "DollarLBrace"
  | .dollarIdent => "DollarIdent"
  | .arrow => "Arrow"
  | .fatArrow => "FatArrow"
  | .equals => "Equals"
  | .eqEq => "EqEq"
  | .bang => "Bang"
  | .bangEq => "BangEq"
  | .lt => "Lt"
  | .le => "Le"
  | .gt => "Gt"
  | .ge => "Ge"
  | .plus => "Plus"
  | .minus => "Minus"
  | .star => "Star"
  | .slash => "Slash"
  | .percent => "Percent"
  | .pipe => "Pipe"
  | .pipeGt => "PipeGt"
  | .amp => "Amp"
  | .gtGt => "GtGt"
  | .errorGt => "ErrorGt"
  | .errorGtGt => "ErrorGtGt"
  | .eof => "Eof"

/-- The Rust variant of a reserved word. -/
def Keyword.rustName : Keyword → String
  | .«and» => "And"
  | .«assert» => "Assert"
  | .«atomically» => "Atomically"
  | .«backoff» => "Backoff"
  | .«break» => "Break"
  | .«continue» => "Continue"
  | .«defer» => "Defer"
  | .«else» => "Else"
  | .«enum» => "Enum"
  | .«errdefer» => "Errdefer"
  | .«every» => "Every"
  | .«export» => "Export"
  | .«false» => "False"
  | .«for» => "For"
  | .«guard» => "Guard"
  | .«if» => "If"
  | .«in» => "In"
  | .«let» => "Let"
  | .«const» => "Const"
  | .«loop» => "Loop"
  | .«match» => "Match"
  | .«not» => "Not"
  | .«null» => "Null"
  | .«or» => "Or"
  | .«proc» => "Proc"
  | .«pure» => "Pure"
  | .«retry» => "Retry"
  | .«try» => "Try"
  | .«return» => "Return"
  | .«run» => "Run"
  | .«spawn» => "Spawn"
  | .«stream» => "Stream"
  | .«true» => "True"
  | .«type» => "Type"
  | .«unless» => "Unless"
  | .«until» => "Until"
  | .«use» => "Use"
  | .«var» => "Var"
  | .«wait» => "Wait"
  | .«when» => "When"
  | .«while» => "While"
  | .«with» => "With"
  | .«within» => "Within"
  | .«yield» => "Yield"

/-- Core command names (`CoreCommand`). -/
def coreCommandNames : List String :=
  ["print", "eprint"]

end Xsh.Syntax.Grammar
