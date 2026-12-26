import Xsh.Core.Membership

/-!
# Assignability

The definition of which type a value of one type may stand where another type
is expected (the rules that were SPEC 5.2). `fits actual expected` is the
relation the checker reads at every binding, argument, return and field.
`stored` is the relation inside a structure, where a value is read with no
conversion, and `invariant` is the relation of a container's key and of a
parameter position. `signatureFits`, `contractSignatureFits` and `exportFits`
are the rules for callable types and module contracts that `fits` reads.

The Rust checker implements these by hand (`Type::matches_expected`,
`matches_stored`, `matches_invariant`, `TypedCallable::mismatch` and the
module contract functions in `src/sema/types.rs`). The checker corpus
(`formal/scripts/TypingCorpus.lean`) compares the two on every pair of types
the checker compares while it checks the repository's sources, and on
generated pairs.

Recovery types (an unresolved or invalid type) are not types here, so the
rules for them are not part of the definition. A module type here carries no
origin: a contract bound to a statically imported module instantiates the
module's generalized exports, and that belongs to the module contract rules
(4.9), not to this relation.
-/

namespace Xsh.Typing.Assignability

open Xsh.Core

variable {Declaration : Type}

abbrev Term (Declaration : Type) (kind : TypeKind) := TypeVariableFreeTerm 0 String Declaration kind
abbrev Arguments (Declaration : Type) := Term Declaration .arguments

/-- A measure for the recursion below. A validated type is larger than its
base, so that reading a validated type as its base is a smaller step. -/
def size : {kind : TypeKind} → Term Declaration kind → Nat
  | _, .variable id => nomatch id
  | _, .primitive _ => 1
  | _, .list element | _, .set element | _, .stream element | _, .optional element => size element + 1
  | _, .map key value | _, .result key value => size key + size value + 1
  | _, .record fields => size fields + 1
  | _, .module _ exports => size exports + 1
  | _, .union first second rest => size first + size second + size rest + 1
  | _, .functionClass _ | _, .schemeCallable _ | _, .tagged _ | _, .errorFamily _
  | _, .errorVariant _ _ | _, .errorFacet _ => 1
  | _, .callable signature => size signature + 1
  | _, .nonEmpty element => size element + 2
  | _, .relativePath => 2
  | _, .nominal _ fields => size fields + 2
  | _, .boundedInteger _ => 2
  | _, .rowEmpty | _, .argumentsEmpty | _, .membersEmpty | _, .exportsEmpty => 1
  | _, .rowField _ value rest | _, .member value rest | _, .exportValue _ _ value rest =>
      size value + size rest + 1
  | _, .parameter _ _ type rest => size type + size rest + 1
  | _, .restParameter _ element => size element + 1
  | _, .signature _ parameters result => size parameters + size result + 1
  | _, .exportCallable _ _ signature rest => size signature + size rest + 1
  | _, .exportGenericCallable _ _ _ rest => size rest + 1

/-- One parameter of a callable type, in order. A rest parameter is last and
holds its element type. -/
structure Parameter (Declaration : Type) where
  name : String
  type : ValueType Declaration
  defaulted : Bool
  rest : Bool
  deriving DecidableEq

def parameters : Arguments Declaration → List (Parameter Declaration)
  | .parameter requirement name type rest =>
      ⟨name, type, requirement == .defaulted, false⟩ :: parameters rest
  | .restParameter name element => [⟨name, element, false, true⟩]
  | _ => []

/-- What a module exports under one name. -/
inductive Export (Declaration : Type) where
  | value (type : ValueType Declaration)
  | callable (signature : SignatureType Declaration)
  | generic (kind : CallableKind)

def Export.size : Export Declaration → Nat
  | .value type => Assignability.size type
  | .callable signature => Assignability.size signature
  | .generic _ => 0

structure ExportEntry (Declaration : Type) where
  name : String
  optional : Bool
  item : Export Declaration

def exportEntries : ExportType Declaration → List (ExportEntry Declaration)
  | .exportValue name presence type rest => ⟨name, presence == .optional, .value type⟩ :: exportEntries rest
  | .exportCallable name presence signature rest =>
      ⟨name, presence == .optional, .callable signature⟩ :: exportEntries rest
  | .exportGenericCallable name presence kind rest =>
      ⟨name, presence == .optional, .generic kind⟩ :: exportEntries rest
  | _ => []

def membersOf : ValueType Declaration → List (ValueType Declaration)
  | .union first second rest => first :: second :: tailMembers rest
  | _ => []

theorem size_rowEntries : ∀ {row : RecordType Declaration} {entry : String × ValueType Declaration},
    entry ∈ rowEntries row → size entry.2 < size row
  | .rowField name type rest, entry, present => by
    simp only [rowEntries, List.mem_cons] at present
    rcases present with same | later
    · subst same; simp [size]; omega
    · have := size_rowEntries later; simp [size]; omega
  | .rowEmpty, _, present => by simp [rowEntries] at present
  | .variable id, _, _ => nomatch id

theorem size_tailMembers : ∀ {rest : UnionTail Declaration} {member : ValueType Declaration},
    member ∈ tailMembers rest → size member < size rest
  | .member type rest, member, present => by
    simp only [tailMembers, List.mem_cons] at present
    rcases present with same | later
    · subst same; simp [size]; omega
    · have := size_tailMembers later; simp [size]; omega
  | .membersEmpty, _, present => by simp [tailMembers] at present
  | .variable id, _, _ => nomatch id

theorem size_membersOf {union member : ValueType Declaration} (present : member ∈ membersOf union) :
    size member < size union := by
  cases union <;> simp only [membersOf, List.not_mem_nil] at present
  rename_i first second rest
  simp only [List.mem_cons] at present
  rcases present with same | same | later
  · subst same; simp [size]; omega
  · subst same; simp [size]; omega
  · have := size_tailMembers later; simp [size]; omega

theorem size_parameters : ∀ {arguments : Arguments Declaration} {parameter : Parameter Declaration},
    parameter ∈ parameters arguments → size parameter.type < size arguments
  | .parameter requirement name type rest, parameter, present => by
    simp only [parameters, List.mem_cons] at present
    rcases present with same | later
    · subst same; simp [size]; omega
    · have := size_parameters later; simp [size]; omega
  | .restParameter name element, parameter, present => by
    simp only [parameters, List.mem_singleton] at present
    subst present; simp [size]
  | .argumentsEmpty, _, present => by simp [parameters] at present
  | .variable id, _, _ => nomatch id

theorem size_exportEntries : ∀ {exports : ExportType Declaration} {entry : ExportEntry Declaration},
    entry ∈ exportEntries exports → entry.item.size < size exports
  | .exportValue name presence type rest, entry, present => by
    simp only [exportEntries, List.mem_cons] at present
    rcases present with same | later
    · subst same; simp [size, Export.size]; omega
    · have := size_exportEntries later; simp [size]; omega
  | .exportCallable name presence signature rest, entry, present => by
    simp only [exportEntries, List.mem_cons] at present
    rcases present with same | later
    · subst same; simp [size, Export.size]; omega
    · have := size_exportEntries later; simp [size]; omega
  | .exportGenericCallable name presence kind rest, entry, present => by
    simp only [exportEntries, List.mem_cons] at present
    rcases present with same | later
    · subst same; simp [size, Export.size]
    · have := size_exportEntries later; simp [size]; omega
  | .exportsEmpty, _, present => by simp [exportEntries] at present
  | .variable id, _, _ => nomatch id

/-- The entries of a row, each with the bound the recursion below needs. -/
def rowSized (row : RecordType Declaration) :
    List {entry : String × ValueType Declaration // size entry.2 < size row} :=
  (rowEntries row).attach.map fun ⟨entry, present⟩ => ⟨entry, size_rowEntries present⟩

def membersSized (union : ValueType Declaration) :
    List {member : ValueType Declaration // size member < size union} :=
  (membersOf union).attach.map fun ⟨member, present⟩ => ⟨member, size_membersOf present⟩

def parametersSized (arguments : Arguments Declaration) :
    List {parameter : Parameter Declaration // size parameter.type < size arguments} :=
  (parameters arguments).attach.map fun ⟨parameter, present⟩ => ⟨parameter, size_parameters present⟩

/-- The field of a record row with this name. -/
def field (row : RecordType Declaration) (name : String) :
    Option {entry : String × ValueType Declaration // size entry.2 < size row} :=
  (rowSized row).find? (fun entry => entry.1.1 == name)

/-- The export of a module type with this name. -/
def exportsSized (exports : ExportType Declaration) :
    List {entry : ExportEntry Declaration // entry.item.size < size exports} :=
  (exportEntries exports).attach.map fun ⟨entry, present⟩ => ⟨entry, size_exportEntries present⟩

def exportNamed (exports : ExportType Declaration) (name : String) :
    Option {entry : ExportEntry Declaration // entry.item.size < size exports} :=
  (exportsSized exports).find? (fun entry => entry.1.name == name)

theorem size_IntegerBaseType (base : Xsh.Validation.IntegerBase) :
    size (IntegerBaseType base : ValueType Declaration) = 1 := by
  cases base <;> rfl

/-- Closes the recursion's measure goals: every recursive call is on smaller
terms, or on the same terms at a lower rank. -/
macro "size_decreasing" : tactic =>
  `(tactic| ((try simp only [size, Export.size, size_IntegerBaseType] at *) <;> omega))

def isValidated (type : ValueType Declaration) : Bool := (validationTag type).isSome

/-- What a call reads a callable's effects as: `none` for a pure function,
which the type gives no effect clause. -/
def bound : InvocationPolicy 0 → Option (EffectBound 0)
  | .pure => none
  | .procedure effects | .producer effects => some effects

/-- Whether a callable whose effects are `required` may be held to `allowed`.
An unrestricted bound holds anything; an unknown one holds nothing; a callable
whose effects are unknown or unrestricted is held to no finite bound. A
permission covers the effects it grants (`io` covers `fs`, `net`, `process`
and `env`). -/
def boundHolds : EffectBound 0 → EffectBound 0 → Bool
  | .unrestricted, _ => true
  | .known allowed, .known required => required.covered allowed
  | _, _ => false

/-- Whether an export's effects match a contract entry's as a set. A contract
entry without an effect clause accepts any known effects. -/
def effectsMatch : InvocationPolicy 0 → InvocationPolicy 0 → Bool
  | actual, expected =>
    match bound actual, bound expected with
    | none, none => true
    | some (.known _), some .unrestricted | some .unrestricted, some .unrestricted => true
    | some (.known actual), some (.known expected) => actual.direct == expected.direct
    | _, _ => false

/-- Whether an argument for a parameter of this type is checked against it
when the call runs: everything but callables, schemes, modules, streams and
nominal types, at any depth. -/
def checkedAtCall : ValueType Declaration → Bool
  | .callable _ | .schemeCallable _ | .module _ _ | .stream _ | .nominal _ _ => false
  | .nonEmpty element | .list element | .optional element | .set element => checkedAtCall element
  | .map key value | .result key value => checkedAtCall key && checkedAtCall value
  | .record fields => (rowSized fields).all fun ⟨entry, _⟩ => checkedAtCall entry.2
  | .union first second rest => (membersSized (.union first second rest)).all fun ⟨member, _⟩ => checkedAtCall member
  | _ => true
termination_by type => size type
decreasing_by all_goals size_decreasing

section

variable [DecidableEq Declaration] (processError : Declaration)

set_option maxHeartbeats 4000000 in
mutual

/-- `fits actual expected`: a value of type `actual` may stand where `expected`
is expected. `processError` is the error family of process failures, which
`ProcessError` stands for. -/
def fits (actual expected : ValueType Declaration) : Bool :=
  if actual = expected then true else
  match actual, expected with
  -- An integer moves between `Int` and `UInt` through a checked boundary.
  | .primitive .integer, .primitive .unsignedInteger => true
  | .primitive .unsignedInteger, .primitive .integer => true
  -- Every value fits `Any`; `Any` fits nothing else.
  | _, .primitive .any => true
  | .primitive .any, _ => false
  -- A validated type fits the same validation over a fitting base.
  | .nonEmpty source, .nonEmpty target => fits (.list source) (.list target)
  | .nominal declaration source, .nominal target' target =>
      declaration == target' && fits (.record source) (.record target)
  -- A range is the same validation over `Int` and `UInt`.
  | .boundedInteger source, .boundedInteger target =>
      source.low == target.low && source.high == target.high &&
        fits (IntegerBaseType source.base) (IntegerBaseType target.base)
  -- A union fits another when each of its members does; it never fits a
  -- single member.
  | .union first second rest, .union first' second' rest' =>
      (membersSized (.union first second rest)).all fun ⟨member, _⟩ =>
        fits member (.union first' second' rest')
  | actual, .union first second rest =>
      (membersSized (.union first second rest)).any fun ⟨member, _⟩ => fits actual member
  -- Collections are invariant except for validated widening (`stored`).
  | .list source, .list target | .stream source, .stream target | .set source, .set target =>
      stored source target
  | .map sourceKey source, .map targetKey target => invariant sourceKey targetKey && stored source target
  -- `T?` fits an optional union as `T` fits the union, except that no member
  -- converts it: the test for null has no checked boundary for its payload.
  | .optional source, .optional target =>
      stored source target || fits (.optional source) target ||
      ((membersSized target).any fun ⟨wider, _⟩ => stored source wider) ||
      (!(membersSized source).isEmpty &&
        (membersSized source).all fun ⟨member, _⟩ =>
          (membersSized target).any fun ⟨wider, _⟩ => stored member wider)
  | .result sourceValue sourceError, .result targetValue targetError =>
      fits sourceValue targetValue && fits sourceError targetError
  | .record _, .primitive .erasedRecord => true
  -- A record fits a schema when it has at least the schema's fields.
  | .record source, .record target =>
      (rowSized target).all fun ⟨entry, _⟩ =>
        match field source entry.1 with
        | some ⟨found, _⟩ => fits found.2 entry.2
        | none => false
  -- A module fits a contract it has every required export of, each
  -- meeting its entry; an exact contract also needs an exact module that
  -- exports nothing else.
  | .module sourceClosure source, .module targetClosure target =>
      ((exportEntries target).isEmpty && targetClosure == .open) ||
      ((targetClosure == .open ||
          (sourceClosure == .exact &&
            (exportEntries source).all fun entry => (exportNamed target entry.name).isSome)) &&
        (exportsSized target).all fun ⟨entry, _⟩ =>
          match exportNamed source entry.name with
          | some ⟨found, _⟩ => exportFits found.optional found.item entry.optional entry.item
          | none => entry.optional)
  -- A typed callable fits another under the narrow rule, and the dynamic
  -- handle of its kind.
  | .callable source, .callable target => signatureFits source target
  | .callable source, .functionClass kind => Membership.signatureKind source == kind
  -- Error types fit `Error`, their family and `ProcessError` when they are
  -- process failures.
  | .errorVariant family _, .errorFamily target => family == target
  | .errorVariant family _, .primitive .processError => family == processError
  | .errorFamily family, .primitive .processError => family == processError
  | .errorVariant _ _, .primitive .error | .errorFamily _, .primitive .error
  | .errorFacet _, .primitive .error | .primitive .processError, .primitive .error => true
  -- `null` and `T` fit `T?`.
  | .primitive .null, .optional _ => true
  | actual, .optional target => fits actual target
  -- A validated type fits whatever its base fits, and no other validation.
  | .nonEmpty element, expected => !isValidated expected && fits (.list element) expected
  | .relativePath, expected => !isValidated expected && fits (.primitive .path) expected
  | .nominal _ fields, expected => !isValidated expected && fits (.record fields) expected
  | .boundedInteger bounds, expected => !isValidated expected && fits (IntegerBaseType bounds.base) expected
  | _, _ => false
termination_by 5 * (size actual + size expected)
decreasing_by all_goals size_decreasing

/-- `invariant actual expected`: the two types hold the same values, as a map
key needs. `Int` and `UInt` differ here. -/
def invariant (actual expected : ValueType Declaration) : Bool :=
  match actual, expected with
  | .primitive .integer, .primitive .unsignedInteger | .primitive .unsignedInteger, .primitive .integer => false
  | .list source, .list target | .stream source, .stream target | .set source, .set target
  | .optional source, .optional target => invariant source target
  | .map sourceKey source, .map targetKey target | .result sourceKey source, .result targetKey target =>
      invariant sourceKey targetKey && invariant source target
  | .record source, .record target =>
      (rowEntries source).length == (rowEntries target).length &&
        (rowSized target).all fun ⟨entry, _⟩ =>
          match field source entry.1 with
          | some ⟨found, _⟩ => invariant found.2 entry.2
          | none => false
  | .nonEmpty source, .nonEmpty target => invariant (.list source) (.list target)
  | .nominal declaration source, .nominal target' target =>
      declaration == target' && invariant (.record source) (.record target)
  | actual, expected =>
      if isValidated actual && isValidated expected then validationTag actual == validationTag expected
      else fits actual expected && fits expected actual
termination_by 5 * (size actual + size expected) + 1
decreasing_by all_goals size_decreasing

/-- `stored actual expected`: a value of type `actual`, held inside a
structure, may be read as `expected` held in the same place. The two are the
same type except that a validated type may stand where its base is, at any
depth: it is stored as a value of its base, and a structure is a value, so
nothing written through the wider type reaches the holder of the narrower
one. -/
def stored (actual expected : ValueType Declaration) : Bool :=
  match actual, expected with
  | .list source, .list target | .stream source, .stream target | .optional source, .optional target =>
      stored source target
  | .map sourceKey source, .map targetKey target => invariant sourceKey targetKey && stored source target
  | .result sourceValue sourceError, .result targetValue targetError =>
      stored sourceValue targetValue && stored sourceError targetError
  | .record source, .record target =>
      (rowEntries source).length == (rowEntries target).length &&
        (rowSized target).all fun ⟨entry, _⟩ =>
          match field source entry.1 with
          | some ⟨found, _⟩ => stored found.2 entry.2
          | none => false
  -- Member for member: no member is added.
  | .union first second rest, .union first' second' rest' =>
      (membersOf (.union first second rest)).length == (membersOf (.union first' second' rest')).length &&
      ((membersSized (.union first second rest)).all fun ⟨member, _⟩ =>
        (membersSized (.union first' second' rest')).any fun ⟨wider, _⟩ => stored member wider) &&
      ((membersSized (.union first' second' rest')).all fun ⟨wider, _⟩ =>
        (membersSized (.union first second rest)).any fun ⟨member, _⟩ => stored member wider)
  | .nonEmpty source, .nonEmpty target => stored (.list source) (.list target)
  | .nominal declaration source, .nominal target' target =>
      declaration == target' && stored (.record source) (.record target)
  | .nonEmpty element, expected => !isValidated expected && stored (.list element) expected
  | .relativePath, expected =>
      if isValidated expected then validationTag expected == some .relativePath
      else stored (.primitive .path) expected
  | .nominal _ fields, expected => !isValidated expected && stored (.record fields) expected
  | .boundedInteger bounds, expected =>
      if isValidated expected then validationTag expected == some (.bounded bounds)
      else stored (IntegerBaseType bounds.base) expected
  | .callable source, .callable target => signatureFits source target
  | actual, expected => invariant actual expected
termination_by 5 * (size actual + size expected) + 2
decreasing_by all_goals size_decreasing

/-- What a call through a callable type returning `expected` may receive
from a function returning `actual`: the same type, a validated type where its
base is written, at any depth, and a narrower error in a `Result`. -/
def returnFits (actual expected : ValueType Declaration) : Bool :=
  if actual = expected then true else
  match actual, expected with
  | .result sourceValue sourceError, .result targetValue targetError =>
      stored sourceValue targetValue && fits sourceError targetError
  | actual, expected => stored actual expected
termination_by 5 * (size actual + size expected) + 3
decreasing_by all_goals size_decreasing

/-- `signatureFits actual expected`: a callable of signature `actual` may be
used where `expected` is expected. The same kind, the same parameter labels,
types, defaults and rest layout in order, a return that `returnFits`, and
effects the expected bound holds. -/
def signatureFits (actual expected : SignatureType Declaration) : Bool :=
  match actual, expected with
  | .signature actualPolicy actualParameters actualResult, .signature expectedPolicy expectedParameters expectedResult =>
      actualPolicy.kind == expectedPolicy.kind &&
        (parameters actualParameters).length == (parameters expectedParameters).length &&
        ((parameters actualParameters).zip (parameters expectedParameters)).all (fun (found, wanted) =>
          found.rest == wanted.rest && (!wanted.defaulted || found.defaulted) &&
            found.name == wanted.name && found.type == wanted.type) &&
        returnFits actualResult expectedResult &&
        match bound expectedPolicy, bound actualPolicy with
        | some allowed, some required => boundHolds allowed required
        | _, _ => true
termination_by 5 * (size actual + size expected) + 4
decreasing_by all_goals size_decreasing

/-- A module contract's rule for an export's return: as `fits`, except that
`Int` never stands for `UInt`, at any depth, because nothing converts the
result between the export and the caller. -/
def contractReturnFits (actual expected : ValueType Declaration) : Bool :=
  if actual = expected then true else
  match actual, expected with
  | .primitive .integer, .primitive .unsignedInteger => false
  | .nonEmpty source, .nonEmpty target => contractReturnFits (.list source) (.list target)
  | .nominal declaration source, .nominal target' target =>
      declaration == target' && contractReturnFits (.record source) (.record target)
  | .boundedInteger source, .boundedInteger target =>
      source.low == target.low && source.high == target.high &&
        contractReturnFits (IntegerBaseType source.base) (IntegerBaseType target.base)
  | .union first second rest, .union first' second' rest' =>
      (membersSized (.union first second rest)).all fun ⟨member, _⟩ =>
        contractReturnFits member (.union first' second' rest')
  | actual, .union first second rest =>
      (membersSized (.union first second rest)).any fun ⟨member, _⟩ => contractReturnFits actual member
  | .result sourceValue sourceError, .result targetValue targetError =>
      contractReturnFits sourceValue targetValue && contractReturnFits sourceError targetError
  | .record source, .record target =>
      (rowSized target).all fun ⟨entry, _⟩ =>
        match field source entry.1 with
        | some ⟨found, _⟩ => contractReturnFits found.2 entry.2
        | none => false
  | .primitive .null, .optional target => fits (.primitive .null) (.optional target)
  | .optional source, .optional target => fits (.optional source) (.optional target)
  | actual, .optional target => contractReturnFits actual target
  | .nonEmpty element, expected => !isValidated expected && contractReturnFits (.list element) expected
  | .relativePath, expected => !isValidated expected && contractReturnFits (.primitive .path) expected
  | .nominal _ fields, expected => !isValidated expected && contractReturnFits (.record fields) expected
  | .boundedInteger bounds, expected =>
      !isValidated expected && contractReturnFits (IntegerBaseType bounds.base) expected
  | actual, expected => fits actual expected
termination_by 5 * (size actual + size expected) + 1
decreasing_by all_goals size_decreasing

/-- A module contract's rule for an export's parameter: the contract's
parameter fits the export's, or the export's is narrower only where the call
checks each argument against it. -/
def contractParameterFits (found wanted : ValueType Declaration) : Bool :=
  fits wanted found || (fits found wanted && checkedAtCall found)
termination_by 5 * (size found + size wanted) + 1
decreasing_by all_goals size_decreasing

/-- An export of signature `actual` meets a contract entry of signature
`expected`: the same parameter labels, rest layout and defaults in order,
parameters that `contractParameterFits`, effects that `effectsMatch` and a
return that `contractReturnFits`. The kinds are compared by the caller. -/
def contractSignatureFits (actual expected : SignatureType Declaration) : Bool :=
  match actual, expected with
  | .signature actualPolicy actualParameters actualResult, .signature expectedPolicy expectedParameters expectedResult =>
      (parameters actualParameters).length == (parameters expectedParameters).length &&
        ((parametersSized actualParameters).zip (parametersSized expectedParameters)).all
          (fun (⟨found, _⟩, ⟨wanted, _⟩) =>
            found.rest == wanted.rest && found.name == wanted.name &&
              contractParameterFits found.type wanted.type && found.defaulted == wanted.defaulted) &&
        effectsMatch actualPolicy expectedPolicy &&
        contractReturnFits actualResult expectedResult
termination_by 5 * (size actual + size expected) + 4
decreasing_by all_goals size_decreasing

/-- An export meets a contract entry. An export that may be absent never meets
a required entry. A value export meets a value entry by `fits`; a callable
meets a callable of its kind by `contractSignatureFits`; a generalized export
meets a generalized entry of its kind and nothing else. -/
def exportFits (actualOptional : Bool) (actual : Export Declaration)
    (expectedOptional : Bool) (expected : Export Declaration) : Bool :=
  if actualOptional && !expectedOptional then false else
  match actual, expected with
  | .value actual, .value expected => fits actual expected
  | .callable actual, .value (.callable expected) =>
      Membership.signatureKind actual == Membership.signatureKind expected &&
        contractSignatureFits actual expected
  | .value (.callable actual), .callable expected =>
      Membership.signatureKind actual == Membership.signatureKind expected &&
        contractSignatureFits actual expected
  | .value _, _ | _, .value _ => false
  | .callable actual, .callable expected =>
      Membership.signatureKind actual == Membership.signatureKind expected &&
        contractSignatureFits actual expected
  | .generic actual, .generic expected => actual == expected
  | _, _ => false
termination_by 5 * (actual.size + expected.size) + 9
decreasing_by all_goals size_decreasing

end

/-- Every type fits itself. -/
theorem fits_refl (type : ValueType Declaration) : fits processError type type = true := by
  rw [fits.eq_def, if_pos rfl]

/-- A validated list fits the list it validates. -/
theorem nonEmpty_fits_base (element : ValueType Declaration) :
    fits processError (.nonEmpty element) (.list element) = true := by
  rw [fits.eq_def]; simp [isValidated, validationTag, fits_refl]

/-- A relative path fits `Path`. -/
theorem relativePath_fits_base : fits processError (.relativePath : ValueType Declaration) (.primitive .path) = true := by
  rw [fits.eq_def]; simp [isValidated, validationTag, fits_refl]

/-- A nominal record fits the record type it validates. -/
theorem nominal_fits_base (declaration : Declaration) (fields : RecordType Declaration) :
    fits processError (.nominal declaration fields) (.record fields) = true := by
  rw [fits.eq_def]; simp [isValidated, validationTag, fits_refl]

/-- A bounded integer fits its base. -/
theorem boundedInteger_fits_base (bounds : Xsh.Validation.BoundedSpec) :
    fits processError (.boundedInteger bounds : ValueType Declaration) (IntegerBaseType bounds.base) = true := by
  obtain ⟨base, low, high, nonempty, lowIn, highIn⟩ := bounds
  cases base <;> (rw [fits.eq_def]; simp [IntegerBaseType, isValidated, validationTag, fits_refl])

end

private abbrev integer : ValueType Nat := .primitive .integer
private abbrev erased : ValueType Nat := .primitive .any
private abbrev text : ValueType Nat := .primitive .string

private theorem integerErased : contractParameterFits 0 integer erased = true := by
  rw [contractParameterFits.eq_def, fits.eq_def, fits.eq_def, checkedAtCall.eq_def]
  rfl

private theorem erasedText : contractParameterFits 0 erased text = true := by
  rw [contractParameterFits.eq_def, fits.eq_def]
  rfl

private theorem integerText : contractParameterFits 0 integer text = false := by
  rw [contractParameterFits.eq_def, fits.eq_def, fits.eq_def]
  rfl

private theorem erasedInteger : contractParameterFits 0 erased integer = true := by
  rw [contractParameterFits.eq_def, fits.eq_def]
  rfl

private def onePureSignature (argument : ValueType Nat) : SignatureType Nat :=
  .signature .pure (.parameter .required "x" argument .argumentsEmpty) integer

private theorem onePureSignatureFits (actual expected : ValueType Nat) :
    contractSignatureFits 0 (onePureSignature actual) (onePureSignature expected) =
      contractParameterFits 0 actual expected := by
  simp only [onePureSignature]
  rw [contractSignatureFits.eq_def]
  have returns : contractReturnFits 0 integer integer = true := by
    rw [contractReturnFits.eq_def]
    simp
  simp [parameters, parametersSized, effectsMatch, bound, returns, List.attach, List.attachWith]

private def onePureExport (argument : ValueType Nat) : ValueType Nat :=
  .module .open (.exportCallable "inc" .required (onePureSignature argument) .exportsEmpty)

private theorem onePureExportFits (actual expected : ValueType Nat) (different : actual ≠ expected) :
    fits 0 (onePureExport actual) (onePureExport expected) =
      contractParameterFits 0 actual expected := by
  have notSame : onePureExport actual ≠ onePureExport expected := by
    simpa [onePureExport, onePureSignature] using different
  rw [fits.eq_def, ite_eq_right notSame]
  simp [onePureExport, exportEntries, exportsSized, exportNamed, List.attach, List.attachWith]
  rw [exportFits.eq_def]
  simpa [onePureSignature, Membership.signatureKind] using onePureSignatureFits actual expected

/-- Declared contract fitting is not transitive through a checked `Any`
parameter. A concrete export can meet the broad contract, and the broad
contract's declaration can meet a second one, without the concrete export
meeting the second one directly. -/
theorem contract_any_parameter_exception :
    fits 0 (onePureExport integer) (onePureExport erased) = true ∧
    fits 0 (onePureExport erased) (onePureExport text) = true ∧
    fits 0 (onePureExport integer) (onePureExport text) = false ∧
    fits 0 (onePureExport erased) (onePureExport integer) = true := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · rw [onePureExportFits _ _ (by decide), integerErased]
  · rw [onePureExportFits _ _ (by decide), erasedText]
  · rw [onePureExportFits _ _ (by decide), integerText]
  · rw [onePureExportFits _ _ (by decide), erasedInteger]

end Xsh.Typing.Assignability
