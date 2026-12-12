/-!
# Diagnostic positions and source excerpts

This module defines where a diagnostic points and what its human rendering
shows. A span is a byte range of a source file. `location` turns a byte offset
into a one-based line and column, with the column counted in Unicode scalar
values. `excerpt` is the window of one source line that a label shows, and
`renderDiagnostic` is the whole human rendering of a diagnostic without color.

These definitions are the rule. The Rust renderer (`DiagnosticRenderer` and
`MachineSpan` in `src/diagnostic.rs`, and `SourceFile::location` and
`SourceFile::line_text` in `src/source.rs`) implements them by hand. Two checks
keep the two in step:

- The diagnostic corpus (`formal/scripts/DiagnosticCorpus.lean`) records what
  the Rust renderer prints, with and without color, and the machine spans for
  the lexer, parser and documentation diagnostics of every `.xsh` file of the
  repository, of mutated copies of them and of edge cases, and for spans drawn
  systematically from the tokens and lines of every repository file, and fails
  when `renderDiagnostic` or `machineSpan` gives something else, or when the
  colored output, with its escape sequences removed, differs from the plain
  output.
- `renderRustDigest` records the BLAKE3 digest of that Rust text. The Cargo
  test `lean_diagnostic_render_names_the_current_rust_renderer` fails when the
  text changes, so CI, which has no Lean, makes a change to the Rust revisit
  this module and rerun the corpus.

Colored output only adds terminal escape sequences around the same text, so it
shows the same window; the corpus checks that. Diagnostic messages, the
`file:line:column` location, machine spans and fix spans are never clipped.

`excerpt_source_fits` and `excerpt_marker_fits` prove that the excerpt line and
the marker line each take at most `excerptWidth` (160) scalar values,
counting the two-space indentation and the clipping ellipses, and
`excerpt_shows_label` proves that the window holds the first column of a label
that starts on the line, with the marker under it.
-/

namespace Xsh.Syntax.Diagnostic

/-- The BLAKE3 digest of the Rust text that implements this module. -/
def renderRustDigest : String :=
  "be655e93daf020dd46b064b7a48866b8abdfe4db9818cb74869ac34a945557eb"

/-! ## Lines and columns -/

/-- A UTF-8 continuation byte, which does not start a Unicode scalar value. -/
def isContinuation (b : UInt8) : Bool := 0x80 ≤ b && b < 0xC0

/-- Whether a span may start or end at `i`: the end of the source, or a byte
that starts a scalar value (`str::is_char_boundary`). -/
def isCharBoundary (s : ByteArray) (i : Nat) : Bool :=
  i == s.size || (s[i]?.map (!isContinuation ·)).getD false

/-- The offset of each line's first byte: 0, and every offset just after a
`\n`. Only `\n` ends a line here; a `\r` before it belongs to the line. -/
def lineStarts (s : ByteArray) : Array Nat :=
  (s.foldl (fun (acc : Array Nat × Nat) b =>
    (if b == 10 then acc.1.push (acc.2 + 1) else acc.1, acc.2 + 1)) (#[0], 0)).1

/-- A source file with its line starts. -/
structure SourceText where
  bytes : ByteArray
  starts : Array Nat

def SourceText.of (s : ByteArray) : SourceText := { bytes := s, starts := lineStarts s }

/-- The index of the last line start at or before `offset`, searching
`[lo, hi)`, where the line start at `lo` is at or before `offset`. -/
def lineIndexLoop (starts : Array Nat) (offset lo hi : Nat) : Nat :=
  if lo + 1 < hi then
    let mid := (lo + hi) / 2
    if starts[mid]?.getD 0 ≤ offset then lineIndexLoop starts offset mid hi
    else lineIndexLoop starts offset lo mid
  else lo
termination_by hi - lo

/-- The zero-based index of the line that holds `offset`: the number of line
starts at or before it, less one. -/
def lineIndex (f : SourceText) (offset : Nat) : Nat :=
  lineIndexLoop f.starts offset 0 f.starts.size

/-- The number of Unicode scalar values in the bytes `[start, stop)`. -/
def scalarCount (s : ByteArray) (start stop : Nat) : Nat :=
  ((s.extract start stop).toList.filter (!isContinuation ·)).length

/-- A one-based line and column. -/
structure Location where
  line : Nat
  /-- One more than the number of scalar values between the line's start and
  the offset. -/
  column : Nat
  deriving DecidableEq, Repr, Inhabited

/-- The line and column of a byte offset, or `none` when the offset is past
the end of the source or inside a character (`SourceFile::location`). -/
def location (f : SourceText) (offset : Nat) : Option Location :=
  if offset ≤ f.bytes.size && isCharBoundary f.bytes offset then
    let index := lineIndex f offset
    let lineStart := f.starts[index]?.getD 0
    some { line := index + 1, column := scalarCount f.bytes lineStart offset + 1 }
  else none

/-- `stop`, moved back over the `\r` and `\n` bytes that end `[start, stop)`. -/
def trimLineEnd (s : ByteArray) (start : Nat) : Nat → Nat
  | 0 => 0
  | stop + 1 =>
    if start < stop + 1 && (s[stop]? == some 13 || s[stop]? == some 10) then trimLineEnd s start stop
    else stop + 1

/-- The bytes of one-based line `line`, without the `\r` and `\n` bytes that
end it (`SourceFile::line_text`). -/
def lineRange (f : SourceText) (line : Nat) : Option (Nat × Nat) :=
  match line with
  | 0 => none
  | index + 1 =>
    match f.starts[index]? with
    | none => none
    | some start =>
      let stop := f.starts[index + 1]?.getD f.bytes.size
      some (start, trimLineEnd f.bytes start stop)

/-- The scalar values of one-based line `line`, without its line end. -/
def lineChars (f : SourceText) (line : Nat) : Option (List Char) :=
  (lineRange f line).map fun (start, stop) =>
    ((String.fromUTF8? (f.bytes.extract start stop)).map (·.toList)).getD []

/-- The machine form of a span: the line and column of both ends, or `none`
when either end has no location (`MachineSpan::from_span`). -/
def machineSpan (f : SourceText) (start stop : Nat) : Option (Location × Location) := do
  let first ← location f start
  let last ← location f stop
  pure (first, last)

/-! ## The excerpt window -/

/-- The most scalar values that the excerpt line and the marker line of a
label may each take, counting their two-space indentation and ellipses. -/
def excerptWidth : Nat := 160

/-- What may follow the two-space indentation. -/
def window : Nat := excerptWidth - 2

/-- The part of a source line that a label shows, in scalar values. -/
structure Excerpt where
  /-- The shown text is the line's scalar values `[first, last)`. -/
  first : Nat
  last : Nat
  /-- An ellipsis before the text marks omitted source. -/
  leading : Bool
  /-- An ellipsis after the text marks omitted source. -/
  trailing : Bool
  /-- Spaces before the marker. -/
  markerIndent : Nat
  /-- Marker characters (`^` or `-`). -/
  markerWidth : Nat
  /-- An ellipsis after the marker marks a label that goes on past the window. -/
  markerClipped : Bool
  deriving DecidableEq, Repr, Inhabited

/-- The excerpt of a line of `lineWidth` scalar values for a label at
one-based `column` that is `underline` scalar values wide (`source_excerpt`).
A line that fits, label included, is shown whole. Otherwise the window takes
`window - 2` scalar values around the label, the label centered when it fits,
and an ellipsis marks each side that leaves source out. The marker spans the
label within the window; past it, an ellipsis follows the marker. An empty
label at the end of a line keeps a column for its marker. -/
def excerpt (lineWidth column underline : Nat) : Excerpt :=
  let labelStart := column - 1
  let virtualWidth := max lineWidth (labelStart + underline)
  let contentWidth := window - 2
  let first :=
    if virtualWidth ≤ window then 0
    else min (labelStart - (contentWidth - min underline contentWidth) / 2) (virtualWidth - contentWidth)
  let last := if virtualWidth ≤ window then lineWidth else min (first + contentWidth) lineWidth
  let leading := decide (first > 0)
  let trailing := decide (last < lineWidth)
  let markerIndent := (if leading then 1 else 0) + (labelStart - first)
  let visibleWidth := if trailing then max (last - labelStart) 1 else window - markerIndent
  let markerClipped := decide (underline > visibleWidth)
  let markerWidth := min underline (visibleWidth - (if markerClipped && !trailing then 1 else 0))
  { first, last, leading, trailing, markerIndent, markerWidth, markerClipped }

/-- One for `true`, zero for `false`. -/
def flag (b : Bool) : Nat := if b then 1 else 0

/-- The scalar values the excerpt line takes. -/
def Excerpt.sourceWidth (e : Excerpt) : Nat := 2 + flag e.leading + (e.last - e.first) + flag e.trailing

/-- The scalar values the marker line takes, before the label's message. -/
def Excerpt.markerLineWidth (e : Excerpt) : Nat := 2 + e.markerIndent + e.markerWidth + flag e.markerClipped

theorem excerpt_source_fits (lineWidth column underline : Nat) :
    (excerpt lineWidth column underline).sourceWidth ≤ excerptWidth := by
  have : window = 158 := rfl
  have : excerptWidth = 160 := rfl
  simp only [excerpt, Excerpt.sourceWidth, flag, decide_eq_true_eq]
  repeat' split
  all_goals omega

theorem excerpt_marker_fits (lineWidth column underline : Nat) :
    (excerpt lineWidth column underline).markerLineWidth ≤ excerptWidth := by
  have : window = 158 := rfl
  have : excerptWidth = 160 := rfl
  simp only [excerpt, Excerpt.markerLineWidth, flag,
    Bool.and_eq_true, Bool.not_eq_true', decide_eq_true_eq, decide_eq_false_iff_not]
  repeat' split
  all_goals omega

/-- A label that starts on the line starts inside the window, and the marker
is written under its first scalar value. -/
theorem excerpt_shows_label (lineWidth column underline : Nat) (h : column - 1 < lineWidth) :
    let e := excerpt lineWidth column underline
    e.first ≤ column - 1 ∧ column - 1 < e.last ∧
      e.markerIndent = flag e.leading + (column - 1 - e.first) := by
  have : window = 158 := rfl
  simp only [excerpt, flag, decide_eq_true_eq]
  refine ⟨?_, ?_, trivial⟩ <;> repeat' split
  all_goals omega

/-- The shown text never goes past the line. -/
theorem excerpt_last_le (lineWidth column underline : Nat) :
    (excerpt lineWidth column underline).last ≤ lineWidth := by
  have : window = 158 := rfl
  simp only [excerpt]
  repeat' split
  all_goals omega

/-! ## Rendering -/

inductive Severity where
  | error
  | warning
  | info
  | note
  deriving DecidableEq, Repr, Inhabited

/-- The word that starts a rendered diagnostic. -/
def Severity.tag : Severity → String
  | .error => "err"
  | .warning => "warn"
  | .info => "info"
  | .note => "note"

structure Label where
  primary : Bool
  start : Nat
  stop : Nat
  message : Option String
  deriving DecidableEq, Repr, Inhabited

structure FixHint where
  message : String
  replacement : Option String
  deriving DecidableEq, Repr, Inhabited

/-- A diagnostic in one source file. -/
structure Diagnostic where
  severity : Severity
  code : Option String
  message : String
  span : Option (Nat × Nat)
  labels : List Label
  notes : List String
  hints : List FixHint
  deriving Repr, Inhabited

/-- How many scalar values the marker of the span `[start, stop)` covers on
the line where it starts, from its start column (`underline_width`): to its
end column when it ends on that line, else to the end of that line, and at
least one. -/
def underlineWidth (f : SourceText) (start stop : Nat) (at_ : Location) : Nat :=
  if start == stop then 1
  else match location f stop with
    | none => 1
    | some last =>
      if last.line == at_.line then max (last.column - at_.column) 1
      else match lineChars f at_.line with
        | none => 1
        | some chars => max (chars.length - (at_.column - 1)) 1

/-- The two lines a label renders, or nothing when its start has no location
(`render_label`): the excerpt, and the marker with the label's message. -/
def renderLabel (f : SourceText) (label : Label) : String :=
  match location f label.start with
  | none => ""
  | some at_ =>
    match lineChars f at_.line with
    | none => ""
    | some chars =>
      let e := excerpt chars.length at_.column (underlineWidth f label.start label.stop at_)
      let text := String.ofList ((chars.drop e.first).take (e.last - e.first))
      let marker := if label.primary then '^' else '-'
      "  " ++ (if e.leading then "…" else "") ++ text ++ (if e.trailing then "…" else "") ++ "\n" ++
        ("  ".pushn ' ' e.markerIndent).pushn marker e.markerWidth ++
        (if e.markerClipped then "…" else "") ++
        (label.message.map (" " ++ ·)).getD "" ++ "\n"

/-- The order labels render in: by start, then end, primary before
secondary. Labels with the same span and style keep their order here; Rust
sorts with an unstable sort, so its order among them is unspecified. -/
def sortLabels (labels : List Label) : List Label :=
  labels.mergeSort fun a b =>
    a.start < b.start || (a.start == b.start &&
      (a.stop < b.stop || (a.stop == b.stop && (a.primary || !b.primary))))

/-- The span the location line names: the first primary label's, else the
first label's, else the diagnostic's own. -/
def primarySpan (d : Diagnostic) : Option (Nat × Nat) :=
  match d.labels.find? (·.primary) with
  | some label => some (label.start, label.stop)
  | none => match d.labels.head? with
    | some label => some (label.start, label.stop)
    | none => d.span

/-- The human rendering of a diagnostic in the file named `file`, without
color (`render_one`): the severity, code and message; the location of the
primary span as `file:line:column`; each label's excerpt; the notes; and the
fix hints with their replacements. -/
def renderDiagnostic (file : String) (f : SourceText) (d : Diagnostic) : String :=
  let header := d.severity.tag ++ ((d.code.map fun c => "[" ++ c ++ "]").getD "") ++ ": " ++
    d.message ++ "\n"
  let place := match (primarySpan d).bind fun (start, _) => location f start with
    | some at_ => s!"  {file}:{at_.line}:{at_.column}\n"
    | none => ""
  let labels := String.join ((sortLabels d.labels).map (renderLabel f))
  let notes := String.join (d.notes.map fun note => "note: " ++ note ++ "\n")
  let hints := String.join (d.hints.map fun hint =>
    "help: " ++ hint.message ++
      (match hint.replacement with
        | some r => if r.isEmpty then "" else " -> " ++ r
        | none => "") ++ "\n")
  header ++ place ++ labels ++ notes ++ hints

end Xsh.Syntax.Diagnostic
