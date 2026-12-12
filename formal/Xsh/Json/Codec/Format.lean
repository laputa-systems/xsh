/-!
SPEC 14, structured text codecs: the format identifiers and what each format
supports.

`codec.decode(format, text)`, `codec.encode(format, value)` and the other
`codec.*` operations name a format by one of the identifiers below, matched
exactly: case matters, there are no aliases and no detection from a file
name. Any other identifier is `CodecError.UnsupportedFormat`, and so is an
operation the format does not support (a sequence operation on TOML or INI,
`decode_as` on JSON, YAML or TOML, a `source:` for anything but TOML).

`codec.formats()` lists `capabilities` of `Format.all`, in that order.
-/

namespace Xsh.Json.Codec

inductive Format where
  | json
  | yaml
  | toml
  | ini
  | csv
  | tsv
  deriving DecidableEq, Repr

namespace Format

/-- The order of `codec.formats()`. -/
def all : List Format := [.json, .yaml, .toml, .ini, .csv, .tsv]

def identifier : Format → String
  | .json => "json"
  | .yaml => "yaml"
  | .toml => "toml"
  | .ini => "ini"
  | .csv => "csv"
  | .tsv => "tsv"

/-- `codec.decode_all`, `codec.read_all` and `codec.encode_all` accept the format. -/
def sequence : Format → Bool
  | .json | .yaml | .csv | .tsv => true
  | .toml | .ini => false

/-- `codec.decode_as` and `codec.read_as` accept the format: its fields are
text, typed by `Xsh.Json.Codec.Lexical`. -/
def lexicalTyping : Format → Bool
  | .ini | .csv | .tsv => true
  | .json | .yaml | .toml => false

/-- Single-value `decode` and `encode`: every format. -/
def single : Format → Bool := fun _ => true

/-- YAML alone has native binary scalars, which decode to `Bytes`. -/
def binaryScalars : Format → Bool
  | .yaml => true
  | _ => false

/-- TOML alone edits a supplied `source:` text. -/
def acceptsSource : Format → Bool
  | .toml => true
  | _ => false

end Format

/-- The format an identifier names, if any. -/
def parse? (identifier : String) : Option Format :=
  Format.all.find? (·.identifier == identifier)

/-- One row of `codec.formats()`. -/
structure Capabilities where
  identifier : String
  lexicalTyping : Bool
  sequence : Bool
  single : Bool
  deriving DecidableEq, Repr

def capabilities (format : Format) : Capabilities :=
  { identifier := format.identifier, lexicalTyping := format.lexicalTyping,
    sequence := format.sequence, single := format.single }

/-- `codec.formats()`. -/
def formats : List Capabilities := Format.all.map capabilities

/-- Every format is listed once. -/
theorem all_lists_every_format (format : Format) : format ∈ Format.all := by
  cases format <;> simp [Format.all]

theorem all_has_no_repeats : Format.all.Nodup := by
  simp [Format.all]

/-- Each identifier names its format. -/
theorem parse_identifier (format : Format) : parse? format.identifier = some format := by
  cases format <;> rfl

/-- Only the identifiers parse: there are no aliases and no case folding. -/
theorem parse_only_identifiers (text : String) (format : Format)
    (parsed : parse? text = some format) : text = format.identifier := by
  unfold parse? at parsed
  have found := List.find?_some parsed
  exact (beq_iff_eq.mp found).symm

/-- The sequence formats are JSON (JSON Lines), YAML (documents), CSV and TSV. -/
theorem sequence_formats : Format.all.filter Format.sequence = [.json, .yaml, .csv, .tsv] := by
  rfl

/-- Lexical typing is for the formats whose fields are text. -/
theorem lexical_formats : Format.all.filter Format.lexicalTyping = [.ini, .csv, .tsv] := by
  rfl

theorem formats_identifiers :
    formats.map Capabilities.identifier = ["json", "yaml", "toml", "ini", "csv", "tsv"] := by
  rfl

end Xsh.Json.Codec
