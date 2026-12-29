import Xsh.Typing.ResultControl

/-! Concrete `as` admission selects an existing fallible operation on the
static source and target types. Only the outer validation of the source is
forgotten; bounded targets remain bounded. Once selected, the operation's
`Result[T, Error]` uses the existing question judgment. This fragment is
for already checked concrete types, not generalized conversion constraints,
parser precedence, validation implementation or host effects. -/
namespace Xsh.Typing.Conversion

open Xsh.Core
open Xsh.Typing.ResultControl
abbrev Ty := ResultControl.Ty

inductive Operation where
  | textToInt | textToUInt | textToFloat | textToPath
  | bytesToText | bytesToPath | intToUInt | intToBounded
  deriving DecidableEq, Repr

def Operation.name : Operation → String
  | .textToInt => "TextToInt"
  | .textToUInt => "TextToUInt"
  | .textToFloat => "TextToFloat"
  | .textToPath => "TextToPath"
  | .bytesToText => "BytesToText"
  | .bytesToPath => "BytesToPath"
  | .intToUInt => "IntToUInt"
  | .intToBounded => "IntToBounded"

/-- The selected operation is callable independently as a Result value; the
conversion is this operation followed by question propagation. -/
def Operation.call (operation : Operation) (value target : String) : String :=
  match operation with
  | .textToInt => value ++ ".parse_int()"
  | .textToUInt => value ++ ".parse_uint()"
  | .textToFloat => value ++ ".parse_float()"
  | .textToPath => "Path.parse_bytes(bytes.from_text(" ++ value ++ "))"
  | .bytesToText => value ++ ".utf8()"
  | .bytesToPath => "Path.parse_bytes(" ++ value ++ ")"
  | .intToUInt => value ++ ".require(UInt)"
  | .intToBounded => value ++ ".require(" ++ target ++ ")"

/-- In this concrete fragment, the source loses only its own outer
validation. In particular, wrappers are not traversed or propagated. -/
def sourceBase (sourceTy : Ty) : Ty := (Xsh.Core.base sourceTy).getD sourceTy

def select (sourceTy targetTy : Ty) : Option Operation :=
  match sourceBase sourceTy, targetTy with
  | .primitive .string, .primitive .integer => some .textToInt
  | .primitive .string, .primitive .unsignedInteger => some .textToUInt
  | .primitive .string, .primitive .float => some .textToFloat
  | .primitive .string, .primitive .path => some .textToPath
  | .primitive .bytes, .primitive .string => some .bytesToText
  | .primitive .bytes, .primitive .path => some .bytesToPath
  | .primitive .integer, .primitive .unsignedInteger => some .intToUInt
  | .primitive .integer, .boundedInteger _
  | .primitive .unsignedInteger, .boundedInteger _ => some .intToBounded
  | _, _ => none

/-- Rejection advice follows the same ordered concrete shape classification
as admission. It never hides the primary check.conversion diagnostic. -/
def rejectionNote (sourceTy targetTy : Ty) : Option String :=
  let sourceTy := sourceBase sourceTy
  if sourceTy == targetTy then some "the value already has this type"
  else match sourceTy, targetTy with
  | .primitive .unsignedInteger, .primitive .integer =>
    some "a `UInt` is already an `Int` wherever one is expected"
  | .primitive .float, .primitive .integer
  | .primitive .float, .primitive .unsignedInteger =>
    some "choose the rounding: `.floor()`, `.ceil()`, or `.round()` return a `Result[Int]`"
  | .primitive .integer, .primitive .float
  | .primitive .unsignedInteger, .primitive .float =>
    some "use `.float()`, which is exact only up to 9007199254740992"
  | .primitive .path, .primitive .string =>
    some "use `.display()`, which replaces bytes that are not UTF-8, or `.bytes().utf8()` to fail on them"
  | .primitive .string, .primitive .bytes =>
    some "use `bytes.from_text(text)`, which cannot fail"
  | .primitive .path, .primitive .bytes =>
    some "use `.bytes()`, which cannot fail"
  | .primitive .any, _ => some "validate a dynamic value with `.require(TYPE)`"
  | .optional _, _ => some "handle `null` first, with `??`, `if let`, or `guard let`"
  | .result _ _, _ => some "propagate or handle the `Result` first"
  | _, .optional _ =>
    some "`T?` is the optional type; a conversion already propagates its failure, so write the plain type"
  | _, .primitive .string => some "format the value with an f-string"
  | _, _ => none

def propagationNote : String :=
  "`as` fails the enclosing function when the conversion fails, as `?` does"

structure DiagnosticObservation where
  code : String
  note : Option String
  deriving DecidableEq, Repr

structure Judgment where
  operation : Option Operation
  value : Option Ty
  diagnostics : List DiagnosticObservation
  deriving DecidableEq

def check (context : Context) (sourceTy targetTy : Ty) : Judgment :=
  match select sourceTy targetTy with
  | none => ⟨none, none, [⟨"check.conversion", rejectionNote sourceTy targetTy⟩]⟩
  | some operation =>
    let judgment := checkQuestion context (.result targetTy (.primitive .error))
    ⟨some operation, judgment.value,
      judgment.diagnostics.map (fun diagnostic =>
        ⟨diagnostic.code, some propagationNote⟩)⟩

theorem text_to_integer_is_parse :
    select (.primitive .string) (.primitive .integer) = some .textToInt := rfl

theorem bounded_source_reads_base (bounds : Xsh.Validation.BoundedSpec) (targetTy : Ty) :
    select (.boundedInteger bounds) targetTy = select (IntegerBaseType bounds.base) targetTy := by
  cases h : bounds.base <;> simp [select, sourceBase, Xsh.Core.base, IntegerBaseType, h]

theorem integer_to_bounded_uses_require (bounds : Xsh.Validation.BoundedSpec) :
    select (.primitive .integer) (.boundedInteger bounds) = some .intToBounded := rfl

theorem unsigned_to_bounded_uses_require (bounds : Xsh.Validation.BoundedSpec) :
    select (.primitive .unsignedInteger) (.boundedInteger bounds) = some .intToBounded := rfl

theorem no_optional_source (value target : Ty) :
    select (.optional value) target = none := rfl

theorem no_result_source (value error target : Ty) :
    select (.result value error) target = none := rfl

theorem no_dynamic_source (target : Ty) :
    select (.primitive .any) target = none := rfl

theorem rejected_pair_does_not_require_error_effect :
    (check (.procedure false none) (.primitive .float) (.primitive .integer)).diagnostics =
      [⟨"check.conversion", rejectionNote (.primitive .float) (.primitive .integer)⟩] := rfl

theorem accepted_pair_requires_error_effect :
    (check (.procedure false none) (.primitive .string) (.primitive .integer)).diagnostics =
      [⟨"check.effect-violation", some propagationNote⟩] := rfl

theorem capture_admits_accepted_pair :
    check .capture (.primitive .string) (.primitive .integer) =
      ⟨some .textToInt, some (.primitive .integer), []⟩ := rfl

end Xsh.Typing.Conversion
