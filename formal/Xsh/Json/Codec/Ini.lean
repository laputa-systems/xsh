/-!
SPEC 14, INI: `ini.decode` and `codec.decode("ini", ...)`.

An INI document decodes to a map of strings: global keys first, then
sections, each a map of strings. Line by line (`step`), with lines ending at
a line feed and surrounding whitespace (a carriage return included) trimmed:

* An empty line is skipped, and a line whose text starts with `;` or `#` is
  a comment.
* `[name]` opens a section. The name is the text between the brackets as it
  is, case and spaces kept (`[a.b]` is one section named `a.b`); a comment
  may follow. A repeated section reopens the same section, so its keys must
  not repeat. A section may not share its name with a global key.
* A line indented under a key continues that key's value: its text, without
  an inline comment, is added on a new line, after one empty line for every
  empty line skipped before it. An indented line with no key before it in its
  section is an ordinary line.
* Any other line is `key = value`, split at the first `=`. The key is trimmed
  and must not be empty; a repeated key fails with
  `CodecError.DuplicateKey`. A line with no `=` or an empty key fails with
  `CodecError.Syntax`.
* A value is trimmed. A value wholly inside `"..."` or `'...'` (a comment may
  follow) is the text between the quotes. Otherwise an inline comment, a `;`
  or `#` after whitespace, ends it; `a;b` keeps its `;`.

Every value is a string; `codec.decode_as` types them (`Lexical`). Encoding
writes strings only: any other field fails with `CodecError.UnsupportedValue`.
-/

namespace Xsh.Json.Codec.Ini

/-- Keys, section names and values, as characters. -/
abbrev Text := List Char

/-- The decoded document. -/
structure Document where
  globals : List (Text × Text) := []
  sections : List (Text × List (Text × Text)) := []
  deriving DecidableEq, Repr

inductive Failure where
  | syntax (line : Nat)
  | duplicateKey
  deriving DecidableEq, Repr

/-- The decoding state between lines. -/
structure State where
  document : Document := {}
  /-- The open section, if any. -/
  openSection : Option Text := none
  /-- The key the next indented line continues, if any. -/
  continuing : Option Text := none
  /-- Empty lines skipped since that key's last line. -/
  blanks : Nat := 0

def isSpace (char : Char) : Bool := char = ' ' ∨ char = '\t' ∨ char = '\r'

def trim (chars : List Char) : List Char :=
  ((chars.dropWhile isSpace).reverse.dropWhile isSpace).reverse

def isComment (chars : List Char) : Bool :=
  match chars with
  | ';' :: _ | '#' :: _ => true
  | _ => false

/-- Text before an inline comment, scanned left to right. -/
def stripComment : List Char → List Char
  | [] => []
  | space :: rest =>
      match rest with
      | marker :: _ =>
          if isSpace space ∧ (marker = ';' ∨ marker = '#') then [] else space :: stripComment rest
      | [] => [space]

/-- What may follow a closing quote: nothing, or whitespace and a comment. -/
def blankOrComment (rest : List Char) : Bool :=
  (trim rest).isEmpty || (match rest with
    | first :: _ => isSpace first && isComment (trim rest)
    | [] => true)

/-- A value as decoded from the text after `=`. -/
def valueText (raw : List Char) : Text :=
  let text := trim raw
  let quotedInner : Option (List Char) := match text with
    | quote :: rest =>
        if quote = '"' ∨ quote = '\'' then
          let inner := rest.takeWhile (· ≠ quote)
          let after := rest.dropWhile (· ≠ quote)
          match after with
          | _ :: tail => if blankOrComment tail then some inner else none
          | [] => none
        else none
    | [] => none
  match quotedInner with
  | some inner => inner
  | none => trim (stripComment text)

def insertKey (key value : Text) (table : List (Text × Text)) :
    Except Failure (List (Text × Text)) :=
  if (table.lookup key).isSome then .error .duplicateKey else .ok (table ++ [(key, value)])

/-- Add a line to a key's value. -/
def appendTo (key more : Text) : List (Text × Text) → List (Text × Text)
  | [] => []
  | (name, value) :: rest =>
      if name = key then (name, value ++ more) :: rest else (name, value) :: appendTo key more rest

def updateSection (name : Text) (change : List (Text × Text) → List (Text × Text)) :
    List (Text × List (Text × Text)) → List (Text × List (Text × Text))
  | [] => []
  | (title, table) :: rest =>
      if title = name then (title, change table) :: rest
      else (title, table) :: updateSection name change rest

/-- One line, numbered from 1. -/
def step (state : State) (number : Nat) (line : List Char) : Except Failure State :=
  let text := trim line
  let indented := match line with
    | first :: _ => isSpace first
    | [] => false
  if text = [] then
    .ok { state with blanks := if state.continuing.isSome then state.blanks + 1 else 0 }
  else if isComment text then .ok state
  else match state.continuing, indented with
  | some key, true =>
      let more := List.replicate (state.blanks + 1) '\n' ++ trim (stripComment text)
      let globals := match state.openSection with
        | none => appendTo key more state.document.globals
        | some _ => state.document.globals
      let sections := match state.openSection with
        | none => state.document.sections
        | some name => updateSection name (appendTo key more) state.document.sections
      let document : Document := { globals := globals, sections := sections }
      .ok { state with document := document, blanks := 0 }
  | _, _ =>
      match text with
      | '[' :: rest =>
          let name := rest.takeWhile (· ≠ ']')
          match rest.dropWhile (· ≠ ']') with
          | _ :: after =>
              if !blankOrComment after then .error (.syntax number)
              else
                if (state.document.globals.lookup name).isSome then .error .duplicateKey
                else
                  let sections := if (state.document.sections.lookup name).isSome
                    then state.document.sections
                    else state.document.sections ++ [(name, [])]
                  .ok { document := { state.document with sections := sections }, openSection := some name,
                        continuing := none, blanks := 0 }
          | [] => .error (.syntax number)
      | _ =>
          let key := trim (text.takeWhile (· ≠ '='))
          match text.dropWhile (· ≠ '=') with
          | [] => .error (.syntax number)
          | _ :: raw =>
              if key = [] then .error (.syntax number)
              else
                let value := valueText raw
                let inserted : Except Failure Document := match state.openSection with
                  | none => do
                    let globals ← insertKey key value state.document.globals
                    pure { state.document with globals := globals }
                  | some name => do
                    let table ← insertKey key value ((state.document.sections.lookup name).getD [])
                    pure { state.document with
                      sections := updateSection name (fun _ => table) state.document.sections }
                match inserted with
                | .ok document => .ok { state with document := document, continuing := some key, blanks := 0 }
                | .error failure => .error failure

def run : State → Nat → List (List Char) → Except Failure Document
  | state, _, [] => .ok state.document
  | state, number, line :: rest => do
      let next ← step state number line
      run next (number + 1) rest

/-- `ini.decode(text)`. -/
def decode (text : String) : Except Failure Document := run {} 1 (text.toList.splitOn '\n')

/-! Facts -/

theorem inline_comment_needs_whitespace :
    valueText "x;c".toList = "x;c".toList ∧ valueText "x ;c".toList = "x".toList ∧ valueText "x\t#c".toList = "x".toList := by decide +kernel

theorem whole_quotes_are_removed :
    valueText "\"q ;r\"".toList = "q ;r".toList ∧ valueText "'p' ;z".toList = "p".toList := by decide +kernel

theorem partial_quotes_stay :
    valueText "\"x\" y".toList = "\"x\" y".toList ∧ valueText "'x\"".toList = "'x\"".toList := by decide +kernel

theorem line_without_equals_is_syntax : decode "a\n" = .error (.syntax 1) := by rfl

theorem empty_key_is_syntax : decode "=1\n" = .error (.syntax 1) := by rfl

theorem repeated_section_key_is_a_duplicate : decode "[s]\nk=1\n[s]\nk=2\n" = .error .duplicateKey := by rfl

theorem disjoint_sections_merge :
    (decode "[s]\nk=1\n[s]\nj=2\n").toOption = some { sections := [("s".toList, [("k".toList, "1".toList), ("j".toList, "2".toList)])] } := by decide +kernel

theorem continuation_joins_lines :
    (decode "a=1\n  more\n").toOption = some { globals := [("a".toList, "1\nmore".toList)] } := by decide +kernel

theorem section_names_keep_spaces_and_dots :
    (decode "[ a.b ]\nk=v\n").toOption = some { sections := [(" a.b ".toList, [("k".toList, "v".toList)])] } := by decide +kernel

end Xsh.Json.Codec.Ini
