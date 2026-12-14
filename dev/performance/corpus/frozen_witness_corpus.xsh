##! The frozen inference witnesses: the retained typing sites of the 1,040-erasure
##! cohort, read from the checkpoint tables and the two frozen source views.
##!
##! The port of the library half of `frozen_witnesses.py`; `frozen_witnesses.xsh` is its
##! command line. `load_corpus` reads the committed tables (the retained,
##! eligibility and inventory tables from Git at the checkpoint, the effect
##! tables beside this module) and checks every count that the accepted cohort
##! fixed. `validate_views` authenticates the original and reduced views by
##! digest and by the accepted erasure spans, `validate_frozen_candidate`
##! checks a candidate retained table against the accepted one, and
##! `witness_rows` classifies each retained site and records its source.
##!
##! A failed check is an `Error` whose message names it, as the Python
##! `ValueError` did. Each function that reads the checkout takes its root, which
##! Python found from the location of the script.

use performance.corpus.trees
use performance.corpus.tsv
use performance.corpus.typing.cohort_sites as cohort

const ONLY_DIGITS = rx"^[0-9]+$"
const ITER_CUE = rx"\b(for|while|collect|yield)\b"
const JOIN_CUE = rx"\?\?|\.\.\.|\b(?:None|null)\b"
const CONSTRUCTION_CUE = rx"\{\s*[A-Za-z_]\w*\s*:|\b(?:Some|None|Ok|Err|List|Map|Set|Bytes|Str|Int|Bool)\s*\("
const MATCH_CUE = rx"\bmatch\b"
# A call: a name that no `.` or name character precedes, then `(`.
const CALL_CUE = rx"(?:^|[^.\w])[A-Za-z]\w*\s*\("
const METHOD_CUE = rx"\.[A-Za-z_]\w*\s*\("
# An arithmetic operator that no comparison or assignment character touches.
const ARITH_CUE = rx"(?:^|[^=!<>])[-+*/%](?:[^=]|\z)"
# A member access that is not only a call: a name of two characters or more,
# or one that no `(` follows.
const FIELD_CUE = rx"\.[A-Za-z_](?:\w|[^\w\s(]|\s+[^\s(]|\s*\z)"
const INDEX_CUE = rx"\[[^\]]+\]"
const FORMAT_CUE = rx"\bf\x22"
const UNQUALIFIED_NAME = rx"^[A-Za-z_][A-Za-z0-9_]*$"
## What every witness claims, and does not.
export const WITNESS_STATUS = "in-scope; source-only; pending executable recheck; no necessity or removal claim"
## The witness table's column names.
export const WITNESS_COLUMNS = [
  "site",
  "project",
  "path",
  "line",
  "kind",
  "owner",
  "historical_retained_reason",
  "classification",
  "status",
  "witness_type",
  "witness_group",
  "witness_site",
  "original_span_bytes",
  "reduced_span_bytes",
  "annotation_bytes_utf8_escaped",
  "minimal_source_context_utf8_escaped",
  "effect_evidence",
  "source_shape",
  "effect_spelling_candidate_component",
]

## The commit whose tables are the accepted frozen cohort.
export const CHECKPOINT = "93617191c26012d89e6cfdc2a2fc0588ee69b865"
## The path of the eligibility table at the checkpoint.
export const ELIGIBILITY_PATH = "dev/" + "consolidation/typing-corpus/eligibility.tsv"
const RETAINED_PATH = "dev/" + "consolidation/typing-corpus/retained.tsv"
const INVENTORY_PATH = "dev/" + "consolidation/evidence/typing-cohort-inventory.tsv"
const INDIVIDUAL_EFFECTS_PATH = "dev/" + "consolidation/evidence/typing-corpus-host-obligations/individual-effects-sites.tsv"

## The SHA-256 digests that identify the original and the reduced source views.
export type ViewDigests = {original: Str, reduced: Str}

## The digests of the accepted views. The digest covers permission bits, so it
## names the views as a Linux checkout unpacks them: the permission bits of a
## symbolic link differ on macOS.
export const ACCEPTED_DIGESTS = ViewDigests(
  original: "e3429dcf2abe9524754a28458651443bc56523b50130268a1c1ff44c03e36899",
  reduced: "b67b498467a1dfe613573690288a8c514b9c03d0f895a4a3b20e4fd3b55968f9",
)

## The number of entries in each frozen source view.
export const EXPECTED_VIEW_ENTRIES = 14287

## Why a retained proc parameter stays: the grammar requires its type.
export const PROC_PARAMETER_REASON = "current grammar requires nondefault proc/stream parameter type"

## Why a retained proc return stays.
export const PROC_RETURN_REASON = "omitted proc return defaults to Unit; preserve explicit value-return contract"

## Why a retained effect list stays.
export const EFFECT_REASON = "retain explicit private effect set; individual lint proof does not establish joint equivalence through declared-call cycles"

## The site whose context type selects target-typed variants.
export const HOST_LINK_CONTEXT_SITE = 3209

## The revised reason of the host link context site.
export const HOST_LINK_CONTEXT_REASON = "source meaning selector: context.Context supplies the nominal family for target-typed .Linux and .X86_64 variants in proc host_link_tools"

## How the witness of a retained site is classified.
export enum Classification {
  ProcParameterContract,
  ProcReturnContract,
  EffectJointProofPending,
  EmptyMapRecordSelection,
  MapLiteralSelection,
  ReplaceOverloadControl,
  InterpolationContractPending,
  SourceContextPending,
  HistoricalDiagnosticOnlyPending,
}

## The classification's name in the witness table.
export pure classification_name(classification: Classification) -> Str {
  match classification {
    ProcParameterContract => "proc-parameter-contract"
    ProcReturnContract => "proc-return-contract"
    EffectJointProofPending => "effect-joint-proof-pending"
    EmptyMapRecordSelection => "empty-map-record-selection"
    MapLiteralSelection => "map-literal-selection"
    ReplaceOverloadControl => "replace-overload-control"
    InterpolationContractPending => "interpolation-contract-pending"
    SourceContextPending => "source-context-pending"
    HistoricalDiagnosticOnlyPending => "historical-diagnostic-only-pending"
  }
}

## What a witness needs to be rechecked.
export enum WitnessType {
  DeclarationRecheck,
  AllEffectsJoint,
  SourceMeaningControl,
  NegativeControl,
  SourceObservationContractRecheck,
  SourceShapeReview,
  DeclarationGroupRecheck,
}

## The witness type's name in the witness table.
export pure witness_type_name(witness_type: WitnessType) -> Str {
  match witness_type {
    DeclarationRecheck => "declaration-recheck"
    AllEffectsJoint => "all-202-effects-joint"
    SourceMeaningControl => "one-site-source-meaning-control"
    NegativeControl => "one-site-negative-control"
    SourceObservationContractRecheck => "source-observation-contract-recheck"
    SourceShapeReview => "source-shape-review"
    DeclarationGroupRecheck => "declaration-group-recheck"
  }
}

## The source shapes of the source-context sites and of the historical
## diagnostic groups.
export enum SourceShape {
  SchemaProjectionAndTypedCall,
  NullableBranchJoin,
  EmptyListAccumulator,
  NullableRecordStateWithLaterProducer,
  SingleVisibleVariantSpelling,
  SharedVariantSpelling,
  EnumMembershipOperands,
  CoupledParameterReturn,
  MixedStrongCues,
  IterationCollection,
  OptionalRowJoin,
  RecordVariantConstruction,
  TypedCallMethod,
  OperatorMemberIndex,
  FormatInterpolation,
  VariantMatch,
  EmptyCollectionInitializer,
  OtherTypedInitializer,
}

## The shape's name in the witness table.
export pure shape_name(shape: SourceShape) -> Str {
  match shape {
    SchemaProjectionAndTypedCall => "schema-projection-and-typed-call"
    NullableBranchJoin => "nullable-branch-join"
    EmptyListAccumulator => "empty-list-accumulator"
    NullableRecordStateWithLaterProducer => "nullable-record-state-with-later-producer"
    SingleVisibleVariantSpelling => "single-visible-variant-spelling"
    SharedVariantSpelling => "shared-variant-spelling"
    EnumMembershipOperands => "enum-membership-operands"
    CoupledParameterReturn => "coupled-parameter-return"
    MixedStrongCues => "mixed-strong-cues"
    IterationCollection => "iteration-collection"
    OptionalRowJoin => "optional-row-join"
    RecordVariantConstruction => "record-variant-construction"
    TypedCallMethod => "typed-call-method"
    OperatorMemberIndex => "operator-member-index"
    FormatInterpolation => "format-interpolation"
    VariantMatch => "variant-match"
    EmptyCollectionInitializer => "empty-collection-initializer"
    OtherTypedInitializer => "other-typed-initializer"
  }
}

## Which retained sites a witness table lists.
export enum Selection { AllSites, ProcSites, EffectSites, RemainingSites }

## The expected number of retained sites per classification.
export const EXPECTED_COUNTS: List[ClassCount] = [
  ClassCount(classification: .ProcParameterContract, count: 549),
  ClassCount(classification: .ProcReturnContract, count: 209),
  ClassCount(classification: .EffectJointProofPending, count: 202),
  ClassCount(classification: .EmptyMapRecordSelection, count: 149),
  ClassCount(classification: .MapLiteralSelection, count: 1),
  ClassCount(classification: .ReplaceOverloadControl, count: 2),
  ClassCount(classification: .InterpolationContractPending, count: 1),
  ClassCount(classification: .SourceContextPending, count: 17),
  ClassCount(classification: .HistoricalDiagnosticOnlyPending, count: 713),
]

## A classification and the number of sites it holds.
export type ClassCount = {classification: Classification, count: Int}

## The source shape of each source-context site, by site number.
export const SOURCE_CONTEXT_CLASSES: Map[SourceShape] = {
  "2483": .SchemaProjectionAndTypedCall,
  "2332": .NullableBranchJoin,
  "2543": .NullableBranchJoin,
  "3406": .NullableBranchJoin,
  "3407": .NullableBranchJoin,
  "3476": .NullableBranchJoin,
  "6436": .NullableBranchJoin,
  "6564": .NullableBranchJoin,
  "7427": .NullableBranchJoin,
  "7822": .NullableBranchJoin,
  "7823": .NullableBranchJoin,
  "2285": .EmptyListAccumulator,
  "6338": .NullableRecordStateWithLaterProducer,
  "973": .SingleVisibleVariantSpelling,
  "3914": .SharedVariantSpelling,
  "9111": .EnumMembershipOperands,
  "9112": .EnumMembershipOperands,
}

## How many source-context sites have each shape.
export const EXPECTED_SOURCE_CONTEXT_SHAPES: List[ContextCount] = [
  ContextCount(shape: .NullableBranchJoin, sites: 10),
  ContextCount(shape: .EmptyListAccumulator, sites: 1),
  ContextCount(shape: .NullableRecordStateWithLaterProducer, sites: 1),
  ContextCount(shape: .SchemaProjectionAndTypedCall, sites: 1),
  ContextCount(shape: .SingleVisibleVariantSpelling, sites: 1),
  ContextCount(shape: .SharedVariantSpelling, sites: 1),
  ContextCount(shape: .EnumMembershipOperands, sites: 2),
]

## How many historical diagnostic sites and declaration groups have each shape.
export const EXPECTED_DIAGNOSTIC_SOURCE_SHAPES: List[ShapeCount] = [
  ShapeCount(shape: .CoupledParameterReturn, sites: 330, groups: 131),
  ShapeCount(shape: .MixedStrongCues, sites: 116, groups: 89),
  ShapeCount(shape: .IterationCollection, sites: 64, groups: 40),
  ShapeCount(shape: .OptionalRowJoin, sites: 80, groups: 55),
  ShapeCount(shape: .RecordVariantConstruction, sites: 39, groups: 16),
  ShapeCount(shape: .TypedCallMethod, sites: 38, groups: 29),
  ShapeCount(shape: .OperatorMemberIndex, sites: 17, groups: 8),
  ShapeCount(shape: .FormatInterpolation, sites: 13, groups: 4),
  ShapeCount(shape: .VariantMatch, sites: 7, groups: 7),
  ShapeCount(shape: .EmptyCollectionInitializer, sites: 8, groups: 8),
  ShapeCount(shape: .OtherTypedInitializer, sites: 1, groups: 1),
]

## A source-context shape with the number of sites that have it.
export type ContextCount = {shape: SourceShape, sites: Int}

## A source shape with the number of sites and of declaration groups that have it.
export type ShapeCount = {shape: SourceShape, sites: Int, groups: Int}

## One of the four wc return annotations that a meaning selector restores.
export type WcSelector = {site: Int, owner: Str, annotation: Str}

## The wc returns whose meaning selectors the semantic candidate restores.
export const WC_RETURN_SELECTORS: List[WcSelector] = [
  WcSelector(site: 17, owner: "byte_count", annotation: "ByteCount"),
  WcSelector(site: 20, owner: "add_bytes", annotation: "ByteCount"),
  WcSelector(site: 79, owner: "count_data", annotation: "Counts"),
  WcSelector(site: 82, owner: "add_counts", annotation: "Counts"),
]

## One retained site of the frozen inventory.
export type Site = {
  site: Int,
  project: cohort.Project,
  path: Str,
  line: Int,
  kind: cohort.SiteKind,
  category: cohort.Category,
  owner: Str,
  reason: Str,
  span: cohort.Span,
  owner_span: cohort.Span,
  edit_span: cohort.Span,
}

## The effect facts of one declaration from the R6 table.
export type EffectFact = {declared: Str, effective: Str, required: Str, source_call_sites: Str}

# One row of the frozen eligibility table.
type EligibilityRow = {
  project: cohort.Project,
  path: Str,
  line: Int,
  kind: cohort.SiteKind,
  category: cohort.Category,
  owner: Str,
}

# One site row of the frozen inventory.
type InventoryRow = {
  project: cohort.Project,
  path: Str,
  kind: cohort.SiteKind,
  annotation: cohort.Span,
  owner_span: cohort.Span,
  edit: cohort.Span?,
  line: Int,
  owner: Str,
}

## The numbered sets that the checks compare, keyed by the number's text.
export type IdSet = Map[Bool]

## The frozen tables, read once: the sites in order, the eligibility rows and the
## retained reasons by site number, the sites with historical individual effect
## findings and the R6 effect facts by project, path and function.
export type Corpus = {
  sites: List[Site],
  eligibility: Map[EligibilityRow],
  retained: Map[Str],
  individual_effect_ids: IdSet,
  effect_facts: Map[EffectFact],
}

## A set of site numbers.
export pure id_set(ids: List[Int]) -> IdSet {
  var found: IdSet = {[f"{id}"]: true for id in ids}
  found
}

## Whether a site number is in a set.
export pure has(ids: IdSet, id: Int) -> Bool {
  f"{id}" in ids
}

## The numbers of a set, ascending.
export pure sorted_ids(ids: IdSet) -> List[Int] {
  [key.parse_int() ?? 0 for {key, value: _} in ids] |> sort()
}

## The key of a source file in a map of spans per file.
export pure file_key(project: cohort.Project, path: Str) -> Str {
  f"{cohort.project_name(project)}\0{path}"
}

## The text of a table at the checkpoint, read from Git without the caller's
## `GIT_*` variables (an enclosing `env` scope's too) and with replace refs off.
export proc frozen_table(root: Path, path: Str) [process, env, error] -> Result[Str, Error] {
  # XSH cannot unset a variable for one child, so env(1) removes each one.
  let unset = collect {
    for entry in env.entries() {
      if entry.name.starts_with(b"GIT_") {
        yield "-u"
        yield entry.name as Str
      }
    }
  }
  let safe = f"safe.directory={root}"
  let object = f"{CHECKPOINT}:{path}"
  let result = run.capture --bytes env @unset GIT_NO_REPLACE_OBJECTS=1 git -C $root -c $safe show $object
  guard result.status.shell_code()? == 0 else { fail f"cannot read frozen checkpoint table {path}" }
  result.stdout as Str
}

# A Python list of strings as repr writes it.
pure names_repr(names: List[Str]) -> Str {
  "[" + [f"'{name}'" for name in names].join(", ") + "]"
}

# The rows of a table with a header, by column name, as `csv.DictReader` reads
# them: blank rows are skipped, and the header must hold every required name.
pure read_rows(text: Str, required: List[Str]) -> Result[List[Map[Str]], Error] {
  let table = tsv.rows(text)?
  guard !table.is_empty() and [name for name in required if name not in table[0]].is_empty() else {
    fail f"table is missing columns: {names_repr(required |> sort())}"
  }
  let header = table[0]
  let found = collect {
    for row in table[1..] {
      continue when row.is_empty()
      guard row.len() >= header.len() else {
        fail f"table row has {row.len()} of {header.len()} fields: {row.join("\t")}"
      }
      var named = {[header[column]]: row[column] for column in range(header.len())}
      yield named
    }
  }
  found
}

# Parses a `start..end` byte span that is not empty.
pure parse_span(value: Str, field: Str) -> Result[cohort.Span, Error] {
  guard value != "-" else { fail f"missing {field} byte span" }
  let pieces = value.split("..")
  guard pieces.len() == 2 and ONLY_DIGITS.matches(pieces[0]) and ONLY_DIGITS.matches(pieces[1]) else {
    fail f"invalid {field} byte span: {value}"
  }
  let start = pieces[0] as Int
  let end = pieces[1] as Int
  guard end > start else { fail f"empty or reversed {field} byte span: {value}" }
  cohort.Span(start:, end:)
}

# The length of a span.
pure length(span: cohort.Span) -> Int {
  span.end - span.start
}

# The components of a POSIX path, as `PurePosixPath(...).parts` lists them.
pure posix_parts(path: Str) -> List[Str] {
  let found = [part for part in path.split("/") if part != "" and part != "."]
  if path.starts_with("/") { ["/", @found] } else { found }
}

# Reads the site rows of the frozen inventory.
pure parse_inventory(text: Str) -> Result[List[InventoryRow], Error] {
  let found: List[InventoryRow] = collect {
    for row in tsv.rows(text)? {
      continue when row.len() < 12 or row[0] != "site" or ! ONLY_DIGITS.matches(row[1])
      let parts = posix_parts(row[2])
      let project: cohort.Project = if "typing-cohort-xsh" in parts {
        cohort.Xsh
      } else if "typing-cohort-laputa" in parts {
        cohort.Laputa
      } else {
        fail f"inventory source path has no project root: {row[2]}"
      }
      let marker = f"typing-cohort-{cohort.project_name(project)}"
      var marker_index = 0
      for index in range(parts.len()) {
        if parts[index] == marker {
          marker_index = index
          break
        }
      }

      let relative = parts[marker_index + 1..]
      guard ! relative.is_empty() and [part for part in relative if part == ".."].is_empty() and relative[0] != "/" else {
        fail f"invalid project-relative source path: {relative.join("/")}"
      }
      let kind: cohort.SiteKind = row[3].require()?
      yield InventoryRow(
        project:,
        path: relative.join("/"),
        kind:,
        annotation: parse_span(row[5], "annotation")?,
        owner_span: parse_span(row[6], "owner")?,
        edit: if row[7] == "-" {
          null
        } else {
          parse_span(row[7], "edit")?
        },
        line: row[8] as Int,
        owner: row[10],
      )
    }
  }
  guard found.len() == cohort.SITE_COUNT else { fail f"frozen inventory has {found.len()} sites; expected {cohort.SITE_COUNT}" }
  found
}

# The key of an effect target or fact: project, path and function.
pure effect_key(project: Str, path: Str, function: Str) -> Str {
  f"{project}\0{path}\0{function}"
}

# The sites with individual effect findings, and the R6 facts of the other 60
# effect clauses, checked against the frozen effect partition.
type EffectEvidence = {individual: IdSet, facts: Map[EffectFact]}

proc load_effect_evidence(root: Path, sites: List[Site]) [fs, process, env, error] -> Result[EffectEvidence, Error] {
  let individual_rows = read_rows(frozen_table(root, INDIVIDUAL_EFFECTS_PATH)?, ["site", "project", "path", "owner"])?
  var individual: IdSet = {}
  for row in individual_rows {
    let id = row["site"] as Int
    guard !has(individual, id) else { fail "historical individual effect table contains duplicate sites" }
    individual[f"{id}"] = true
  }
  guard individual.len() == 142 else { fail f"historical individual effect table has {individual.len()} sites; expected 142" }
  for row in individual_rows {
    let id = row["site"] as Int
    let identity = f"{row["project"]}\0{row["path"]}\0{row["owner"]}"
    guard id >= 0 and id < sites.len() else { fail f"historical individual effect identity differs at site {id}" }
    let site = sites[id]
    guard identity == f"{cohort.project_name(site.project)}\0{site.path}\0{site.owner}" else {
      fail f"historical individual effect identity differs at site {id}"
    }
  }

  let targets_path = fp"{root}/dev/performance/corpus/effect-facts-targets.tsv"
  let facts_path = fp"{root}/dev/performance/corpus/effect-facts-r6.tsv"
  var target_keys: IdSet = {}
  var target_count = 0
  var lines = targets_path.read_text()?.split("\n")
  if lines[-1] == "" {
    lines = lines[..lines.len() - 1]
  }
  var line_number = 0
  for line in lines {
    line_number += 1
    let fields = line.split("\t")
    guard fields.len() == 3 else { fail f"{targets_path}:{line_number}: expected three columns" }
    target_keys[effect_key(fields[0], fields[1], fields[2])] = true
    target_count += 1
  }
  guard target_count == 60 and target_keys.len() == 60 else {
    fail f"effect target table has {target_count} unique rows; expected 60"
  }
  let fact_rows = read_rows(
    facts_path.read_text()?,
    ["project", "path", "function", "declared", "effective", "required", "source_call_sites"],
  )?
  var facts: Map[EffectFact] = {
    [effect_key(row["project"], row["path"], row["function"])]: EffectFact(
      declared: row["declared"],
      effective: row["effective"],
      required: row["required"],
      source_call_sites: row["source_call_sites"],
    )
    for row in fact_rows
  }
  guard fact_rows.len() == 60 and facts.len() == target_keys.len()
    and [key for {key, value: _} in facts if key not in target_keys].is_empty() else {
    fail "R6 effect facts do not match the frozen 60 target declarations"
  }

  let effect_ids = [site.site for site in sites if site.kind == .EffectList and site.reason == EFFECT_REASON]
  guard effect_ids.len() == 202 and [key for {key, value: _} in individual if key not in id_set(effect_ids)].is_empty() else {
    fail "historical effect rows do not match the frozen 202 clauses"
  }
  let effect_set = id_set(effect_ids)
  let fact_ids = collect {
    for site in sites {
      continue when !has(effect_set, site.site)
      let tokens = site.owner.fields()
      guard tokens.len() == 3 and tokens[0] == "proc" and tokens[2] == "effects" else {
        fail f"unexpected effect owner at site {site.site}: {site.owner}"
      }
      if effect_key(cohort.project_name(site.project), site.path, tokens[1]) in target_keys {
        yield site.site
      } else if !has(individual, site.site) {
        fail f"effect site {site.site} has no frozen source evidence"
      }
    }
  }
  let fact_set = id_set(fact_ids)
  guard fact_ids.len() == 60 and [id for id in fact_ids if has(individual, id)].is_empty()
    and fact_set.len() + individual.len() == 202 else {
    fail "the historical 142 and R6 60 evidence sets do not partition all 202 clauses"
  }
  EffectEvidence(individual:, facts:)
}

## Reads the frozen tables and checks the accepted denominators: 9,194 sites,
## 1,843 retained, 693 eligible locals and 2,190 eligible internals, and the
## partition of the 202 effect clauses into 142 and 60.
export proc load_corpus(root: Path) [fs, process, env, error] -> Result[Corpus, Error] {
  let eligibility_rows = read_rows(
    frozen_table(root, ELIGIBILITY_PATH)?,
    ["site", "project", "path", "line", "kind", "category", "owner"],
  )?
  let retained_rows = read_rows(frozen_table(root, RETAINED_PATH)?, ["site", "reason"])?
  guard eligibility_rows.len() == 9194 and retained_rows.len() == 1843 else {
    fail "frozen eligibility or retained-site count changed"
  }
  var eligibility: Map[EligibilityRow] = {}
  let eligible_numbers = collect {
    for row in eligibility_rows {
      let id = row["site"] as Int
      guard f"{id}" not in eligibility else { fail "frozen site tables contain duplicate site identities" }
      let project: cohort.Project = row["project"].require()?
      let kind: cohort.SiteKind = row["kind"].require()?
      let category: cohort.Category = row["category"].require()?
      eligibility[f"{id}"] = EligibilityRow(
        project:,
        path: row["path"],
        line: row["line"] as Int,
        kind:,
        category:,
        owner: row["owner"],
      )
      yield id
    }
  }
  var retained: Map[Str] = {}
  for row in retained_rows {
    let id = row["site"] as Int
    guard f"{id}" not in retained else { fail "frozen site tables contain duplicate site identities" }
    retained[f"{id}"] = row["reason"]
  }
  guard (eligible_numbers |> sort()) == [id for id in range(9194)] else {
    fail "frozen eligibility site identities are not contiguous from zero"
  }

  let inventory = parse_inventory(frozen_table(root, INVENTORY_PATH)?)?
  guard inventory.len() == eligibility.len() else { fail "frozen inventory and eligibility counts differ" }
  let sites: List[Site] = collect {
    for id in range(inventory.len()) {
      let values = inventory[id]
      let row = eligibility[f"{id}"]
      guard row.project == values.project and row.path == values.path and row.kind == values.kind
        and row.line == values.line and row.owner == values.owner else {
        fail f"inventory identity differs from frozen eligibility at site {id}"
      }
      yield Site(
        site: id,
        project: values.project,
        path: values.path,
        line: values.line,
        kind: values.kind,
        category: row.category,
        owner: values.owner,
        reason: retained.get(f"{id}") ?? "",
        span: values.annotation,
        owner_span: values.owner_span,
        edit_span: values.edit ?? cohort.Span(start: 0, end: 0),
      )
    }
  }
  for {key, value: _} in retained {
    guard key in eligibility else { fail "retained table names a site outside the frozen inventory" }
    let category = eligibility[key].category
    guard category == .EligibleLocal or category == .EligibleInternal else {
      fail f"retained site {key} is outside the frozen eligible denominator"
    }
  }
  guard [site for site in sites if site.category == .EligibleLocal].len() == 693 else { fail "frozen local denominator changed" }
  guard [site for site in sites if site.category == .EligibleInternal].len() == 2190 else { fail "frozen internal denominator changed" }
  let evidence = load_effect_evidence(root, sites)?
  Corpus(sites:, eligibility:, retained:, individual_effect_ids: evidence.individual, effect_facts: evidence.facts)
}

## The project directory of a source view, which must be a real directory below
## a real view root.
export proc project_root(view_root: Path, project: cohort.Project) [fs, error] -> Result[Path, Error] {
  let root = view_root
  guard root.is_symlink()? == false and root.is_dir() else { fail f"source view root must be a real directory: {root}" }
  let directory = fp"{root}/{cohort.project_name(project)}"
  guard directory.is_symlink()? == false and directory.is_dir() else {
    fail f"project source root must be a real directory: {directory}"
  }
  directory
}

## The name, entry count and digest of a source view.
export proc source_view_digest(view_root: Path) [fs, error] -> Result[trees.ViewDigest, Error] {
  trees.view_digest(view_root)
}

## Fails unless the view's name, entry count and digest are the expected ones.
export proc verify_view_digest(view_root: Path, expected: trees.ViewDigest) [fs, error] -> Result[Unit, Error] {
  let found = source_view_digest(view_root)?
  guard found.name == expected.name and found.count == expected.count and found.digest == expected.digest else {
    fail f"{expected.name} source view does not match the accepted 1,040-edit digest"
  }
}

# The retained rows by site, which must be two non-empty fields with a numeric
# site, one row per site.
pure retained_rows_by_site(rows: List[List[Str]], source_name: Str) -> Result[Map[List[Str]], Error] {
  var found: Map[List[Str]] = {}
  for row in rows {
    guard row.len() == 2 and ONLY_DIGITS.matches(row[0]) and row[1] != "" else {
      fail f"invalid retained row in {source_name}: {names_repr(row)}"
    }
    let id = row[0] as Int
    guard f"{id}" not in found else { fail f"duplicate retained site {id} in {source_name}" }
    found[f"{id}"] = row
  }
  found
}

# The reason of a restored wc meaning selector.
pure meaning_selector_reason(selector: WcSelector) -> Str {
  f"source meaning selector: {selector.annotation} UInt fields and return schema in pure {selector.owner}"
}

# The wc selector of a site number, if it is one.
pure wc_selector(id: Int) -> WcSelector? {
  for selector in WC_RETURN_SELECTORS {
    return selector when selector.site == id
  }
  null
}

# The text of the annotation, owner and its line at the site, with the source.
type SiteBytes = {source: Bytes, annotation: Bytes, owner: Bytes, context: Bytes}

# The occurrences of `needle` in `data`, not overlapping, as `bytes.count`.
pure occurrences(data: Bytes, needle: Bytes) -> Int {
  var count = 0
  var at = 0
  while true {
    guard let found = data.find(needle, at) else { break }
    count += 1
    at = found + needle.len()
  }
  count
}

# Whether `data` holds `needle`.
pure holds(data: Bytes, needle: Bytes) -> Bool {
  data.find(needle) != null
}

# The newlines in the first `offset` bytes, plus one: the line of the offset.
pure line_at(source: Bytes, offset: Int) -> Int {
  let prefix = source[..offset]
  if prefix.is_empty() {
    1
  } else if prefix.ends_with(b"\n") {
    prefix.count_lines() + 1
  } else {
    prefix.count_lines()
  }
}

## A source file below a view: the path must be project-relative, hold no `..`
## or empty component and cross no symbolic link, and name a regular file.
export proc safe_source_file(view_root: Path, project: cohort.Project, relative: Str) [fs, error] -> Result[Path, Error] {
  let base = project_root(view_root, project)?
  let parts = relative.split("/")
  guard !relative.starts_with("/") and relative != "" and [part for part in parts if part == "" or part == "." or part == ".."].is_empty() else {
    fail f"source path is not project-relative: {relative}"
  }
  var path = base
  for index in range(parts.len()) {
    path = fp"{path}/{parts[index]}"
    let entry = try { fs.stat(path, follow_symlinks: false)? }
    guard entry is Ok(_) else { fail f"source path is unavailable: {path}" }
    if path.is_symlink() {
      fail f"source file path contains a symlink: {path}"
    }
    if index < parts.len() - 1 and !path.is_dir() {
      fail f"source path parent is not a directory: {path}"
    }
    if index == parts.len() - 1 and !path.is_file() {
      fail f"source path is not a regular file: {path}"
    }
  }
  path
}

# How many neighbouring pairs a list of `count` items has.
pure adjacent_pairs(count: Int) -> Int {
  if count > 1 { count - 1 } else { 0 }
}

# The spans in order of position.
pure by_position(spans: List[cohort.Span]) -> List[cohort.Span] {
  spans |> sort-by { |span| span.start * 4294967296 + span.end }
}

## The eligible, unretained sites' edit spans for each file, which must not
## overlap and must total the accepted 1,040 removals.
export pure spans_by_file(sites: List[Site], eligible_ids: IdSet, retained_ids: IdSet) -> Result[Map[List[cohort.Span]], Error] {
  var removed: Map[List[cohort.Span]] = {}
  var total = 0
  for site in sites {
    continue when !has(eligible_ids, site.site) or has(retained_ids, site.site)
    guard length(site.edit_span) != 0 else { fail f"removed site {site.site} has no edit span" }
    let key = file_key(site.project, site.path)
    removed[key] = (removed.get(key) ?? []) + [site.edit_span]
    total += 1
  }
  for {key, value: found} in removed {
    let ordered = by_position(found)
    for index in range(adjacent_pairs(ordered.len())) {
      guard ordered[index].end <= ordered[index + 1].start else {
        let parts = key.split("\0")
        fail f"accepted removal spans overlap in {parts[0]}:{parts[1]}"
      }
    }
  }
  guard total == 1040 else { fail "accepted source view does not contain the frozen 1,040-removal set" }
  removed
}

## Erases byte spans from a source; the spans must not overlap and must lie in it.
export pure erase_spans(source: Bytes, spans: List[cohort.Span]) -> Result[Bytes, Error] {
  let ordered = spans |> sort-by(desc: true) { |span| span.start * 4294967296 + span.end }
  for index in range(adjacent_pairs(ordered.len())) {
    guard !(ordered[index].start < ordered[index + 1].end) else { fail "source edit spans overlap" }
  }
  var result = source
  for span in ordered {
    guard span.end <= result.len() else { fail "source edit span is outside its source file" }
    result = cohort.erase(result, span.start, span.end)
  }
  result
}

## The bytes that the accepted spans erased before `offset`.
export pure bytes_before(spans: List[cohort.Span], offset: Int) -> Int {
  var total = 0
  for span in spans {
    total += length(span) when span.end <= offset
  }
  total
}

# The sites that the accepted cohort could erase.
pure eligible_ids_of(eligibility: Map[EligibilityRow]) -> IdSet {
  var found: IdSet = {}
  for {key, value: row} in eligibility {
    found[key] = true when row.category == .EligibleLocal or row.category == .EligibleInternal
  }
  found
}

# The removed spans of one project, by the file's path in the view.
pure project_removals(removed: Map[List[cohort.Span]], project: cohort.Project) -> Map[List[cohort.Span]] {
  var found: Map[List[cohort.Span]] = {}
  for {key, value: spans} in removed {
    let parts = key.split("\0")
    found[parts[1]] = spans when parts[0] == cohort.project_name(project)
  }
  found
}

## Checks the original and reduced views of `views_root`: both are real
## directories with the expected digests, both hold the same paths with the same
## metadata, and each reduced file is its original with exactly the accepted
## erasure spans removed.
export proc validate_views(views_root: Path, corpus: Corpus, digests: ViewDigests) [fs, error] -> Result[Unit, Error] {
  let original_root = fp"{views_root}/original"
  let reduced_root = fp"{views_root}/reduced-1040"
  for view in [original_root, reduced_root] {
    guard view.is_symlink()? == false and view.is_dir() else { fail f"expected immutable source view directory: {view}" }
    for project in [cohort.Xsh, cohort.Laputa] {
      let _ = project_root(view, project)?
    }
  }
  verify_view_digest(original_root, trees.ViewDigest(name: "original", count: EXPECTED_VIEW_ENTRIES, digest: digests.original))
  verify_view_digest(reduced_root, trees.ViewDigest(name: "reduced-1040", count: EXPECTED_VIEW_ENTRIES, digest: digests.reduced))

  let eligible_ids = eligible_ids_of(corpus.eligibility)
  let retained_ids = id_set([key.parse_int() ?? 0 for {key, value: _} in corpus.retained])
  guard eligible_ids.len() == 2883 and eligible_ids.len() - retained_ids.len() == 1040 else {
    fail "frozen eligible and retained counts no longer describe 1,040 removals"
  }
  let removed = spans_by_file(corpus.sites, eligible_ids, retained_ids)?

  for project in [cohort.Xsh, cohort.Laputa] {
    let name = cohort.project_name(project)
    let original_project = project_root(original_root, project)?
    let reduced_project = project_root(reduced_root, project)?
    let original_entries = trees.entries(original_project)?
    let reduced_entries = trees.entries(reduced_project)?
    guard original_entries.len() == reduced_entries.len()
      and [key for {key, value: _} in original_entries if key not in reduced_entries].is_empty() else {
      fail f"{name} source views contain different paths"
    }
    let removed_paths = project_removals(removed, project)
    for relative in trees.path_order([key for {key, value: _} in original_entries]) {
      let left_entry = original_entries[relative]
      let right_entry = reduced_entries[relative]
      guard trees.same_identity(left_entry, right_entry) else { fail f"source view metadata differs at {name}:{relative}" }
      continue when left_entry.kind != .File
      let spans = removed_paths.get(relative) ?? []
      let expected_size = left_entry.size - bytes_before(spans, left_entry.size + 1)
      guard right_entry.size == expected_size else { fail f"source view size differs from accepted spans at {name}:{relative}" }
      let left = fp"{original_project}/{relative}".read_bytes()?
      let right = fp"{reduced_project}/{relative}".read_bytes()?
      if !spans.is_empty() {
        guard right == erase_spans(left, spans)? else { fail f"source bytes differ from accepted spans at {name}:{relative}" }
      } else {
        guard left == right else { fail f"unselected source bytes differ at {name}:{relative}" }
      }
    }
  }
}

## Reads a site's annotation, owner and the owner's text through the end of the
## annotation's line, after checking that the frozen spans and line number
## describe this source.
export proc exact_site_bytes(view_root: Path, site: Site) [fs, error] -> Result[SiteBytes, Error] {
  let path = safe_source_file(view_root, site.project, site.path)?
  let source = path.read_bytes()?
  let name = cohort.project_name(site.project)
  guard site.span.end <= source.len() and site.owner_span.end <= source.len() else {
    fail f"source span is outside {name}:{site.path} at site {site.site}"
  }
  guard line_at(source, site.span.start) == site.line else { fail f"source line differs at frozen site {site.site}" }
  guard site.owner_span.start <= site.span.start and site.span.start < site.span.end and site.span.end <= site.owner_span.end else {
    fail f"site {site.site} falls outside its frozen owner span"
  }
  guard site.edit_span.end == 0 or (site.edit_span.start <= site.span.start and site.span.start < site.span.end and site.span.end <= site.edit_span.end) else {
    fail f"site {site.site} falls outside its edit span"
  }
  let annotation = source[site.span.start..site.span.end]
  let owner = source[site.owner_span.start..site.owner_span.end]
  guard !annotation.is_empty() and !owner.is_empty() else { fail f"site {site.site} has empty source evidence" }
  let line_end = source.find(b"\n", site.span.end) ?? source.len()
  SiteBytes(source:, annotation:, owner:, context: source[site.owner_span.start..line_end])
}

## Where a retained annotation lies in the reduced view, after checking that
## its bytes and its owner's survive the accepted erasures.
export pure reduced_site_bytes(site: Site, original: Bytes, reduced: Bytes, removed_spans: Map[List[cohort.Span]]) -> Result[cohort.Span, Error] {
  let file_spans = removed_spans.get(file_key(site.project, site.path)) ?? []
  for span in file_spans {
    guard !(span.start < site.span.end and site.span.start < span.end) else {
      fail f"retained annotation overlaps an accepted removal at site {site.site}"
    }
  }
  let original_annotation = original[site.span.start..site.span.end]
  let reduced_start = site.span.start - bytes_before(file_spans, site.span.start)
  guard reduced[reduced_start..reduced_start + original_annotation.len()] == original_annotation else {
    fail f"retained annotation bytes changed in the reduced view at site {site.site}"
  }
  let owner_spans = [
    cohort.Span(start: span.start - site.owner_span.start, end: span.end - site.owner_span.start)
    for span in file_spans
    if site.owner_span.start <= span.start and span.end <= site.owner_span.end
  ]
  let owner_overlaps = [span for span in file_spans if span.start < site.owner_span.end and site.owner_span.start < span.end]
  guard owner_spans.len() == owner_overlaps.len() else { fail f"an accepted removal crosses the owner boundary at site {site.site}" }
  let expected_owner = erase_spans(original[site.owner_span.start..site.owner_span.end], owner_spans)?
  let reduced_owner_start = site.owner_span.start - bytes_before(file_spans, site.owner_span.start)
  guard reduced[reduced_owner_start..reduced_owner_start + expected_owner.len()] == expected_owner else {
    fail f"owner source bytes changed in the reduced view at site {site.site}"
  }
  cohort.Span(start: reduced_start, end: reduced_start + original_annotation.len())
}

## What a retained site's source proves: its classification and what its
## recheck needs.
export type Classified = {classification: Classification, witness_type: WitnessType}

# The text of `data` after its first occurrence of `needle`, if it has one occurrence.
pure after_single(data: Bytes, needle: Bytes) -> Bytes? {
  guard occurrences(data, needle) == 1 else { return null }
  guard let at = data.find(needle) else { return null }
  data[at + needle.len()..]
}

## Classifies a retained site from its reason, kind and source, refusing a
## site whose frozen source meaning has changed.
export pure classification(site: Site, annotation: Bytes, owner: Bytes) -> Result[Classified, Error] {
  if site.reason == PROC_PARAMETER_REASON {
    guard site.kind == .ParameterType and site.owner.starts_with("proc ") else {
      fail f"unexpected Proc parameter contract at site {site.site}"
    }
    return Classified(.ProcParameterContract, .DeclarationRecheck)
  }
  if site.reason == PROC_RETURN_REASON {
    guard site.kind == .ReturnType and site.owner.starts_with("proc ") else {
      fail f"unexpected Proc return contract at site {site.site}"
    }
    return Classified(.ProcReturnContract, .DeclarationRecheck)
  }
  if site.kind == .EffectList and site.reason == EFFECT_REASON {
    return Classified(.EffectJointProofPending, .AllEffectsJoint)
  }
  if site.site == 3598 {
    let initializer = (after_single(owner, annotation) ?? b"").trim()
    guard annotation.trim() == b"Map[Str]" and holds(owner, b"fence_labels") and initializer.starts_with(b"= {")
      and initializer.ends_with(b"}") and !initializer[3..initializer.len() - 1].trim().is_empty() else {
      fail "frozen nonempty Map selector at site 3598 changed"
    }
    return Classified(.MapLiteralSelection, .SourceMeaningControl)
  }
  if site.kind == .LocalType and annotation.starts_with(b"Map[") {
    if let suffix = after_single(owner, annotation) {
      if suffix.trim() == b"= {}" {
        return Classified(.EmptyMapRecordSelection, .SourceMeaningControl)
      }
    }
  }
  if site.site == 3599 or site.site == 3665 {
    guard annotation.trim() == b"Str" and holds(owner, b".replace(") else {
      fail f"frozen ambiguous replace control changed at site {site.site}"
    }
    return Classified(.ReplaceOverloadControl, .NegativeControl)
  }
  if site.site == 2850 {
    guard holds(owner, b"{field}") and holds(owner, b"meminfo.") else { fail "frozen interpolation-only input at site 2850 changed" }
    return Classified(.InterpolationContractPending, .SourceObservationContractRecheck)
  }
  if f"{site.site}" in SOURCE_CONTEXT_CLASSES {
    return Classified(.SourceContextPending, .SourceShapeReview)
  }
  if site.reason.starts_with("joint check check.") {
    return Classified(.HistoricalDiagnosticOnlyPending, .DeclarationGroupRecheck)
  }
  fail f"no frozen source classification for retained site {site.site}"
}

## The declaration that a site belongs to: its project, path, and the keyword
## and name of its owner (or the whole owner when it is not a declaration).
export pure declaration_key(site: Site) -> Str {
  let tokens = site.owner.fields()
  let name = cohort.project_name(site.project)
  if !tokens.is_empty() and tokens[0] in ["pure", "proc", "stream"] and tokens.len() > 1 {
    f"{name}:{site.path}:{tokens[0]} {tokens[1]}"
  } else {
    f"{name}:{site.path}:{site.owner}"
  }
}

# The source cues that decide a historical diagnostic group's shape.
enum Cue { Iter, Join, Construction, MatchCue, CallCue, Method, Arith, Field, Index, Format }

# The cues that the body of a declaration holds.
pure cues(body: Str) -> List[Cue] {
  var found: List[Cue] = []
  found += [Iter] when ITER_CUE.matches(body)
  found += [Join] when JOIN_CUE.matches(body)
  found += [Construction] when CONSTRUCTION_CUE.matches(body)
  found += [MatchCue] when MATCH_CUE.matches(body)
  found += [CallCue] when CALL_CUE.matches(body)
  found += [Method] when METHOD_CUE.matches(body)
  found += [Arith] when ARITH_CUE.matches(body)
  found += [Field] when FIELD_CUE.matches(body)
  found += [Index] when INDEX_CUE.matches(body)
  found += [Format] when FORMAT_CUE.matches(body)
  found
}

## The source shape of a historical diagnostic group, from the strongest cue in
## its owner's body: a declaration holding both a parameter and a return site
## is coupled; two strong cues are mixed; one decides; then calls, operators,
## formats and the initializer of a local.
export pure historical_source_shape(site: Site, owner: Bytes, declaration_kinds: List[cohort.SiteKind]) -> Result[SourceShape, Error] {
  let declaration = site.owner.starts_with("pure ") or site.owner.starts_with("proc ") or site.owner.starts_with("stream ")
  let separator = if declaration { b"{" } else { b"=" }
  let body_bytes = if let at = owner.find(separator) { owner[at + 1..] } else { owner }
  let body = body_bytes as Str
  let found = cues(body)
  let strong = [cue for cue in found if cue == Iter or cue == Join or cue == Construction or cue == MatchCue]
  if cohort.ParameterType in declaration_kinds and cohort.ReturnType in declaration_kinds {
    return CoupledParameterReturn
  }
  return MixedStrongCues when strong.len() > 1
  if !strong.is_empty() {
    return match strong[0] {
      Iter => IterationCollection
      Join => OptionalRowJoin
      Construction => RecordVariantConstruction
      else => VariantMatch
    }
  }
  return TypedCallMethod when CallCue in found or Method in found
  return OperatorMemberIndex when Arith in found or Field in found or Index in found
  return FormatInterpolation when Format in found
  if cohort.LocalType in declaration_kinds {
    return if body_bytes.trim() == b"[]" { EmptyCollectionInitializer } else { OtherTypedInitializer }
  }
  fail f"historical site {site.site} has no source-shape cue"
}

## The lexical grouping of an effect clause: in a component of declarations that
## call each other by an unqualified name, with a source fact but no such call,
## or known to lint only.
export enum EffectComponent { Lexical(Int), NoSpellingCandidate, OutgoingSpellingsUnavailable }

## The component's label in the witness table.
export pure effect_component_name(component: EffectComponent) -> Str {
  match component {
    Lexical(first) => f"lexical-candidate-component:{first}"
    NoSpellingCandidate => "source-fact-no-spelling-candidate"
    OutgoingSpellingsUnavailable => "lint-only-outgoing-spellings-unavailable"
  }
}

## The components of the candidate call graph over the retained effect clauses:
## each clause's component, the unique caller-callee pairs (as `caller:callee`
## keys) and how many components have each size.
export type EffectComponents = {labels: Map[EffectComponent], pairs: IdSet, sizes: Map[Int]}

## Builds the graph of source-fact calls between the retained effect clauses of
## one file, and checks the accepted shape: 202 clauses, 60 facts, 42 pairs and
## components of sizes 1 (157), 2 (4), 3, 9 and 25.
export pure effect_spelling_candidate_components(sites: List[Site], retained: Map[Str], effect_facts: Map[EffectFact]) -> Result[EffectComponents, Error] {
  let effect_sites = [site for site in sites if f"{site.site}" in retained and site.kind == .EffectList and site.reason == EFFECT_REASON]
  var site_by_target: Map[Int] = {}
  var targets_by_file_and_name: Map[List[Int]] = {}
  var function_of: Map[Str] = {}
  for site in effect_sites {
    let tokens = site.owner.fields()
    let key = effect_key(cohort.project_name(site.project), site.path, tokens[1])
    guard key not in site_by_target else { fail f"duplicate effect target source site: {key}" }
    site_by_target[key] = site.site
    targets_by_file_and_name[key] = [@targets_by_file_and_name.get(key) ?? [], site.site]
    function_of[f"{site.site}"] = key
  }
  var adjacency: Map[IdSet] = {[f"{site.site}"]: {} for site in effect_sites}
  var pairs: IdSet = {}
  for {key, value: fact} in effect_facts {
    guard key in site_by_target else { fail f"effect fact has no retained source site: {key}" }
    let caller_site = site_by_target[key]
    let parts = key.split("\0")
    for call in fact.source_call_sites.split(";") {
      let pieces = call.split(":")
      continue when pieces.len() < 2
      let callee = pieces[1..].join(":")
      continue when !UNQUALIFIED_NAME.matches(callee)
      let targets = targets_by_file_and_name.get(effect_key(parts[0], parts[1], callee)) ?? []
      continue when targets.len() != 1
      let callee_site = targets[0]
      continue when caller_site == callee_site
      pairs[f"{caller_site}:{callee_site}"] = true
      var forward = adjacency[f"{caller_site}"]
      forward[f"{callee_site}"] = true
      adjacency[f"{caller_site}"] = forward
      var backward = adjacency[f"{callee_site}"]
      backward[f"{caller_site}"] = true
      adjacency[f"{callee_site}"] = backward
    }
  }

  var labels: Map[EffectComponent] = {}
  var sizes: Map[Int] = {}
  var visited: IdSet = {}
  for start in sorted_ids(id_set([key.parse_int() ?? 0 for {key, value: _} in adjacency])) {
    continue when has(visited, start)
    var component = []
    var pending = [start]
    visited[f"{start}"] = true
    var cursor = 0
    while cursor < pending.len() {
      let current = pending[cursor]
      cursor += 1
      component += [current]
      for {key: neighbor, value: _} in adjacency[f"{current}"] {
        if neighbor not in visited {
          visited[neighbor] = true
          pending += [neighbor.parse_int() ?? 0]
        }
      }
    }
    sizes[f"{component.len()}"] = (sizes.get(f"{component.len()}") ?? 0) + 1
    if component.len() > 1 {
      let first = component |> sort() |> take(1)
      for member in component {
        labels[f"{member}"] = Lexical(first[0])
      }
    } else {
      labels[f"{start}"] = if function_of[f"{start}"] in effect_facts { NoSpellingCandidate } else { OutgoingSpellingsUnavailable }
    }
  }
  guard effect_sites.len() == 202 and effect_facts.len() == 60 else {
    fail "effect spelling graph no longer covers the frozen 202 sites and 60 fact rows"
  }
  let expected: Map[Int] = {"1": 157, "2": 4, "3": 1, "9": 1, "25": 1}
  guard pairs.len() == 42 and sizes == expected else {
    fail f"effect spelling graph changed: {pairs.len()} pairs, {json.encode(sizes)?} components"
  }
  EffectComponents(labels:, pairs:, sizes:)
}

# Source bytes as one table cell: backslash, tab, return and newline escaped.
pure format_bytes(value: Bytes) -> Result[Str, Error] {
  (value as Str)
    .replace("\\", with: "\\\\")
    .replace("\t", with: "\\t")
    .replace("\r", with: "\\r")
    .replace("\n", with: "\\n")
}

## One retained site's witness: where its annotation lies in both views and how
## the frozen source classifies it. `source_shape` and `effect_component` are null
## where the classification has none.
export type Witness = {
  site: Int,
  project: cohort.Project,
  path: Str,
  line: Int,
  kind: cohort.SiteKind,
  owner: Str,
  reason: Str,
  classification: Classification,
  witness_type: WitnessType,
  group: Str,
  original_span: cohort.Span,
  reduced_span: cohort.Span,
  annotation: Str,
  context: Str,
  effect_evidence: Str,
  source_shape: SourceShape?,
  effect_component: EffectComponent?,
}

# A Python dict of counts as repr writes it, in the order given.
pure counts_repr(names: List[Str], counts: Map[Int]) -> Str {
  "{" + [f"'{name}': {counts[name]}" for name in names].join(", ") + "}"
}

# The text of a span as `start..end`.
pure span_text(span: cohort.Span) -> Str {
  f"{span.start}..{span.end}"
}

## Describes every retained site of the frozen views, after checking that the
## classification, source-shape and effect partitions are the accepted ones.
## `selection` keeps all rows, the proc contracts, the effect clauses or the rest.
export proc witness_rows(views_root: Path, corpus: Corpus, selection: Selection) [fs, error] -> Result[List[Witness], Error] {
  let original_root = fp"{views_root}/original"
  let reduced_root = fp"{views_root}/reduced-1040"
  let eligible_ids = eligible_ids_of(corpus.eligibility)
  let retained_ids = id_set([key.parse_int() ?? 0 for {key, value: _} in corpus.retained])
  let removed = spans_by_file(corpus.sites, eligible_ids, retained_ids)?
  let components = effect_spelling_candidate_components(corpus.sites, corpus.retained, corpus.effect_facts)?
  var diagnostic_kinds: Map[List[cohort.SiteKind]] = {}
  var diagnostic_owners: Map[Bytes] = {}
  var first_in_group: Map[Site] = {}
  let rows: List[Witness] = collect {
    for site in corpus.sites {
      continue when ! has(retained_ids, site.site)
      let found = exact_site_bytes(original_root, site)?
      let reduced = safe_source_file(reduced_root, site.project, site.path)?.read_bytes()?
      let reduced_span = reduced_site_bytes(site, found.source, reduced, removed)?
      let classified = classification(site, found.annotation, found.owner)?
      var effect_evidence = ""
      var group = declaration_key(site)
      if classified.classification == .EffectJointProofPending {
        let tokens = site.owner.fields()
        if has(corpus.individual_effect_ids, site.site) {
          effect_evidence = "historical individual lint finding; not a joint proof"
        } else {
          let fact = corpus.effect_facts[effect_key(cohort.project_name(site.project), site.path, tokens[1])]
          effect_evidence = f"R6 declared={fact.declared}; effective={fact.effective}; required={fact.required}; calls={fact.source_call_sites}"
        }

        group = "all-202-effect-clauses"
      }

      let declaration = declaration_key(site)
      if declaration not in first_in_group {
        first_in_group[declaration] = site
      }

      if classified.classification == .HistoricalDiagnosticOnlyPending {
        let known = diagnostic_kinds.get(group) ?? []
        if site.kind not in known {
          diagnostic_kinds[group] = known + [site.kind]
        }

        diagnostic_owners[group] = found.owner
      }

      yield Witness(
        site: site.site,
        project: site.project,
        path: site.path,
        line: site.line,
        kind: site.kind,
        owner: site.owner,
        reason: site.reason,
        ...classified,
        group:,
        original_span: site.span,
        reduced_span:,
        annotation: format_bytes(found.annotation)?,
        context: format_bytes(found.context)?,
        effect_evidence:,
        source_shape: if f"{site.site}" in SOURCE_CONTEXT_CLASSES {
          SOURCE_CONTEXT_CLASSES[f"{site.site}"]
        } else {
          null
        },
        effect_component: if classified.classification == .EffectJointProofPending {
          components.labels[f"{site.site}"]
        } else {
          null
        },
      )
    }
  }

  var diagnostic_shapes: Map[SourceShape] = {
    group: historical_source_shape(first_in_group[group], owner, diagnostic_kinds[group])?
    for {key: group, value: owner} in diagnostic_owners
  }
  var diagnostic_sites: Map[Int] = {}
  var diagnostic_groups: Map[IdSet] = {}
  var context_sites: Map[Int] = {}
  for row in rows {
    if row.classification == .HistoricalDiagnosticOnlyPending {
      let name = shape_name(diagnostic_shapes[row.group])
      diagnostic_sites[name] = (diagnostic_sites.get(name) ?? 0) + 1
      var groups = diagnostic_groups.get(name) ?? {}
      groups[row.group] = true
      diagnostic_groups[name] = groups
    } else if row.classification == .SourceContextPending {
      if let shape = row.source_shape {
        context_sites[shape_name(shape)] = (context_sites.get(shape_name(shape)) ?? 0) + 1
      }
    }
  }
  for expected in EXPECTED_DIAGNOSTIC_SOURCE_SHAPES {
    let name = shape_name(expected.shape)
    guard (diagnostic_sites.get(name) ?? 0) == expected.sites and (diagnostic_groups.get(name) ?? {}).len() == expected.groups else {
      fail f"historical source-shape partition changed: {json.encode(diagnostic_sites)?}"
    }
  }
  var expected_context = {
    [shape_name(expected.shape)]: expected.sites
    for expected in EXPECTED_SOURCE_CONTEXT_SHAPES
  }
  guard context_sites == expected_context else { fail f"source-context shape partition changed: {json.encode(context_sites)?}" }

  var counts: Map[Int] = {}
  let seen = collect {
    for row in rows {
      let name = classification_name(row.classification)
      yield name when name not in counts
      counts[name] = (counts.get(name) ?? 0) + 1
    }
  }
  var expected_counts = {
    [classification_name(expected.classification)]: expected.count
    for expected in EXPECTED_COUNTS
  }
  guard counts == expected_counts else { fail f"frozen classifications changed: {counts_repr(seen, counts)}" }

  let selected: List[Witness] = collect {
    for row in rows {
      let contract = row.classification == .ProcParameterContract or row.classification == .ProcReturnContract
      let effects = row.classification == .EffectJointProofPending
      let keep = match selection {
        AllSites => true
        ProcSites => contract
        EffectSites => effects
        RemainingSites => !contract and !effects
      }
      var shaped = row
      if row.classification == .HistoricalDiagnosticOnlyPending {
        shaped = {...row, source_shape: diagnostic_shapes[row.group]}
      }
      yield shaped when keep
    }
  }
  selected
}

## A witness as the cells of its table row.
export pure witness_cells(row: Witness) -> List[Str] {
  [
    f"{row.site}",
    cohort.project_name(row.project),
    row.path,
    f"{row.line}",
    cohort.kind_name(row.kind),
    row.owner,
    row.reason,
    classification_name(row.classification),
    WITNESS_STATUS,
    witness_type_name(row.witness_type),
    row.group,
    f"site:{row.site}",
    span_text(row.original_span),
    span_text(row.reduced_span),
    row.annotation,
    row.context,
    row.effect_evidence,
    if let shape = row.source_shape { shape_name(shape) } else { "" },
    if let component = row.effect_component { effect_component_name(component) } else { "" },
  ]
}

## The witness table of a selection, with its header, as the text that
## `frozen_witnesses.py` printed.
export pure witness_table(rows: List[Witness]) -> Str {
  tsv.render([WITNESS_COLUMNS, @[witness_cells(row) for row in rows]])
}

## Authenticates the frozen host link context selector: site 3209 must be
## the `context.Context` parameter of `proc host_link_tools` in `dev/docker.xsh`.
export proc host_link_context_selector_reason(original: Path, site: Site) [fs, error] -> Result[Str, Error] {
  let found = exact_site_bytes(original, site)?
  guard site.site == HOST_LINK_CONTEXT_SITE and site.project == .Xsh and site.path == "dev/docker.xsh"
    and site.kind == .ParameterType and site.category == .EligibleInternal
    and site.owner == "proc host_link_tools parameter ctx" and site.reason == PROC_PARAMETER_REASON
    and found.annotation == b"context.Context" else {
    fail f"nominal context meaning selector differs from frozen source at site {site.site}"
  }
  HOST_LINK_CONTEXT_REASON
}

## The retained sites whose reason is a proc parameter or return contract.
export pure proc_contract_sites(sites: List[Site], retained: Map[Str]) -> IdSet {
  id_set([site.site for site in sites if f"{site.site}" in retained and (site.reason == PROC_PARAMETER_REASON or site.reason == PROC_RETURN_REASON)])
}

## The retained effect-list sites that keep the joint effect reason.
export pure effect_clause_sites(sites: List[Site], retained: Map[Str]) -> IdSet {
  id_set([site.site for site in sites if f"{site.site}" in retained and site.kind == .EffectList and site.reason == EFFECT_REASON])
}

## The retained table that restores the four wc meaning selectors and the host
## link context selector and drops every proc contract but the plain returns
## and all 202 joint effect clauses; it is checked against the accepted table.
export proc semantic_joint_candidate_rows(views_root: Path, corpus: Corpus) [fs, error] -> Result[List[List[Str]], Error] {
  let original = fp"{views_root}/original"
  let proc_sites = proc_contract_sites(corpus.sites, corpus.retained)
  let effect_sites = effect_clause_sites(corpus.sites, corpus.retained)
  var plain_returns: IdSet = {}
  for site in corpus.sites {
    continue when f"{site.site}" not in corpus.retained or site.reason != PROC_RETURN_REASON
    let found = exact_site_bytes(original, site)?
    if !rx"^Result\s*\[".matches(found.annotation as Str) {
      plain_returns[f"{site.site}"] = true
    }
  }
  guard proc_sites.len() == 758 and effect_sites.len() == 202 and plain_returns.len() == 39 else {
    fail "semantic candidate does not preserve the frozen Proc and effect partition"
  }
  var rows: Map[List[Str]] = {}
  for {key, value: reason} in corpus.retained {
    let dropped = (key in proc_sites and key not in plain_returns) or key in effect_sites
    rows[key] = [key, reason] when !dropped
  }
  for selector in WC_RETURN_SELECTORS {
    let site = corpus.sites[selector.site]
    let found = exact_site_bytes(original, site)?
    guard site.project == .Xsh and site.path == "core/wc.xsh" and site.kind == .ReturnType
      and site.owner == f"pure {selector.owner} return" and found.annotation == bytes.from_text(selector.annotation) else {
      fail f"meaning selector differs from frozen source at site {selector.site}"
    }
    rows[f"{selector.site}"] = [f"{selector.site}", meaning_selector_reason(selector)]
  }
  rows[f"{HOST_LINK_CONTEXT_SITE}"] = [
    f"{HOST_LINK_CONTEXT_SITE}",
    host_link_context_selector_reason(original, corpus.sites[HOST_LINK_CONTEXT_SITE])?,
  ]
  let accepted = [[key, reason] for {key, value: reason} in corpus.retained]
  let result = [rows[f"{id}"] for id in sorted_ids(id_set([key.parse_int() ?? 0 for {key, value: _} in rows]))]
  validate_frozen_candidate_rows(accepted, result, proc_sites, effect_sites)
  result
}

## Checks a candidate retained table against the accepted one: it may restore
## the four wc selectors together, revise the host link context reason, and
## remove proc contract rows and either none or all of the 202 effect rows,
## and nothing else.
export pure validate_frozen_candidate_rows(
  accepted_rows: List[List[Str]],
  candidate_rows: List[List[Str]],
  proc_sites: IdSet,
  effect_sites: IdSet,
) -> Result[Unit, Error] {
  let accepted = retained_rows_by_site(accepted_rows, "accepted table")?
  let candidate = retained_rows_by_site(candidate_rows, "candidate table")?
  guard accepted.len() == 1843 and proc_sites.len() == 758 and effect_sites.len() == 202
    and [key for {key, value: _} in proc_sites if key not in accepted].is_empty()
    and [key for {key, value: _} in effect_sites if key not in accepted].is_empty()
    and [key for {key, value: _} in proc_sites if key in effect_sites].is_empty() else {
    fail "candidate validation inputs do not describe the frozen retained cohorts"
  }
  let restored = [key for {key, value: _} in candidate if key not in accepted]
  let selector_ids = [f"{selector.site}" for selector in WC_RETURN_SELECTORS]
  guard [key for key in restored if key not in selector_ids].is_empty() else { fail "candidate introduces rows outside the frozen retained cohort" }
  guard restored.is_empty() or restored.len() == selector_ids.len() else {
    fail "candidate must restore all four verified wc meaning selectors"
  }
  for key in restored {
    guard let selector = wc_selector(key as Int) else { fail "candidate introduces rows outside the frozen retained cohort" }
    guard candidate[key][1] == meaning_selector_reason(selector) else { fail "candidate changes a verified meaning selector reason" }
  }
  let removed = [key for {key, value: _} in accepted if key not in candidate]
  guard [key for key in removed if key not in proc_sites and key not in effect_sites].is_empty() else {
    fail "candidate removes a retained row outside selected Proc and joint-effect cohorts"
  }
  let removed_effects = [key for key in removed if key in effect_sites]
  guard removed_effects.is_empty() or removed_effects.len() == effect_sites.len() else {
    fail "candidate must remove either zero or all 202 joint-effect rows"
  }
  for {key, value: row} in candidate {
    continue when key not in accepted or row == accepted[key]
    let revised = key == f"{HOST_LINK_CONTEXT_SITE}" and accepted[key][1] == PROC_PARAMETER_REASON and row[1] == HOST_LINK_CONTEXT_REASON
    guard revised else { fail "candidate changes a frozen retained row" }
  }
}

# The rows of a retained table file, after its `site` and `reason` header.
proc retained_file(path: Path) [fs, error] -> Result[List[List[Str]], Error] {
  let table = tsv.rows(path.read_text()?)?
  guard !table.is_empty() and table[0] == ["site", "reason"] else { fail f"invalid retained table header: {path}" }
  table[1..]
}

## Checks a candidate retained table file against the accepted one and the
## frozen tables, and, given the views, the views and the host link selector.
export proc validate_frozen_candidate(root: Path, accepted_path: Path, candidate_path: Path, views_root: Path?, digests: ViewDigests) [fs, process, env, error] -> Result[Unit, Error] {
  let corpus = load_corpus(root)?
  if let views = views_root {
    validate_views(views, corpus, digests)
  }
  let accepted_rows = retained_file(accepted_path)?
  let accepted = retained_rows_by_site(accepted_rows, f"{accepted_path}")?
  var expected = {key: [key, reason] for {key, value: reason} in corpus.retained}
  guard accepted == expected else { fail "accepted table does not match the frozen retained cohort" }
  let proc_sites = proc_contract_sites(corpus.sites, corpus.retained)
  let effect_sites = effect_clause_sites(corpus.sites, corpus.retained)
  let candidate_rows = retained_file(candidate_path)?
  validate_frozen_candidate_rows(accepted_rows, candidate_rows, proc_sites, effect_sites)
  if let views = views_root {
    if [f"{HOST_LINK_CONTEXT_SITE}", HOST_LINK_CONTEXT_REASON] in candidate_rows {
      let _ = host_link_context_selector_reason(fp"{views}/original", corpus.sites[HOST_LINK_CONTEXT_SITE])?
    }
  }
}
