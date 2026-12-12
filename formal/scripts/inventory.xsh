##! Checks the formal inventory (`formal/coverage.json`) against its named Rust owners, the Lean theorem
##! modules, and the extracted implementation proofs. `check-inventory.xsh` is the command-line entry.

## A failure the checker reports; `Layout` is an owner layout the parser does not recognize, and `Short`
## asks for a larger token window.
export error InventoryError = Invalid | Layout | Short

## One canonical Rust owner of a `core_inventory` entry.
export type OwnerSpec = {id: Str, source: Str, declaration: Str, extractor: Str, derivation: Str?, boundary: Str?}

## Literal tokens and skipped comments of a Rust file, with byte offsets; a null text marks a comment.
export type RustSpecials = {starts: List[Int], ends: List[Int], texts: List[Str?]}

## A lexed Rust source: literals and comments, and a masked copy in which each comment is one space and
## each literal is one control character, so a regular expression over it sees only code tokens.
export type RustFile = {source: Str, specials: RustSpecials, masked: Str, masked_bytes: Bytes, masked_starts: List[Int], source_starts: List[Int]}

## A token window from a candidate position; `complete` is true when the window reaches the end of the file.
export type Toks = {items: List[Str], complete: Bool}

## The counts that a successful check reports.
export type Summary = {owners: Int, fragment_roots: Int, artifact_certificates: Int, obligations: Int, closed_obligations: Int, implementation_proofs: Int}

type Fingerprint = {tokens: List[Str], end: Int}
type Scope = {kind: Str, name: Str?}
type Parted = {head: Str, tail: Str?}
type FieldGroup = {fields: List[Str], next: Int}
## The theorems, definitions and imports of one Lean module.
export type LeanDeclarations = {theorems: Set[Str], definitions: Set[Str], imports: Set[Str]}
type Certified = {ids: Set[Str], modules: Set[Str], declarations: Set[Str]}
## The Lean modules of a checkout: each module's file and its declarations.
export type Lean = {root: Path, modules: Map[Str, Path], declarations: Map[Str, LeanDeclarations]}
## The live state that coverage is checked against, so that tests can compute it once.
export type Live = {owners: Map[Str, List[Str]], lean: Lean, reachable: Set[Str]}

## The plan whose G0-G10 sections name the theorem obligations.
export const PLAN_PATH = "xsh-lean.md"
const PROVISIONAL_SOURCE_STATE = "provisional-during-consolidation"
const FROZEN_SOURCE_STATE = "frozen-post-consolidation"
const IMPLEMENTATION_HARNESS = "dev/verify/aeneas"
const git_object_id = rx"^[0-9a-f]{40}$"
const sha256_digest = rx"^[0-9a-f]{64}$"
const test_identifier = rx"^[A-Za-z0-9_][A-Za-z0-9._:/-]*$"
const identifier = rx"^[A-Za-z_][A-Za-z0-9_]*$"
const identifier_prefix = rx"^[A-Za-z_][A-Za-z0-9_]*"
const decimal = rx"^[0-9]+$"
const rust_code_token = rx"[A-Za-z_][A-Za-z0-9_]*|[0-9][A-Za-z0-9_]*|\.\.=|\.\.\.|::|=>|->|\.\.|&&|\|\||<=|>=|==|!=|\S"
const json_escape_needed = rx"[^ -~]|[\x22\\]"
const repr_escape_needed = rx"[^ -~]|\\"
const raw_prefixes = ["r", "br", "cr", "rr", "brr", "crr"]
const openers = ["{", "[", "("]
const closers = ["}", "]", ")"]
const hex_digits = "0123456789abcdef"

## The public arena enums, each an owner in declaration order.
export const ARENA_ENUMS = [
  "ArenaByteSpans", "ArenaTypeExprTag", "ArenaStmtTag", "ArenaStmtKind", "SugarForm", "ArenaSugarOperand", "ArenaChild",
  "SugarView", "ArenaSugar", "WaitPace", "ArenaTypeDefBody", "ArenaModuleContractEntryKind", "ArenaBindingTargetKind",
  "ArenaArmSpelling", "DeferTrigger", "ArenaExprOrRun", "ArenaAssignTargetKind", "ArenaPatternKind", "ArenaExprTag",
  "ArenaExprKind", "UnknownFields", "ArenaCompQualifier", "ContextScopeKind", "RetrySchedule", "ArenaFmtPart", "ArenaText",
  "ArenaTextTag", "ArenaFmtPartTag", "ArenaSpawnTarget", "ArenaRecordFieldInput", "ArenaRecordFieldKind", "ArenaCallArgInput",
  "ArenaCallArgKind", "ArenaPipeStageKind", "ArenaCommand", "ArenaRedirectionTarget", "ArenaRunTailOperand",
  "ArenaRunTailOperandInput", "ArenaEnvAssignmentValue", "ArenaCommandArgKind", "ArenaWordPart", "ArenaWordPartTag",
]

## The public syntax node enums, each an owner in declaration order.
export const NODE_ENUMS = [
  "Effect", "DurationUnit", "FormatSpecKind", "StreamStageKind", "UnaryOp", "BinaryOp", "AssignOp", "CoreCommand", "RunKind",
  "RedirectionKind", "CommandWordRefSegment",
]

const RESOURCE_ENUMS = ["ResourceKind", "ResourceConsumption", "ResourceRepeat", "ResourceScopeRelease"]
const RESOURCE_RULE_FIELDS = ["kind", "consuming", "repeat", "scope_release", "with_release"]

# An operating system error as XSH words it: "PATH: description (os error N)".
const os_error_text = rx"^.*: (.*) \(os error ([0-9]+)\)$"

const lean_candidate_lines = "(^|\n)[[:blank:]]*(namespace|section|mutual|end|theorem|def|import)[^\n]*"
const lean_namespace = rx"^\s*namespace\s+([A-Za-z_][A-Za-z0-9_.]*)\s*(?:--.*)?$"
const lean_section = rx"^\s*section(?:\s+([A-Za-z_][A-Za-z0-9_.]*))?\s*(?:--.*)?$"
const lean_mutual = rx"^\s*mutual\s*(?:--.*)?$"
const lean_end = rx"^\s*end(?:\s+([A-Za-z_][A-Za-z0-9_.]*))?\s*(?:--.*)?$"
const lean_theorem = rx"^\s*theorem\s+([A-Za-z_][A-Za-z0-9_.'?!]*)\b"
const lean_definition = rx"^\s*def\s+([A-Za-z_][A-Za-z0-9_.'?!]*)\b"
const comment_text = rx"[^\r\n]+"

const python_line_break = rx"\r\n|[\r\x0b\x0c\x1c\x1d\x1e\x{85}\x{2028}\x{2029}]"

const duplicate_key = rx"duplicate key `(.*)`"

const plan_heading = rx"(?m)^### G(?:[0-9]+[a-z]?) — .*?$"
const plan_code = rx"`[^`]+`"
const plan_explicit_id = rx"\b[A-Z][A-Z0-9]*(?:-[A-Z0-9]+)+\b"
const plan_suffix = rx"^[A-Z][A-Z0-9]*$"

const ARTIFACT_KINDS = ["original-source-with-module-inputs", "source-document", "raw-ir-document", "candidate-fact-set", "source-ir-pair"]
const ARTIFACT_CERTIFICATE_KEYS = [
  "id", "evidence_class", "artifact_kind", "artifact_module", "artifact_definitions", "module", "certificate",
  "supporting_theorems", "rejection_theorems", "proposition", "boundary",
]

const FRAGMENT_ROOT_KEYS = ["id", "module", "declaration", "evidence_class", "status", "scope", "boundary"]

const PLANNED_OBLIGATION_KEYS = ["id", "gate", "evidence_class", "status", "proof_root_id"]
const CLOSED_OBLIGATION_KEYS = ["id", "gate", "evidence_class", "status", "proof_root_id", "module", "declaration"]

const CASE_KEYS = ["name", "test_id", "evidence_class", "binary_sha256s", "profile", "target", "command", "expected_result", "actual_result", "status"]
const OUTCOME_KEYS = ["test_id", "exit_code", "passed", "failed", "skipped", "filtered"]

const test_count_line = rx"^running [0-9]+ tests?$"
const xsht_header = rx"^running ([0-9]+) tests$"
const xsht_result = rx"^(.+) \.\.\. (ok|FAILED|TIMEOUT|skipped(?: .*)?) ((?:[0-9]+ms|[0-9]+(?:\.[0-9])?s|[0-9]+m(?:[0-9]+s)?|[0-9]+h(?:[0-9]+m)?))$"
const xsht_summary = rx"^test result: (ok|FAILED)\. ([0-9]+) passed; ([0-9]+) failed; ([0-9]+) skipped$"
const cargo_header = rx"^running ([0-9]+) tests?$"
const cargo_result = rx"^test (.+) \.\.\. (ok|FAILED|ignored)$"
const cargo_summary = rx"^test result: (ok|FAILED)\. ([0-9]+) passed; ([0-9]+) failed; ([0-9]+) ignored; ([0-9]+) measured; ([0-9]+) filtered out; finished in ([0-9]+(?:\.[0-9]+)?s)$"

const IMPLEMENTATION_PROOF_KEYS = [
  "id", "evidence_class", "status", "obligation", "related_obligations", "subject", "callers", "property", "domain", "sources",
  "copies", "translation", "proof_sources", "toolchain", "proof", "assumptions", "reproduction", "resources", "boundary",
]
const IMPLEMENTATION_TOOLCHAIN_KEYS = [
  "extraction_rust", "charon", "aeneas_release", "aeneas_archive_sha256", "aeneas_library", "mathlib", "lean",
  "aeneas_library_repository",
]
const IMPLEMENTATION_PROOF_PARTS = ["project", "theorem", "specification", "witnesses", "negative_controls"]

const COVERAGE_KEYS = [
  "schema", "source_state", "source_identity", "scope", "core_inventory", "fragment_roots", "artifact_certificates",
  "universal_theorems", "finite_conformance", "evidence_classes", "implementation_proofs",
]
const EVIDENCE_CLASSES = ["SPEC_PROVED", "RUST_CONFORMANCE", "ARTIFACT_CERTIFIED", "EXTERNAL_ASSUMPTION", "EXTRACTED_REFINEMENT"]

pure owner(id: Str, source: Str, declaration: Str, extractor: Str) -> OwnerSpec {
  OwnerSpec(id:, source:, declaration:, extractor:, derivation: null, boundary: null)
}

pure described(id: Str, source: Str, declaration: Str, extractor: Str, derivation: Str, boundary: Str) -> OwnerSpec {
  OwnerSpec(id:, source:, declaration:, extractor:, derivation:, boundary:)
}

## Every canonical owner, in the order the checker compares them.
export pure owner_specs() -> List[OwnerSpec] {
  let arena = [owner(f"syntax.arena.{name}", "src/syntax/arena.rs", name, "rust-enum") for name in ARENA_ENUMS]
  let node = [owner(f"syntax.node.{name}", "src/syntax/node.rs", name, "rust-enum") for name in NODE_ENUMS]
  let resources = [owner(f"resources.{name}", "crates/xsh-registry/src/managed_resource.rs", name, "rust-enum") for name in RESOURCE_ENUMS]
  arena + node + [
    owner("syntax.stream_stage_table", "src/syntax/grammar.rs", "STREAM_STAGES", "stream-stage-table"),
    owner("types.semantic", "src/sema/types.rs", "Type", "rust-enum"),
    owner("types.module_export", "src/sema/types.rs", "ModuleExportType", "rust-enum"),
    owner("types.registry", "crates/xsh-registry/src/types.rs", "Type", "rust-enum"),
    owner("types.registry_parameter", "crates/xsh-registry/src/types.rs", "BuiltinTypeParameter", "rust-enum"),
    owner("types.builtin_names", "crates/xsh-registry/src/types.rs", "builtin_type_names!", "builtin-type-names"),
    owner("types.lowered", "src/runtime/eval.rs", "LoweredType", "rust-enum"),
    owner("types.callable_kind", "src/sema/types.rs", "CallableKind", "rust-enum"),
    owner("types.lowered_return", "src/runtime/eval.rs", "LoweredReturnKind", "rust-enum"),
    owner("types.indexed", "src/runtime/eval/indexed/semantic.rs", "TypeTag", "rust-enum"),
    described("runtime.value", "src/runtime/value.rs", "Value", "rust-enum", "Rust enum variants and tuple/record payload types, parsed from the declaration.", "Describes the runtime value algebra only; it does not inventory evaluator behavior or prove source semantics."),
    described("runtime.result_value", "src/runtime/value.rs", "ResultValue", "rust-enum", "Rust enum variants and payload types, parsed from the declaration.", "Describes the runtime result container only; it does not inventory error propagation behavior."),
    described("constants.literal", "src/sema/constants.rs", "LiteralConstant", "rust-enum", "Rust enum variants and payload types, parsed from the declaration.", "Covers bounded prepared constants, not which expressions evaluate to constants or their evaluation semantics."),
    described("types.validation", "src/sema/validated.rs", "Validation", "rust-enum", "Rust enum variants and payload types, parsed from the declaration.", "Covers validation identities only; validity rules and preservation behavior remain separate semantics."),
    described("types.runtime_op", "crates/xsh-registry/src/runtime_op.rs", "RuntimeOp", "rust-enum", "All RuntimeOp variants are parsed in declaration order from the closed Rust enum.", "Covers operation identities only; API registration, dispatch, and host effects are outside this inventory."),
    described("types.callable_contract", "src/sema/types.rs", "CallableType", "callable-contract", "Named struct fields and normalized token bodies of the checked callable construction and compatibility rules.", "Pins current source-level signature rules; it is not a proof that call lowering or runtime dispatch conforms."),
    described("types.callable_encoding", "src/runtime/eval/indexed/semantic.rs", "intern_signature", "callable-encoding", "Parameter flag constants and normalized token bodies for signature interning, decoding, and effect normalization.", "Pins the indexed signature representation only; verifier soundness and execution behavior are not established."),
    described("stream.parameters", "crates/xsh-registry/src/stream_parameters.rs", "stage_parameters", "stream-parameters", "Parameter enum variants, record fields, default constant, and normalized stage-configuration and callable-policy functions.", "Covers registry declarations and policy tables only; stream execution and delayed-effect charging are outside this inventory."),
    described("ir.indexed_ids", "src/runtime/eval/indexed.rs", "ir_id!", "indexed-id-layout", "The sentinel, ID-generating macro body, and every macro invocation are parsed from their declarations.", "Describes the current nonzero, one-based ID encoding and sentinel; it does not prove every decoder checks bounds."),
    described("ir.indexed_ranges", "src/runtime/eval/indexed.rs", "IrRange", "indexed-range-layout", "IrData, IrRange, IrLocation field layouts and the range-bound and span-conversion methods are parsed from Rust.", "Covers compact indexed offsets and locations only; broader source-map behavior and verifier checks are excluded."),
    described("source.locations", "src/source.rs", "Span", "source-location-layout", "SourceId, Span, and SourceLocation field layouts plus span constructor and range methods are parsed from Rust.", "Covers byte-offset representation and local span operations only; source loading and diagnostics are not modeled."),
    described("types.indexed_pool_schema", "src/runtime/eval/indexed/semantic.rs", "TypeTag", "indexed-type-pool-schema", "TypeTag and TypeKey variants, pool fields, payload-classification helpers, and type interning layout are parsed from Rust.", "Records the current pool encoding and classification source; it does not establish a verified round trip or semantic preservation."),
    owner("control.eval_flow", "src/runtime/eval.rs", "EvalFlow", "rust-enum"),
    owner("control.statement_flow", "src/runtime/eval.rs", "StmtFlow", "rust-enum"),
    owner("control.flow", "src/runtime/eval.rs", "Flow", "rust-enum"),
    owner("effects.indexed", "src/runtime/eval/indexed/semantic.rs", "EffectCode", "rust-enum"),
    owner("effects.all", "src/syntax/node.rs", "ALL", "effect-all"),
  ] + resources + [
    owner("resources.managed_table", "crates/xsh-registry/src/managed_resource.rs", "resource_table!", "resource-table"),
    owner("ir.instructions", "src/runtime/eval/indexed/full/schema.rs", "instruction_schema!", "instruction-schema"),
    owner("ir.patterns", "src/runtime/eval/indexed/full/schema.rs", "pattern_schema!", "pattern-schema"),
    owner("ir.drivers", "src/runtime/eval/indexed/full/schema.rs", "driver_schema!", "driver-schema"),
    owner("ir.pipeline_stages", "src/runtime/eval/indexed/full.rs", "pipeline_stage_schema!", "pipeline-stage-schema"),
    described("ir.lowered_value", "src/runtime/eval.rs", "LoweredValue", "rust-enum", "Variant payload types are encoded as unambiguous token arrays before being reconciled with codec routes.", "Describes lowered values and payload types only; lowering behavior and codec correctness are not proved."),
    described("ir.values", "src/runtime/eval/indexed/full.rs", "lowered_value_schema!", "lowered-value-schema", "Codec rows are parsed and reconciled with every live LoweredValue variant; custom row procedures are retained verbatim as normalized tokens.", "Covers persistent value codec routing, including Set encode/decode/verify procedures; it does not prove codec soundness or runtime semantics."),
  ]
}

pure invalid(message: Str) -> InventoryError { .Invalid(message) }
pure layout(message: Str) -> InventoryError { .Layout(message) }
pure short() -> InventoryError { .Short("the token window ends before the owner layout") }

# Error texts quote values the way the earlier Python checker printed them, so its failure output stays stable.

pure hex(value: Int, width: Int) -> Str {
  var digits = ""
  var rest = value
  while rest > 0 {
    digits = hex_digits.byte_slice(rest % 16, length: 1) + digits
    rest = rest / 16
  }
  while digits.byte_len() < width { digits = "0" + digits }
  digits
}

pure code_point(scalar: Str) -> Int {
  let first = scalar.byte_at(0) ?? 0
  let width = scalar.byte_len()
  return first when width == 1
  var value = if width == 2 { first % 32 } else if width == 3 { first % 16 } else { first % 8 }
  for index in range(1, width) { value = value * 64 + (scalar.byte_at(index) ?? 128) % 64 }
  value
}

## A Python string representation, which quotes with `'` unless only `"` avoids an escape.
export pure repr(value: Str) -> Str {
  let quote = if "'" in value and !("\"" in value) { "\"" } else { "'" }
  return quote + value + quote unless repr_escape_needed.matches(value) or (quote == "'" and "'" in value)
  let escapes = collect {
    for scalar in value {
      let point = code_point(scalar)
      if scalar == "\\" { yield "\\\\" } else if scalar == quote { yield "\\" + quote } else if scalar == "\n" { yield "\\n" } else if scalar == "\r" { yield "\\r" } else if scalar == "\t" { yield "\\t" } else if point < 32 or (point >= 127 and point < 161) or point == 173 { yield "\\x" + hex(point, 2) } else { yield scalar }
    }
  }
  quote + escapes.join("") + quote
}

## A Python list representation of text values.
export pure repr_list(values: List[Str]) -> Str { "[" + [repr(value) for value in values].join(", ") + "]" }

pure repr_float(value: Float) -> Str {
  let text = f"{value}"
  if "." in text or "e" in text or "inf" in text or "NaN" in text or "nan" in text { text } else { text + ".0" }
}

## A Python representation of a decoded JSON value; object keys appear in sorted order.
export pure repr_any(value: Any) -> Str {
  match value {
    _ is Null => "None"
    flag is Bool => if flag { "True" } else { "False" }
    number is Int => f"{number}"
    real is Float => repr_float(real)
    text is Str => repr(text)
    items is List[Any] => "[" + [repr_any(item) for item in items].join(", ") + "]"
    record is Record => "{" + [repr(key) + ": " + repr_any(record.get(key) ?? null) for key in record.keys()].join(", ") + "}"
    else => "<unknown>"
  }
}

pure json_text(value: Str) -> Str {
  return "\"" + value + "\"" unless json_escape_needed.matches(value)
  let escapes = collect {
    for scalar in value {
      let point = code_point(scalar)
      if scalar == "\"" { yield "\\\"" } else if scalar == "\\" { yield "\\\\" } else if scalar == "\n" { yield "\\n" } else if scalar == "\r" { yield "\\r" } else if scalar == "\t" { yield "\\t" } else if point == 8 { yield "\\b" } else if point == 12 { yield "\\f" } else if point < 32 or (point >= 127 and point < 65536) { yield "\\u" + hex(point, 4) } else if point >= 65536 {
        let offset = point - 65536
        yield "\\u" + hex(55296 + offset / 1024, 4) + "\\u" + hex(56320 + offset % 1024, 4)
      } else { yield scalar }
    }
  }
  "\"" + escapes.join("") + "\""
}

## Encode a token sequence without losing boundaries between tokens (compact ASCII JSON).
export pure token_fingerprint(tokens: List[Str]) -> Str {
  let combined = tokens.join("")
  return "tokens:[]" when tokens.is_empty()
  return "tokens:[\"" + tokens.join("\",\"") + "\"]" unless json_escape_needed.matches(combined)
  "tokens:[" + [json_text(token) for token in tokens].join(",") + "]"
}

pure hex_value(text: Str) -> Int? {
  var value = 0
  for scalar in text {
    let digit = "0123456789abcdefABCDEF".find(scalar)
    return null when digit == null or scalar.byte_len() != 1
    let number = if digit >= 16 { digit - 6 } else { digit }
    value = value * 16 + number
  }
  value
}

pure scalar_text(point: Int) -> Str {
  let units: List[Int] = if point < 128 { [point] } else if point < 2048 { [192 + point / 64, 128 + point % 64] } else if point < 65536 { [224 + point / 4096, 128 + point / 64 % 64, 128 + point % 64] } else { [240 + point / 262144, 128 + point / 4096 % 64, 128 + point / 64 % 64, 128 + point % 64] }
  (bytes.from_ints(units) ?? b"").utf8() ?? "\u{fffd}"
}

# Decode the token fingerprint that starts at byte `start`; returns the tokens and the end offset.
pure token_fingerprint_at(value: Str, start: Int) -> Result[Fingerprint] {
  return Err(invalid("expected a token fingerprint")) unless value.byte_slice(start).starts_with("tokens:[")
  var cursor = start + 8
  var tokens = []
  let size = value.byte_len()
  return Ok(Fingerprint(tokens:, end: cursor + 1)) when value.byte_at(cursor) == 93
  while true {
    return Err(invalid("malformed token fingerprint")) unless value.byte_at(cursor) == 34
    cursor += 1
    var text = ""
    var closed = false
    while cursor < size {
      let next_quote = value.find("\"", start: cursor) ?? size
      let next_escape = value.find("\\", start: cursor) ?? size
      if next_quote < next_escape {
        text += value.byte_slice(cursor, length: next_quote - cursor)
        cursor = next_quote + 1
        closed = true
        break
      }
      return Err(invalid("malformed token fingerprint")) when next_escape >= size
      text += value.byte_slice(cursor, length: next_escape - cursor)
      let code = value.byte_slice(next_escape + 1, length: 1)
      if code == "u" {
        var point = hex_value(value.byte_slice(next_escape + 2, length: 4)) ?? -1
        return Err(invalid("malformed token fingerprint")) when point < 0
        cursor = next_escape + 6
        if point >= 55296 and point < 56320 and value.byte_slice(cursor, length: 2) == "\\u" {
          let low = hex_value(value.byte_slice(cursor + 2, length: 4)) ?? -1
          if low >= 56320 and low < 57344 {
            point = 65536 + (point - 55296) * 1024 + (low - 56320)
            cursor += 6
          }
        }
        text += scalar_text(point)
      } else {
        let decoded = if code in ["\"", "\\", "/"] { code } else if code == "n" { "\n" } else if code == "r" { "\r" } else if code == "t" { "\t" } else if code == "b" { "\u{8}" } else if code == "f" { "\u{c}" } else { "" }
        return Err(invalid("malformed token fingerprint")) when decoded == ""
        text += decoded
        cursor = next_escape + 2
      }
    }
    return Err(invalid("malformed token fingerprint")) unless closed
    tokens += [text]
    return Ok(Fingerprint(tokens:, end: cursor + 1)) when value.byte_at(cursor) == 93
    return Err(invalid("malformed token fingerprint")) unless value.byte_at(cursor) == 44
    cursor += 1
  }
  Err(invalid("malformed token fingerprint"))
}

# The tokens of a declaration's window, its file and the name it was found by.
type WindowInput = {tokens: Toks, file: RustFile, name: Str}

# A parser over a token window; it returns `InventoryError.Short` when it reads past an incomplete window.
type WindowParse = pure(view: WindowInput) -> Result[List[Str]]

pure ident_byte(byte: Int) -> Bool {
  (byte >= 97 and byte <= 122) or (byte >= 65 and byte <= 90) or (byte >= 48 and byte <= 57) or byte == 95
}

# The earlier checker indexed characters; a skipped escape or character literal spans one whole scalar.
pure char_width(source: Str, offset: Int) -> Int {
  let byte = source.byte_at(offset) ?? 0
  if byte < 128 { 1 } else if byte >= 240 { 4 } else if byte >= 224 { 3 } else if byte >= 192 { 2 } else { 1 }
}

## Literals and comments of a Rust source in order, lexed as the owner layouts need them: a raw string keeps
## its prefix, a byte or C string drops it, and a lifetime is a lone `'` token.
export pure rust_specials(source: Str) -> Result[RustSpecials, Error] {
  let size = source.byte_len()
  let events = [found.start for found in regex.find_bytes("[/\"'\\\\]", bytes.from_text(source), extended: true)?]
  let total = events.len()
  var starts = []
  var ends = []
  var texts: List[Str?] = []
  var cursor = 0
  var event = 0
  while event < total {
    let offset = events[event]
    event += 1
    continue when offset < cursor
    let byte = source.byte_at(offset) ?? 0
    if byte == 47 {
      let next = source.byte_at(offset + 1) ?? 0
      if next == 47 {
        let newline = source.find("\n", start: offset + 2) ?? size
        starts += [offset]; ends += [newline]; texts += [null]
        cursor = newline + 1
      } else if next == 42 {
        var depth = 1
        var scan = offset + 2
        while depth > 0 and scan < size {
          let opens = source.find("/*", start: scan) ?? size
          let closes = source.find("*/", start: scan) ?? size
          if opens < closes { depth += 1; scan = opens + 2 } else if closes < size { depth -= 1; scan = closes + 2 } else { scan = size }
        }
        return Err(invalid("unterminated Rust block comment")) when depth > 0
        starts += [offset]; ends += [scan]; texts += [null]
        cursor = scan
      }
    } else if byte == 34 {
      var hashes = offset
      var word = offset
      var prefix = ""
      let before = if offset > cursor { source.byte_at(offset - 1) ?? 0 } else { 0 }
      if before == 35 or ident_byte(before) {
        while hashes > cursor and source.byte_at(hashes - 1) == 35 { hashes -= 1 }
        word = hashes
        while word > cursor and ident_byte(source.byte_at(word - 1) ?? 0) { word -= 1 }
        prefix = source.byte_slice(word, length: hashes - word)
      }
      if prefix in raw_prefixes {
        let terminator = "\"" + source.byte_slice(hashes, length: offset - hashes)
        let close = source.find(terminator, start: offset + 1) ?? -1
        return Err(invalid("unterminated Rust raw string")) when close < 0
        let end = close + terminator.byte_len()
        starts += [word]; ends += [end]; texts += [source.byte_slice(word, length: end - word)]
        cursor = end
      } else {
        var scan = offset + 1
        var closed = false
        while event < total {
          let place = events[event]
          event += 1
          continue when place < scan
          let kind = source.byte_at(place) ?? 0
          if kind == 92 {
            scan = place + 1 + char_width(source, place + 1)
          } else if kind == 34 {
            scan = place + 1
            closed = true
            break
          }
        }
        return Err(invalid("unterminated Rust string")) unless closed
        starts += [if hashes == offset and prefix in ["b", "c"] { word } else { offset }]
        ends += [scan]
        texts += [source.byte_slice(offset, length: scan - offset)]
        cursor = scan
      }
    } else if byte == 39 {
      var end = offset + 1
      if source.byte_at(end) == 92 {
        end += 1 + char_width(source, end + 1)
        while end < size and source.byte_at(end) != 39 and source.byte_at(end) != 10 { end += 1 }
      } else if end < size {
        end += char_width(source, end)
      }
      if end < size and source.byte_at(end) == 39 {
        starts += [offset]; ends += [end + 1]; texts += [source.byte_slice(offset, length: end + 1 - offset)]
        cursor = end + 1
      } else {
        starts += [offset]; ends += [offset + 1]; texts += ["'"]
        cursor = offset + 1
      }
    }
  }
  Ok(RustSpecials(starts:, ends:, texts:))
}

## Lex a Rust source and build its masked copy.
export pure rust_file(source: Str) -> Result[RustFile, Error] {
  let specials = rust_specials(source)?
  var pieces = []
  var masked_starts = []
  var source_starts = []
  var cursor = 0
  var masked_length = 0
  for index in range(specials.starts.len()) {
    let start = specials.starts[index]
    masked_starts += [masked_length]; source_starts += [cursor]
    pieces += [source.byte_slice(cursor, length: start - cursor)]
    masked_length += start - cursor
    masked_starts += [masked_length]; source_starts += [start]
    pieces += [if specials.texts[index] == null { " " } else { "\u{1}" }]
    masked_length += 1
    cursor = specials.ends[index]
  }
  masked_starts += [masked_length]; source_starts += [cursor]
  pieces += [source.byte_slice(cursor)]
  let masked = pieces.join("")
  Ok(RustFile(source:, specials:, masked:, masked_bytes: bytes.from_text(masked), masked_starts:, source_starts:))
}

# Binary search for the last entry not greater than `value`.
pure last_at_most(values: List[Int], value: Int) -> Int {
  var low = 0
  var high = values.len()
  while high - low > 1 {
    let middle = (low + high) / 2
    if values[middle] <= value { low = middle } else { high = middle }
  }
  low
}

# Source byte offsets of each match of a POSIX extended pattern that starts at a token over the masked
# source; `bounded` also requires the match to end at a token boundary.
pure candidates(file: RustFile, pattern: Str, bounded = true) -> Result[List[Int]] {
  let found = regex.find_bytes("(^|[^A-Za-z0-9_])" + pattern, file.masked_bytes, extended: true)?
  Ok(collect {
    for match_range in found {
      continue when bounded and ident_byte(file.masked.byte_at(match_range.end) ?? 0)
      let start = if ident_byte(file.masked.byte_at(match_range.start) ?? 0) { match_range.start } else { match_range.start + 1 }
      let piece = last_at_most(file.masked_starts, start)
      yield file.source_starts[piece] + start - file.masked_starts[piece]
    }
  })
}

## Tokens of the bytes from `start` to `end`; both bounds lie outside literals and comments.
export pure rust_tokens(source: Str, specials: RustSpecials, start: Int, end: Int) -> List[Str] {
  let total = specials.starts.len()
  var first = if total == 0 { 0 } else { last_at_most(specials.starts, start) }
  if first < total and specials.ends[first] <= start { first += 1 }
  collect {
    var cursor = start
    var index = first
    while index < total and specials.starts[index] < end {
      let special = specials.starts[index]
      if special > cursor {
        for found in rust_code_token.find(source.byte_slice(cursor, length: special - cursor)) { yield found.text }
      }
      if let text = specials.texts[index] { yield text }
      cursor = specials.ends[index]
      index += 1
    }
    if end > cursor {
      for found in rust_code_token.find(source.byte_slice(cursor, length: end - cursor)) { yield found.text }
    }
  }
}

# A window ends at a newline outside literals and comments, or right after a literal, so no token is split.
pure window(file: RustFile, offset: Int, size: Int) -> Toks {
  let length = file.source.byte_len()
  var end = if offset + size >= length { length } else { file.source.find("\n", start: offset + size) ?? length }
  if end < length and !file.specials.starts.is_empty() {
    let special = last_at_most(file.specials.starts, end)
    if file.specials.starts[special] <= end and file.specials.ends[special] > end { end = file.specials.ends[special] }
  }
  Toks(rust_tokens(file.source, file.specials, offset, end), end >= length)
}

# Parse from a candidate offset, growing the window until the parse no longer reads past it.
pure through_window(file: RustFile, offset: Int, name: Str, parse: WindowParse) -> Result[List[Str]] {
  var size = 1024
  while true {
    let parsed = parse(WindowInput(tokens: window(file, offset, size), file:, name:))
    match parsed {
      Err(InventoryError.Short {}) => { size = size * 4 }
      else => return parsed
    }
  }
  Err(short())
}

pure tok(tokens: Toks, index: Int) -> Result[Str] {
  return Ok(tokens.items[index]) when index >= 0 and index < tokens.items.len()
  Err(if tokens.complete or index < 0 { layout("list index out of range") } else { short() })
}

pure whole(items: List[Str]) -> Toks { Toks(items:, complete: true) }

## Values in code-point order without duplicates, as Python's `sorted(set(...))` lists them.
export pure sorted(values: List[Str]) -> List[Str] { set.from(values).to_list() |> sort |> collect }

pure position(items: List[Str], value: Str) -> Int? {
  for index in range(items.len()) { return index when items[index] == value }
  null
}

pure closer_of(opener: Str) -> Str { if opener == "{" { "}" } else if opener == "[" { "]" } else { ")" } }

pure matching(tokens: Toks, start: Int) -> Result[Int] {
  let opener = tok(tokens, start)?
  return Err(invalid(f"expected opening delimiter, found {repr(opener)}")) unless opener in openers
  var stack = [closer_of(opener)]
  for index in range(start + 1, tokens.items.len()) {
    let token = tokens.items[index]
    if token in openers {
      stack += [closer_of(token)]
    } else if token in closers {
      return Err(invalid(f"mismatched delimiter {repr(token)}")) when stack.is_empty() or token != stack[-1]
      stack = stack[..-1]
      return Ok(index) when stack.is_empty()
    }
  }
  Err(if tokens.complete { invalid(f"unclosed delimiter {repr(opener)}") } else { short() })
}

# The first index of `value` from `start` and before `end`, as Python's `list.index` finds it.
pure index_of(tokens: Toks, value: Str, start: Int, end: Int? = null) -> Result[Int] {
  let size = tokens.items.len()
  let limit = if let bound = end { if bound < size { bound } else { size } } else { size }
  for index in range(if start < 0 { 0 } else { start }, limit) {
    return Ok(index) when tokens.items[index] == value
  }
  return Err(short()) when !tokens.complete and (end == null or end > size)
  Err(layout(f"{repr(value)} is not in list"))
}

pure split_top_level(tokens: List[Str], delimiter = ",") -> Result[List[List[Str]]] {
  var pieces = []
  var start = 0
  var stack = []
  var angle = 0
  for index in range(tokens.len()) {
    let token = tokens[index]
    if token in openers {
      stack += [closer_of(token)]
    } else if token in closers {
      return Err(invalid(f"mismatched nested delimiter {repr(token)}")) when stack.is_empty() or stack[-1] != token
      stack = stack[..-1]
    } else if stack.is_empty() {
      if token == "<" {
        angle += 1
      } else if token == ">" and angle > 0 {
        angle -= 1
      } else if token == delimiter and angle == 0 {
        pieces += [tokens[start..index]]
        start = index + 1
      }
    }
  }
  return Err(invalid("unclosed nested delimiter in owner row")) unless stack.is_empty()
  pieces += [tokens[start..]]
  Ok([piece for piece in pieces if !piece.is_empty()])
}

pure find_top_level(tokens: Toks, start: Int, end: Int, target: Str) -> Result[Int] {
  var stack = []
  var angle = 0
  var index = start
  while index < end {
    let token = tok(tokens, index)?
    return Ok(index) when stack.is_empty() and angle == 0 and token == target
    if token in openers {
      stack += [closer_of(token)]
    } else if token in closers {
      return Err(invalid(f"mismatched nested delimiter {repr(token)}")) when stack.is_empty() or stack[-1] != token
      stack = stack[..-1]
    } else if stack.is_empty() {
      if token == "<" { angle += 1 } else if token == ">" and angle > 0 { angle -= 1 }
    }
    index += 1
  }
  Err(invalid(f"owner row missing delimiter {repr(target)}"))
}

pure skip_attributes(tokens: Toks, start: Int, end: Int) -> Result[Int] {
  var index = start
  while index < end and tok(tokens, index)? == "#" {
    return Err(invalid("unsupported attribute layout in owner schema")) when index + 1 >= end or tok(tokens, index + 1)? != "["
    index = matching(tokens, index + 1)? + 1
  }
  Ok(index)
}

pure self_variant_from_pattern(tokens: List[Str], label: Str) -> Result[Str] {
  let variants = collect {
    for index in range(tokens.len() - 2) {
      yield tokens[index + 2] when tokens[index] == "Self" and tokens[index + 1] == "::" and identifier.matches(tokens[index + 2])
    }
  }
  return Err(invalid(f"{label} must route exactly one Self variant, found={repr_list(variants)}")) unless variants.len() == 1
  Ok(variants[0])
}

## Fail when an owner list repeats an entry.
export pure ensure_unique(items: List[Str], label: Str) -> Result[List[Str], Error] {
  var seen: Set[Str] = set.from([])
  let duplicates: List[Str] = collect {
    for item in items {
      yield item when item in seen
      seen = seen.add(item)
    }
  }
  return Err(invalid(f"duplicate {label} entries: {duplicates.join(", ")}")) unless duplicates.is_empty()
  Ok(items)
}

pure parse_field_group(tokens: Toks, start: Int, expected: Str) -> Result[FieldGroup] {
  return Err(short()) when start >= tokens.items.len() and !tokens.complete
  return Err(invalid(f"expected {repr(expected)} field group")) when start >= tokens.items.len() or tokens.items[start] != expected
  let end = matching(tokens, start)?
  let fields: List[Str] = collect {
    for raw in split_top_level(tokens.items[start + 1..end])? {
      let colon = position(raw, ":") ?? -1
      return Err(invalid(f"unrecognized field row: {raw.join(" ")}")) when colon <= 0
      let name = raw[0]
      return Err(invalid(f"unrecognized field name {repr(name)}")) unless identifier.matches(name)
      var tail = raw[colon + 1..]
      var override = null
      if let pivot = position(tail, "=>") {
        override = token_fingerprint(tail[pivot + 1..])
        tail = tail[..pivot]
      }

      return Err(invalid(f"field {name} has no type")) when tail.is_empty()
      yield if let text = override {
        f"{name}:{token_fingerprint(tail)}=>{text}"
      } else {
        f"{name}:{token_fingerprint(tail)}"
      }
    }
  }
  Ok(FieldGroup(fields:, next: end + 1))
}

pure enum_field_rows(tokens: Toks, start: Int, delimiter: Str) -> Result[FieldGroup] {
  return Err(invalid(f"expected {repr(delimiter)} enum payload")) unless tok(tokens, start)? == delimiter
  let end = matching(tokens, start)?
  let fields: List[Str] = collect {
    for raw in split_top_level(tokens.items[start + 1..end])? {
      if delimiter == "(" {
        yield token_fingerprint(raw)
        continue
      }
      let name_end = position(raw, ":") ?? -1
      return Err(invalid("unrecognized record enum payload field")) unless name_end == 1 and identifier.matches(raw[0])
      yield f"{raw[0]}:{token_fingerprint(raw[name_end + 1..])}"
    }
  }
  Ok(FieldGroup(fields:, next: end + 1))
}

# An identifier is never a regular-expression metacharacter, but a delimiter is.
pure escaped(text: Str) -> Str { if text in ["{", "(", "["] { "\\" + text } else { text } }

pure macro_offset(file: RustFile, name: Str, opener: Str) -> Result[Int] {
  let starts = candidates(file, name + "[[:space:]]*![[:space:]]*" + escaped(opener), bounded: false)?
  return Err(invalid(f"expected one {name} invocation, found {starts.len()}")) unless starts.len() == 1
  Ok(starts[0])
}

# A macro body starts at index 3 of a window that begins at the macro name.
pure macro_end(tokens: Toks) -> Result[Int] { matching(tokens, 2) }

pure enum_window(view: WindowInput) -> Result[List[Str]] {
  let {tokens, name, ..} = view
  var opening = -1
  var index = 2
  while opening < 0 {
    let token = tok(tokens, index) ?? ""
    if index >= tokens.items.len() {
      return Err(short()) unless tokens.complete
      return Err(invalid(f"enum body missing for {name}"))
    }
    return Err(invalid(f"unsupported enum declaration for {name}")) when token in [";", "}"]
    if token == "{" { opening = index }
    index += 1
  }
  let end = matching(tokens, opening)?
  var items = []
  index = opening + 1
  while index < end {
    index = skip_attributes(tokens, index, end)?
    break when index >= end
    let variant = tokens.items[index]
    return Err(invalid(f"unrecognized {name} variant at token {repr(variant)}")) unless identifier.matches(variant)
    var item = variant
    index += 1
    if index < end and tokens.items[index] in ["(", "{"] {
      let delimiter = tokens.items[index]
      let payload = enum_field_rows(tokens, index, delimiter)?
      index = payload.next
      item += delimiter + payload.fields.join(",") + (if delimiter == "(" { ")" } else { "}" })
    }
    if index < end and tokens.items[index] == "=" {
      index += 1
      let value_start = index
      while index < end and tokens.items[index] != "," {
        if tokens.items[index] in openers { index = matching(tokens, index)? + 1 } else { index += 1 }
      }
      item += "=" + token_fingerprint(tokens.items[value_start..index])
    }
    items += [item]
    if index < end {
      return Err(invalid(f"unrecognized {name} variant tail {repr(tokens.items[index])}")) unless tokens.items[index] == ","
      index += 1
    }
  }
  ensure_unique(items, name)
}

## The variants of a Rust enum, each with its payload fields and discriminant as normalized tokens.
export pure extract_enum(file: RustFile, name: Str) -> Result[List[Str], Error] {
  let found = candidates(file, "enum[[:space:]]+" + name)?
  return Err(invalid(f"expected one enum {name}, found {found.len()}")) unless found.len() == 1
  through_window(file, found[0], name, enum_window)
}

pure instruction_window(view: WindowInput) -> Result[List[Str]] {
  let tokens = view.tokens
  let end = macro_end(tokens)?
  var index = 3
  var seen_ordinals: Set[Str] = set.from([])
  var seen_tags: Set[Str] = set.from([])
  let rows: List[Str] = collect {
    while index < end {
      let row_name = tokens.items[index]
      return Err(invalid(f"unrecognized instruction row {repr(row_name)}")) unless identifier.matches(row_name)
      index += 1
      return Err(invalid(f"instruction row {row_name} lacks =>")) when index >= end or tokens.items[index] != "=>"
      index += 1
      let row_view = tok(tokens, index)?
      index += 1
      return Err(invalid(f"instruction row {row_name} lacks kind")) unless tok(tokens, index)? == "["
      let kind_end = matching(tokens, index)?
      let kind_parts = tokens.items[index + 1..kind_end]
      return Err(invalid(f"unrecognized instruction kind in {row_name}")) unless kind_parts.len() == 1
      let kind = kind_parts[0]
      index = kind_end + 1
      return Err(invalid(f"instruction row {row_name} lacks body")) unless tok(tokens, index)? == "{"
      let row_end = matching(tokens, index)?
      index += 1
      while index < row_end {
        index = skip_attributes(tokens, index, row_end)?
        break when index >= row_end
        let variant = tokens.items[index]
        index += 1
        var fields = []
        if tok(tokens, index)? in ["(", "{"] {
          let payload = parse_field_group(tokens, index, tokens.items[index])?
          fields = payload.fields
          index = payload.next
        }

        return Err(invalid(f"instruction {variant} lacks tag mapping")) unless tok(tokens, index)? == "=>"
        index += 1
        let tag = tok(tokens, index)?
        return Err(invalid(f"duplicate instruction tag {tag}")) when tag in seen_tags
        seen_tags = seen_tags.add(tag)
        index += 1
        return Err(invalid(f"instruction {variant} lacks ordinal")) unless tok(tokens, index)? == "="
        let ordinal = tok(tokens, index + 1)?
        return Err(invalid(f"invalid instruction ordinal {repr(ordinal)}")) unless decimal.matches(ordinal)
        return Err(invalid(f"duplicate instruction ordinal {ordinal}")) when ordinal in seen_ordinals
        seen_ordinals = seen_ordinals.add(ordinal)
        index += 2
        return Err(invalid(f"instruction {variant} lacks metadata")) unless tok(tokens, index)? == "["
        let meta_end = matching(tokens, index)?
        let meta = split_top_level(tokens.items[index + 1..meta_end], ";")?
        let shaped = (meta.len() == 3 or meta.len() == 4) and [part for part in meta[1..] if part.len() != 1].is_empty()
        return Err(invalid(f"unrecognized instruction metadata for {variant}")) unless shaped
        let effects = token_fingerprint(meta[0])
        let classification = if meta.len() == 4 { ":" + meta[3][0] } else { "" }
        yield f"{tag}={ordinal}|{name_row(row_name, row_view, kind)}|{variant}({fields.join(",")})|{effects}|{meta[1][0]}|{meta[2][0]}{classification}"
        index = meta_end + 1
        return Err(invalid(f"instruction {variant} row lacks semicolon")) unless tok(tokens, index)? == ";"
        index += 1
      }

      index = row_end + 1
    }
  }
  ensure_unique(rows, "instruction schema")
}

pure name_row(row_name: Str, view: Str, kind: Str) -> Str { f"{row_name}:{view}:{kind}" }

## The rows of the `instruction_schema!` table.
export pure parse_instruction_schema(file: RustFile) -> Result[List[Str], Error] {
  through_window(file, macro_offset(file, "instruction_schema", "{")?, "instruction_schema", instruction_window)
}

pure pattern_window(view: WindowInput) -> Result[List[Str]] {
  let tokens = view.tokens
  let end = macro_end(tokens)?
  var index = 3
  return Err(invalid("pattern schema owner header changed")) unless tokens.items[index..index + 2] == ["enum", "FullPatternTag"]
  index += 2
  return Err(invalid("pattern schema body missing")) unless tok(tokens, index)? == "{"
  let body_end = matching(tokens, index)?
  index += 1
  var ordinals: Set[Str] = set.from([])
  let rows: List[Str] = collect {
    while index < body_end {
      index = skip_attributes(tokens, index, body_end)?
      break when index >= body_end
      let variant = tokens.items[index]
      index += 1
      return Err(invalid(f"pattern {variant} lacks ordinal")) unless tok(tokens, index)? == "="
      let ordinal = tok(tokens, index + 1)?
      return Err(invalid(f"invalid or duplicate pattern ordinal {repr(ordinal)}")) when !decimal.matches(ordinal) or ordinal in ordinals
      ordinals = ordinals.add(ordinal)
      index += 2
      var fields = []
      if tok(tokens, index)? in ["{", "("] {
        let payload = parse_field_group(tokens, index, tokens.items[index])?
        fields = payload.fields
        index = payload.next
      }

      return Err(invalid(f"pattern {variant} lacks mode and constraint")) unless tok(tokens, index)? == "["
      let meta_end = matching(tokens, index)?
      let metadata = tokens.items[index + 1..meta_end]
      return Err(invalid(f"unrecognized pattern metadata for {variant}")) unless metadata.len() == 3 and metadata[1] == ","
      yield f"{variant}={ordinal}|{fields.join(",")}|{metadata[0]}|{metadata[2]}"
      index = meta_end + 1
      if index < body_end and tokens.items[index] == "," {
        index += 1
      } else if index < body_end {
        return Err(invalid(f"pattern {variant} row lacks comma"))
      }
    }
  }
  return Err(invalid("pattern schema has trailing tokens")) unless body_end + 1 == end
  ensure_unique(rows, "pattern schema")
}

## The rows of the `pattern_schema!` table.
export pure parse_pattern_schema(file: RustFile) -> Result[List[Str], Error] {
  through_window(file, macro_offset(file, "pattern_schema", "{")?, "pattern_schema", pattern_window)
}

pure driver_window(view: WindowInput) -> Result[List[Str]] {
  let tokens = view.tokens
  let end = macro_end(tokens)?
  var index = 3
  return Err(invalid("driver schema owner header changed")) when index + 1 >= end or tokens.items[index + 1] != ";"
  index += 2
  let rows: List[Str] = collect {
    while index < end {
      let variant = tokens.items[index]
      return Err(invalid(f"unrecognized driver row {repr(variant)}")) unless identifier.matches(variant)
      index += 1
      let payload = parse_field_group(tokens, index, "{")?
      index = payload.next
      yield f"{variant}|{payload.fields.join(",")}"
    }
  }
  ensure_unique(rows, "driver schema")
}

## The rows of the `driver_schema!` table.
export pure parse_driver_schema(file: RustFile) -> Result[List[Str], Error] {
  through_window(file, macro_offset(file, "driver_schema", "{")?, "driver_schema", driver_window)
}

pure pipeline_window(view: WindowInput) -> Result[List[Str]] {
  let tokens = view.tokens
  let end = macro_end(tokens)?
  let index = 3
  return Err(invalid("pipeline schema owner header changed")) when tok(tokens, index)? != "@" or tok(tokens, index + 1)? != "context"
  var separator = index + 2
  while separator < end and tokens.items[separator] != ";" {
    return Err(invalid("pipeline schema context layout changed")) when tokens.items[separator] in ["{", "}"]
    separator += 1
  }
  return Err(invalid("pipeline schema context terminator missing")) when separator >= end
  var cursor = separator + 1
  let rows: List[Str] = collect {
    while cursor < end {
      let variant = tokens.items[cursor]
      return Err(invalid(f"unrecognized pipeline stage {repr(variant)}")) unless identifier.matches(variant)
      let kind = tok(tokens, cursor + 1)?
      return Err(invalid(f"unrecognized pipeline stage row kind {repr(kind)}")) unless kind in [
        "unit",
        "tuple",
        "struct",
      ]
      let payload = parse_field_group(tokens, cursor + 2, "{")?
      cursor = payload.next
      return Err(invalid(f"pipeline stage {variant} row lacks semicolon")) unless tok(tokens, cursor)? == ";"
      cursor += 1
      yield f"{variant}|{kind}|{payload.fields.join(",")}"
    }
  }
  ensure_unique(rows, "pipeline schema")
}

## The rows of the `pipeline_stage_schema!` table.
export pure parse_pipeline_schema(file: RustFile) -> Result[List[Str], Error] {
  through_window(file, macro_offset(file, "pipeline_stage_schema", "{")?, "pipeline_stage_schema", pipeline_window)
}

pure resource_window(view: WindowInput) -> Result[List[Str]] {
  let tokens = view.tokens
  let end = macro_end(tokens)?
  var index = 3
  var rows = []
  while index < end {
    let variant = tokens.items[index]
    return Err(invalid(f"unrecognized resource row {repr(variant)}")) unless identifier.matches(variant)
    return Err(invalid(f"resource row {variant} lacks =>")) unless tok(tokens, index + 1)? == "=>"
    index += 2
    return Err(invalid(f"resource row {variant} has no type and rule tuple")) unless tok(tokens, index)? == "("
    let tuple_end = matching(tokens, index)?
    let tuple_parts = split_top_level(tokens.items[index + 1..tuple_end])?
    return Err(invalid(f"resource row {variant} has malformed type and rule")) unless tuple_parts.len() == 2
    let type_expression = token_fingerprint(tuple_parts[0])
    let rule = tuple_parts[1]
    return Err(invalid(f"resource row {variant} has an unknown rule layout")) when rule.len() < 3 or rule[0] != "ResourceRule" or rule[1] != "{"
    let rule_end = matching(whole(rule), 1)?
    return Err(invalid(f"resource row {variant} has trailing rule tokens")) unless rule_end == rule.len() - 1
    var keys = []
    var values = []
    for raw in split_top_level(rule[2..rule_end])? {
      let colon = position(raw, ":") ?? -1
      return Err(invalid(f"resource row {variant} has malformed rule field")) unless colon == 1
      let value = token_fingerprint(raw[colon + 1..])
      if let existing = position(keys, raw[0]) {
        values = [@values[..existing], value, @values[existing + 1..]]
      } else {
        keys += [raw[0]]
        values += [value]
      }
    }
    if keys != RESOURCE_RULE_FIELDS {
      return Err(invalid(f"resource rule layout changed for {variant}: expected=({repr_list(RESOURCE_RULE_FIELDS)[1..-1]}), found=({repr_tuple_body(keys)})"))
    }
    let rules = [f"{RESOURCE_RULE_FIELDS[index_field]}={values[index_field]}" for index_field in range(keys.len())].join(",")
    rows += [f"{variant}|type={type_expression}|{rules}"]
    index = tuple_end + 1
    if index < end {
      return Err(invalid(f"resource row {variant} lacks a comma")) unless tokens.items[index] == ","
      index += 1
    }
  }
  ensure_unique(rows, "resource table")
}

# A Python tuple body: one element keeps its trailing comma.
pure repr_tuple_body(values: List[Str]) -> Str {
  let body = repr_list(values)[1..-1]
  if values.len() == 1 { body + "," } else { body }
}

## The rows of the `resource_table!` table.
export pure parse_resource_table(file: RustFile) -> Result[List[Str], Error] {
  through_window(file, macro_offset(file, "resource_table", "{")?, "resource_table", resource_window)
}

pure stage_window(view: WindowInput) -> Result[List[Str]] {
  let tokens = view.tokens
  let eq = index_of(tokens, "=", 0)?
  let open_index = eq + 1
  return Err(invalid("STREAM_STAGES is no longer an array")) unless tok(tokens, open_index)? == "["
  let end = matching(tokens, open_index)?
  var index = open_index + 1
  let entries: List[Str] = collect {
    while index < end {
      return Err(invalid("unrecognized STREAM_STAGES row")) when tokens.items[index] != "stage" or tok(
        tokens,
        index + 1,
      )? != "("
      let row_end = matching(tokens, index + 1)?
      let row = tokens.items[index + 2..row_end]
      let shaped = row.len() == 9 and row[0..2] == ["StreamStageKind", "::"] and row[3] == "," and row[5] == "," and row[7] == ","
      return Err(invalid(f"unrecognized stream stage row: {row.join(" ")}")) unless shaped
      return Err(invalid("stream stage kind or name is malformed")) when !identifier.matches(row[2]) or !row[4].starts_with(
        "\"",
      )
      return Err(invalid(f"unrecognized stream stage flags for {row[2]}")) when !(row[6] in ["true", "false"]) or !(row[8] in [
        "true",
        "false",
      ])
      yield f"{row[2]}:{row[4]}:{row[6]}:{row[8]}"
      index = row_end + 1
      if index < end and tokens.items[index] == "," { index += 1 }
    }
  }
  ensure_unique(entries, "stream stage table")
}

## The rows of the `STREAM_STAGES` array.
export pure parse_stage_table(file: RustFile) -> Result[List[Str], Error] {
  let markers = candidates(file, "STREAM_STAGES")?
  return Err(layout("'STREAM_STAGES' is not in list")) when markers.is_empty()
  through_window(file, markers[0], "STREAM_STAGES", stage_window)
}

pure effect_window(view: WindowInput) -> Result[List[Str]] {
  let tokens = view.tokens
  let eq = index_of(tokens, "=", 5)?
  return Err(invalid("Effect::ALL is no longer an array")) unless tok(tokens, eq + 1)? == "["
  let end = matching(tokens, eq + 1)?
  let array_tokens = tokens.items[eq + 2..end]
  var index = 0
  let items: List[Str] = collect {
    while index < array_tokens.len() {
      return Err(invalid("unrecognized Effect::ALL item")) unless array_tokens[index..index + 2] == ["Self", "::"]
      yield tok(whole(array_tokens), index + 2)?
      index += 3
      if index < array_tokens.len() {
        return Err(invalid("unrecognized Effect::ALL separator")) unless array_tokens[index] == ","
        index += 1
      }
    }
  }
  ensure_unique(items, "Effect::ALL")
}

## The members of `Effect::ALL`.
export pure parse_effect_all(file: RustFile) -> Result[List[Str], Error] {
  let starts = candidates(file, "const[[:space:]]+ALL[[:space:]]*:[[:space:]]*\\[[[:space:]]*Effect")?
  return Err(invalid(f"expected one Effect::ALL array, found {starts.len()}")) unless starts.len() == 1
  through_window(file, starts[0], "ALL", effect_window)
}

pure builtin_window(view: WindowInput) -> Result[List[Str]] {
  let tokens = view.tokens
  let end = macro_end(tokens)?
  var index = 3
  var items = []
  while index < end {
    return Err(invalid("unrecognized builtin type name row")) unless tokens.items[index] == "("
    let row_end = matching(tokens, index)?
    let fields = split_top_level(tokens.items[index + 1..row_end])?
    let shaped = fields.len() == 2 and fields[0].len() == 1 and identifier.matches(fields[0][0]) and fields[1].len() == 1 and fields[1][0].starts_with("\"")
    return Err(invalid("malformed builtin type name row")) unless shaped
    items += [f"{fields[0][0]}:{fields[1][0]}"]
    index = row_end + 1
    if index < end {
      return Err(invalid("builtin type name rows require commas")) unless tokens.items[index] == ","
      index += 1
    }
  }
  ensure_unique(items, "builtin type name")
}

## The rows of the `builtin_type_names!` table.
export pure parse_builtin_type_names(file: RustFile) -> Result[List[Str], Error] {
  through_window(file, macro_offset(file, "builtin_type_names", "(")?, "builtin_type_names", builtin_window)
}

pure section(tokens: Toks, name: Str, start: Int, end: Int) -> Result[Int] {
  let named = index_of(tokens, name, start, end)?
  index_of(tokens, "{", named + 1, end)
}

pure lowered_window(view: WindowInput) -> Result[List[Str]] {
  let {tokens, file, ..} = view
  let end = macro_end(tokens)?
  let sections = try {
    let rows_open = section(tokens, "rows", 3, end)?
    let rows_end = matching(tokens, rows_open)?
    let aliases_open = section(tokens, "aliases", rows_end + 1, end)?
    let aliases_end = matching(tokens, aliases_open)?
    let custom_open = section(tokens, "custom", aliases_end + 1, end)?
    let custom_end = matching(tokens, custom_open)?
    let reject_open = section(tokens, "reject", custom_end + 1, end)?
    let reject_end = matching(tokens, reject_open)?
    [rows_open, rows_end, aliases_open, aliases_end, custom_open, custom_end, reject_open, reject_end]
  }
  match sections {
    Err(InventoryError.Layout {}) => { return Err(invalid("lowered value schema section missing")) }
    else => {}
  }
  let bounds = sections?
  var rows = []
  var seen_tags: Set[Str] = set.from([])
  var seen_ordinals: Set[Str] = set.from([])
  var cursor = bounds[0] + 1
  while cursor < bounds[1] {
    let tag = tokens.items[cursor]
    return Err(invalid(f"unrecognized lowered value row {repr(tag)}")) when !identifier.matches(tag) or tok(tokens, cursor + 1)? != "="
    let ordinal = tok(tokens, cursor + 2)?
    return Err(invalid(f"malformed lowered value row {tag}")) when !decimal.matches(ordinal) or tok(tokens, cursor + 3)? != "{"
    return Err(invalid(f"duplicate lowered value tag or ordinal {tag}={ordinal}")) when tag in seen_tags or ordinal in seen_ordinals
    seen_tags = seen_tags.add(tag)
    seen_ordinals = seen_ordinals.add(ordinal)
    let row_end = matching(tokens, cursor + 3)?
    let fields_index = index_of(tokens, "fields", cursor + 4, row_end)?
    let fields_open = index_of(tokens, "{", fields_index + 1, row_end)?
    let payload = parse_field_group(tokens, fields_open, "{")?
    let encode_index = index_of(tokens, "encode", payload.next, row_end)?
    let encode_open = index_of(tokens, "{", encode_index + 1, row_end)?
    let encode_arrow = matching(tokens, encode_open)? |> find_top_level(tokens, encode_open + 1, _, "=>")?
    let encoded_variant = self_variant_from_pattern(tokens.items[encode_open + 1..encode_arrow], f"encoded lowered value row {tag}")?
    return Err(invalid(f"lowered value row {tag} encodes {encoded_variant}")) unless encoded_variant == tag
    rows += [f"{tag}={ordinal}|{payload.fields.join(",")}"]
    cursor = row_end + 1
  }

  cursor = bounds[2] + 1
  while cursor < bounds[3] {
    let arrow = find_top_level(tokens, cursor, bounds[3], "=>")?
    let pattern_tokens = tokens.items[cursor..arrow]
    let pattern = token_fingerprint(pattern_tokens)
    let _ = self_variant_from_pattern(pattern_tokens, "lowered value alias")?
    let tag = tok(tokens, arrow + 1)?
    return Err(invalid(f"lowered value alias {pattern} names unknown tag {tag}")) unless tag in seen_tags
    let fields_key = index_of(tokens, "fields", arrow + 2, bounds[3])?
    let fields_open = index_of(tokens, "{", fields_key + 1, bounds[3])?
    let fields_end = matching(tokens, fields_open)?
    let fields = [token_fingerprint(part) for part in split_top_level(tokens.items[fields_open + 1..fields_end])?]
    rows += [f"alias:{pattern}=>{tag}|{fields.join(",")}"]
    cursor = fields_end + 1
    return Err(invalid(f"lowered value alias {pattern} has trailing tokens")) unless tok(tokens, cursor)? == "}"
    cursor += 1
  }

  cursor = bounds[4] + 1
  while cursor < bounds[5] {
    let tag = tokens.items[cursor]
    return Err(invalid(f"unrecognized custom lowered value row {repr(tag)}")) when tok(tokens, cursor + 1)? != "=" or !decimal.matches(tok(tokens, cursor + 2)?)
    let ordinal = tokens.items[cursor + 2]
    return Err(invalid(f"duplicate custom lowered value tag or ordinal {tag}={ordinal}")) when tag in seen_tags or ordinal in seen_ordinals
    seen_tags = seen_tags.add(tag)
    seen_ordinals = seen_ordinals.add(ordinal)
    cursor += 3
    return Err(invalid(f"custom lowered value row {tag} body missing")) unless tok(tokens, cursor)? == "{"
    let custom_end_row = matching(tokens, cursor)?
    var procedure_names = []
    var procedure_tokens = []
    var section_cursor = cursor + 1
    while section_cursor < custom_end_row {
      let procedure = tokens.items[section_cursor]
      return Err(invalid(f"unrecognized custom lowered value procedure {repr(procedure)}")) unless procedure in ["encode", "decode", "verify"]
      return Err(invalid(f"duplicate custom lowered value procedure {procedure}")) when procedure in procedure_names
      return Err(invalid(f"custom lowered value procedure {procedure} body missing")) unless tok(tokens, section_cursor + 1)? == "{"
      let procedure_open = section_cursor + 1
      let procedure_end = matching(tokens, procedure_open)?
      procedure_names += [procedure]
      procedure_tokens += [tokens.items[procedure_open..procedure_end + 1]]
      section_cursor = procedure_end + 1
    }
    return Err(invalid("custom lowered value route requires exactly one encode, decode, and verify procedure")) unless procedure_names.len() == 3
    let encode_tokens = procedure_tokens[position(procedure_names, "encode") ?? 0]
    let encode_arrow = find_top_level(whole(encode_tokens), 1, encode_tokens.len() - 1, "=>")?
    let encoded_variant = self_variant_from_pattern(encode_tokens[1..encode_arrow], f"custom lowered value row {tag}")?
    return Err(invalid(f"custom lowered value row {tag} encodes {encoded_variant}")) unless encoded_variant == tag
    return Err(invalid(f"unrecognized custom lowered value route {tag}")) unless tag == "Set"
    let helper = function_body(file, "decode_set_payload")?
    let encode = token_fingerprint(encode_tokens)
    let decode = token_fingerprint(procedure_tokens[position(procedure_names, "decode") ?? 0])
    let verify = token_fingerprint(procedure_tokens[position(procedure_names, "verify") ?? 0])
    rows += [f"{tag}={ordinal}|custom|encode:{encode}|decode:{decode}|verify:{verify}|decode_set_payload:{helper}"]
    cursor = custom_end_row + 1
  }

  cursor = bounds[6] + 1
  while cursor < bounds[7] {
    let arrow = find_top_level(tokens, cursor, bounds[7], "=>")?
    for pattern_tokens in split_top_level(tokens.items[cursor..arrow], "|")? {
      let _ = self_variant_from_pattern(pattern_tokens, "rejected lowered value pattern")?
      rows += ["reject:" + token_fingerprint(pattern_tokens)]
    }
    cursor = arrow + 1
    return Err(invalid("lowered value reject row has no body")) unless tok(tokens, cursor)? == "{"
    cursor = matching(tokens, cursor)? + 1
    if cursor < bounds[7] {
      return Err(invalid("lowered value reject rows require commas")) unless tokens.items[cursor] == ","
      cursor += 1
    }
  }
  ensure_unique(rows, "lowered value schema")
}

## The codec rows of the `lowered_value_schema!` table, before they are reconciled with `LoweredValue`.
export pure parse_lowered_value_schema(file: RustFile) -> Result[List[Str], Error] {
  through_window(file, macro_offset(file, "lowered_value_schema", "{")?, "lowered_value_schema", lowered_window)
}

pure lowered_value_variant_name(item: Str) -> Result[Str] {
  let found = identifier_prefix.find(item)
  return Err(invalid(f"malformed LoweredValue variant {repr(item)}")) when found.is_empty()
  Ok(found[0].text)
}

pure lowered_value_payload(item: Str) -> Result[Str] {
  let name = lowered_value_variant_name(item)?
  let size = item.byte_len()
  let body = item.byte_slice(name.byte_len() + 1, length: size - name.byte_len() - 2)
  return Ok(body) when size >= name.byte_len() + 2 and item.starts_with(name + "(") and item.ends_with(")")
  return Ok(body) when size >= name.byte_len() + 2 and item.starts_with(name + "{") and item.ends_with("}")
  Ok("")
}

# Python's `str.partition`: the text before and after the first separator, or the whole text and null.
pure partition(text: Str, separator: Str) -> Parted {
  if let offset = text.find(separator) {
    Parted(head: text.byte_slice(0, length: offset), tail: text.byte_slice(offset + separator.byte_len()))
  } else {
    Parted(head: text, tail: null)
  }
}

## Require one codec route for each live value variant and bind custom routes to their payloads.
export pure reconcile_lowered_value_routes(enum_items: List[Str], schema_items: List[Str]) -> Result[List[Str], Error] {
  let route_names: List[Str] = collect {
    for item in schema_items {
      if item.starts_with("alias:") {
        let pattern = token_fingerprint_at(item, 6)?
        return Err(invalid(f"unrecognized lowered value alias route {item}")) unless item.byte_slice(
          pattern.end,
          length: 2,
        ) == "=>"
        yield self_variant_from_pattern(pattern.tokens, "lowered value alias")?
      } else if item.starts_with("reject:") {
        let pattern = token_fingerprint_at(item, 7)?
        return Err(invalid(f"unrecognized lowered value reject route {item}")) unless pattern.end == item.byte_len()
        yield self_variant_from_pattern(pattern.tokens, "rejected lowered value")?
      } else {
        let parts = partition(item, "|")
        let row = partition(parts.head, "=")
        return Err(invalid(f"malformed lowered value schema route {item}")) when parts.tail == null or row.tail == null or !decimal.matches(
          row.tail,
        )
        yield row.head
      }
    }
  }
  let _ = ensure_unique(route_names, "LoweredValue codec routes")?
  let variants = [lowered_value_variant_name(item)? for item in enum_items]
  let _ = ensure_unique(variants, "LoweredValue variants")?
  let routes = set.from(route_names)
  let live = set.from(variants)
  if routes != live {
    let missing = sorted([name for name in variants if !(name in routes)])
    let unknown = sorted([name for name in route_names if !(name in live)])
    return Err(invalid(f"LoweredValue codec routes differ from the live enum: missing={repr_list(missing)}, unknown={repr_list(unknown)}"))
  }
  let reconciled: List[Str] = collect {
    for item in schema_items {
      let parts = partition(item, "|")
      let variant = partition(parts.head, "=").head
      let details = parts.tail ?? ""
      if parts.tail != null and details.starts_with("custom") {
        let payload = lowered_value_payload(enum_items[position(variants, variant) ?? 0])?
        return Err(invalid(f"custom LoweredValue route {variant} has no enum payload")) when payload == ""
        let ordinal = partition(parts.head, "=").tail ?? ""
        yield f"{variant}={ordinal}|custom:{payload}{details.byte_slice(6)}"
      } else {
        yield item
      }
    }
  }
  Ok(reconciled)
}

pure struct_window(view: WindowInput) -> Result[List[Str]] {
  let {tokens, name, ..} = view
  var opening = -1
  var index = 2
  while opening < 0 {
    if index >= tokens.items.len() {
      return Err(short()) unless tokens.complete
      return Err(invalid(f"body missing for struct {name}"))
    }
    if tokens.items[index] in ["{", "(", ";"] { opening = index }
    index += 1
  }
  return Err(invalid(f"body missing for struct {name}")) when tokens.items[opening] == ";"
  let closing = matching(tokens, opening)?
  var fields = []
  for piece in split_top_level(tokens.items[opening + 1..closing])? {
    let raw = if !piece.is_empty() and piece[0] == "pub" { piece[1..] } else { piece }
    if tokens.items[opening] == "(" {
      fields += [f"{fields.len()}:{token_fingerprint(raw)}"]
    } else {
      let colon = find_top_level(whole(raw), 0, raw.len(), ":")?
      return Err(invalid(f"unrecognized field in struct {name}")) unless colon == 1 and identifier.matches(raw[0])
      fields += [f"{raw[0]}:{token_fingerprint(raw[colon + 1..])}"]
    }
  }
  ensure_unique(fields, name)
}

## The fields of a Rust struct as normalized tokens.
export pure extract_struct_fields(file: RustFile, name: Str) -> Result[List[Str], Error] {
  let found = candidates(file, "struct[[:space:]]+" + name)?
  return Err(invalid(f"expected one struct {name}, found {found.len()}")) unless found.len() == 1
  through_window(file, found[0], name, struct_window)
}

# The body of the function that starts at `function`, searched before `end`, as Python found it.
pure function_body_at(tokens: Toks, function: Int, end: Int, name: Str) -> Result[List[Str]] {
  var opening = -1
  var index = function + 2
  while opening < 0 and index < end {
    let token = tok(tokens, index)?
    if token in ["{", ";"] { opening = index }
    index += 1
  }
  return Err(short()) when opening < 0 and !tokens.complete and end > tokens.items.len()
  return Err(invalid(f"body missing for function {name}")) when opening < 0 or tokens.items[opening] != "{"
  Ok(tokens.items[opening..matching(tokens, opening)? + 1])
}

pure module_function_window(view: WindowInput) -> Result[List[Str]] {
  let {tokens, name, ..} = view
  function_body_at(tokens, 0, if tokens.complete { tokens.items.len() } else { tokens.items.len() + 1 }, name)
}

# Each `fn name` inside the impl body that opens this window: its body fingerprint, or `!` and the
# failure that the body lookup reports.
pure impl_window(view: WindowInput) -> Result[List[Str]] {
  let {tokens, name, ..} = view
  let impl_open = index_of(tokens, "{", 2) ?? -1
  if impl_open < 0 {
    return Err(short()) unless tokens.complete
    return Ok(["missing"])
  }
  let scope_end = matching(tokens, impl_open)?
  let bodies = collect {
    for index in range(impl_open + 1, scope_end - 1) {
      continue unless tokens.items[index] == "fn" and tokens.items[index + 1] == name
      match function_body_at(tokens, index, scope_end, name) {
        Ok(body) => yield "ok:" + token_fingerprint(body)
        Err(failure) => yield "!" + failure.message
      }
    }
  }
  Ok(bodies)
}

## The body tokens of a function, in the module or in the bodies of one impl type.
export pure function_tokens(file: RustFile, name: Str, impl_name: Str? = null) -> Result[List[Str], Error] {
  if let owner_name = impl_name {
    let impls = candidates(file, "impl[[:space:]]+" + owner_name)?
    return Err(invalid(f"expected one impl {owner_name}, found 0")) when impls.is_empty()
    let bodies: List[Str] = collect {
      for offset in impls {
        let found = through_window(file, offset, name, impl_window)?
        return Err(invalid(f"impl body missing for {owner_name}")) when found == ["missing"]
        yield @found
      }
    }
    return Err(invalid(f"expected one {name} function in {owner_name}, found {bodies.len()}")) unless bodies.len() == 1
    return Err(invalid(bodies[0][1..])) when bodies[0].starts_with("!")
    return Ok(token_fingerprint_at("tokens:" + bodies[0].byte_slice(10), 0)?.tokens)
  }
  let found = candidates(file, "fn[[:space:]]+" + name)?
  return Err(invalid(f"expected one {name} function in module, found {found.len()}")) unless found.len() == 1
  through_window(file, found[0], name, module_function_window)
}

## The normalized token fingerprint of a function body.
export pure function_body(file: RustFile, name: Str, impl_name: Str? = null) -> Result[Str, Error] {
  Ok(token_fingerprint(function_tokens(file, name, impl_name)?))
}

pure constant_window(view: WindowInput) -> Result[List[Str]] {
  let tokens = view.tokens
  let equals = index_of(tokens, "=", 2)?
  let end = index_of(tokens, ";", equals + 1)?
  Ok([token_fingerprint(tokens.items[equals + 1..end])])
}

pure constant_value(file: RustFile, name: Str) -> Result[Str] {
  let found = candidates(file, "const[[:space:]]+" + name)?
  return Err(invalid(f"expected one const {name}, found {found.len()}")) unless found.len() == 1
  Ok(through_window(file, found[0], name, constant_window)?[0])
}

pure fields_row(file: RustFile, name: Str) -> Result[Str] { Ok(name + "{" + extract_struct_fields(file, name)?.join(",") + "}") }

## The callable struct layouts and normalized bodies of the callable construction and compatibility rules.
export pure parse_callable_contract(file: RustFile) -> Result[List[Str], Error] {
  var items = [fields_row(file, "CallableType")?, fields_row(file, "CallableParamType")?, fields_row(file, "TypedCallable")?]
  for name in ["from_type_expr", "type_expr_error", "mismatch"] {
    items += [f"TypedCallable::{name}{function_body(file, name, "TypedCallable")?}"]
  }
  items += [f"callable_return_fits{function_body(file, "callable_return_fits")?}"]
  ensure_unique(items, "callable contract")
}

## The parameter flag constants and normalized bodies of signature interning and decoding.
export pure parse_callable_encoding(file: RustFile) -> Result[List[Str], Error] {
  var items = [f"{name}={constant_value(file, name)?}" for name in ["PARAM_DEFAULTED", "PARAM_REST", "MODULE_EXPORT_OPTIONAL"]]
  for name in ["intern_signature", "intern_signature_key", "to_signature", "normalized_effects", "signature_effect_count"] {
    items += [f"{name}{function_body(file, name)?}"]
  }
  ensure_unique(items, "callable encoding")
}

## The stage parameter enums, record fields, default constant, and policy functions.
export pure parse_stream_parameters(file: RustFile) -> Result[List[Str], Error] {
  let items = [
    f"StageParameterType={extract_enum(file, "StageParameterType")?.join(",")}",
    f"StageParameterDefault={extract_enum(file, "StageParameterDefault")?.join(",")}",
    f"StageParameterValidation={extract_enum(file, "StageParameterValidation")?.join(",")}",
    fields_row(file, "StageParameter")?,
    f"DEFAULT_PAR_MAP_WORKERS={constant_value(file, "DEFAULT_PAR_MAP_WORKERS")?}",
    f"stage_parameters{function_body(file, "stage_parameters")?}",
    f"stage_accepts_callable{function_body(file, "stage_accepts_callable")?}",
  ]
  ensure_unique(items, "stream parameter contract")
}

pure macro_rules_window(view: WindowInput) -> Result[List[Str]] {
  let tokens = view.tokens
  let opening = index_of(tokens, "{", 3)?
  Ok([token_fingerprint(tokens.items[opening..matching(tokens, opening)? + 1])])
}

pure invocation_name_window(view: WindowInput) -> Result[List[Str]] {
  let tokens = view.tokens
  return Ok([tokens.items[3]]) when tokens.items.len() > 3
  return Err(short()) unless tokens.complete
  Ok([])
}

## The ID sentinel, the `ir_id!` macro body, and every ID the macro declares.
export pure parse_indexed_id_layout(file: RustFile) -> Result[List[Str], Error] {
  let macros = candidates(file, "macro_rules[[:space:]]*![[:space:]]*ir_id")?
  return Err(invalid(f"expected one ir_id macro, found {macros.len()}")) unless macros.len() == 1
  let macro_body = through_window(file, macros[0], "ir_id", macro_rules_window)?[0]
  let names: List[Str] = collect {
    for offset in candidates(file, "ir_id[[:space:]]*![[:space:]]*\\(", bounded: false)? {
      for name in through_window(file, offset, "ir_id", invocation_name_window)? {
        return Err(invalid(f"unrecognized ir_id invocation {repr(name)}")) unless identifier.matches(name)
        yield name
      }
    }
  }
  ensure_unique([f"IR_NONE={constant_value(file, "IR_NONE")?}", f"ir_id!={macro_body}", f"ids={names.join(",")}"], "indexed ID layout")
}

## The compact indexed range and location layouts and their bound and span-conversion methods.
export pure parse_indexed_range_layout(file: RustFile) -> Result[List[Str], Error] {
  ensure_unique([
    fields_row(file, "IrData")?,
    fields_row(file, "IrRange")?,
    fields_row(file, "IrLocation")?,
    f"IrData::ZERO={constant_value(file, "ZERO")?}",
    f"IrData::new{function_body(file, "new", "IrData")?}",
    f"IrData::from_range{function_body(file, "from_range", "IrData")?}",
    f"IrData::range{function_body(file, "range", "IrData")?}",
    f"IrRange::new{function_body(file, "new", "IrRange")?}",
    f"IrRange::bounds{function_body(file, "bounds", "IrRange")?}",
    f"IrLocation::from_span{function_body(file, "from_span", "IrLocation")?}",
  ], "indexed range layout")
}

## The source location layouts and the span constructor and range methods.
export pure parse_source_location_layout(file: RustFile) -> Result[List[Str], Error] {
  var items = [fields_row(file, "SourceId")?, fields_row(file, "Span")?, fields_row(file, "SourceLocation")?]
  for name in ["new", "raw"] { items += [f"SourceId::{name}{function_body(file, name, "SourceId")?}"] }
  for name in ["new", "at", "set_start", "set_end", "shift_start", "start", "end", "range", "is_empty"] {
    items += [f"Span::{name}{function_body(file, name, "Span")?}"]
  }
  ensure_unique(items, "source location layout")
}

## The indexed type pool: tags, payload classes, keys, pool fields, and the interning functions.
export pure parse_indexed_type_pool_schema(file: RustFile) -> Result[List[Str], Error] {
  let helpers = ["has_no_payload", "has_one_type", "has_one_name"]
  let variants = extract_enum(file, "TypeTag")?
  let known = set.from(variants)
  var classified = []
  for helper in helpers {
    let body = function_tokens(file, helper, "TypeTag")?
    let members = collect {
      for index in range(body.len() - 2) { yield body[index + 2] when body[index] == "Self" and body[index + 1] == "::" }
    }
    let _ = ensure_unique(members, f"TypeTag::{helper}")?
    let unknown = sorted([member for member in members if !(member in known)])
    return Err(invalid(f"TypeTag::{helper} names unknown variants {repr_list(unknown)}")) unless unknown.is_empty()
    classified += [members]
  }
  let combined = [variant for members in classified for variant in members]
  let _ = ensure_unique(combined, "TypeTag payload classes")?
  let classes = set.from(combined)
  let special = [variant for variant in variants if !(variant in classes)]
  let buckets = [f"{helpers[index].byte_slice(4)}:{classified[index].join(",")}" for index in range(helpers.len())].join(";")
  var items = [
    f"TypeTag={variants.join(",")}",
    f"payload-buckets={buckets};other:{special.join(",")}",
    f"TypeKey={extract_enum(file, "TypeKey")?.join(",")}",
    fields_row(file, "SemanticPools")?,
  ]
  for name in helpers { items += [f"TypeTag::{name}{function_body(file, name, "TypeTag")?}"] }
  for name in ["intern_type", "verify_type_raw", "to_type_inner"] { items += [f"{name}{function_body(file, name)?}"] }
  items += [f"SemanticPools::verify{function_body(file, "verify", "SemanticPools")?}"]
  ensure_unique(items, "indexed type pool schema")
}

pure next_token_window(view: WindowInput) -> Result[List[Str]] {
  let tokens = view.tokens
  return Ok([tokens.items[2]]) when tokens.items.len() > 2
  return Err(short()) unless tokens.complete
  Ok([])
}

## The names that follow each `pub enum` in a Rust source.
export pure discover_public_enums(file: RustFile) -> Result[Set[Str], Error] {
  var names: Set[Str] = set.from([])
  for offset in candidates(file, "pub[[:space:]]+enum")? {
    for name in through_window(file, offset, "enum", next_token_window)? { names = names.add(name) }
  }
  Ok(names)
}

## The live items of one owner, by its extractor.
export pure extract_owner(file: RustFile, spec: OwnerSpec) -> Result[List[Str], Error] {
  match spec.extractor {
    "rust-enum" => extract_enum(file, spec.declaration)
    "stream-stage-table" => parse_stage_table(file)
    "instruction-schema" => parse_instruction_schema(file)
    "pattern-schema" => parse_pattern_schema(file)
    "driver-schema" => parse_driver_schema(file)
    "pipeline-stage-schema" => parse_pipeline_schema(file)
    "resource-table" => parse_resource_table(file)
    "lowered-value-schema" => parse_lowered_value_schema(file)
    "effect-all" => parse_effect_all(file)
    "builtin-type-names" => parse_builtin_type_names(file)
    "callable-contract" => parse_callable_contract(file)
    "callable-encoding" => parse_callable_encoding(file)
    "stream-parameters" => parse_stream_parameters(file)
    "indexed-id-layout" => parse_indexed_id_layout(file)
    "indexed-range-layout" => parse_indexed_range_layout(file)
    "source-location-layout" => parse_source_location_layout(file)
    "indexed-type-pool-schema" => parse_indexed_type_pool_schema(file)
    else => Err(invalid(f"unknown extractor {spec.extractor}"))
  }
}

# The text of an `OSError` as the earlier Python checker printed it.
pure os_error(file: Path, failure: Error) -> Str {
  return f"[Errno 2] No such file or directory: {repr(file.display())}" when failure is NotFound
  return f"[Errno 13] Permission denied: {repr(file.display())}" when failure is PermissionDenied
  let parts = os_error_text.captures(failure.message)
  return failure.message when parts.is_empty()
  f"[Errno {parts[2]}] {parts[1]}: {repr(file.display())}"
}

proc read_text(file: Path) [fs] -> Result[Str] {
  match file.read_text() {
    Ok(text) => Ok(text)
    Err(failure) => Err(invalid(os_error(file, failure)))
  }
}

proc read_rust(root: Path, relative: Str) [fs, error] -> Result[RustFile] { rust_file(read_text(fp"{root}/{relative}")?) }

pure set_difference(left: Set[Str], right: Set[Str]) -> List[Str] { sorted([item for item in left.to_list() if !(item in right)]) }

## The live items of every owner, keyed by owner id.
export proc expected_owner_items(root: Path) [fs, error] -> Result[Map[Str, List[Str]], Error] {
  let arena_names = discover_public_enums(read_rust(root, "src/syntax/arena.rs")?)?
  let arena_enums = set.from(ARENA_ENUMS)
  if arena_names != arena_enums {
    return Err(invalid(f"public arena enum owner layout changed; added={repr_list(set_difference(arena_names, arena_enums))}, removed={repr_list(set_difference(arena_enums, arena_names))}"))
  }
  let node_names = discover_public_enums(read_rust(root, "src/syntax/node.rs")?)?
  let node_enums = set.from(NODE_ENUMS)
  if node_names != node_enums {
    return Err(invalid(f"public syntax enum owner layout changed; added={repr_list(set_difference(node_names, node_enums))}, removed={repr_list(set_difference(node_enums, node_names))}"))
  }
  var files: Map[Str, RustFile] = {}
  var expected: Map[Str, List[Str]] = {}
  for spec in owner_specs() {
    if !(spec.source in files) { files = files.set(spec.source, read_rust(root, spec.source)?) }
    let extracted = extract_owner(files.get(spec.source)?, spec)
    if let Err(InventoryError.Layout {message}) = extracted {
      return Err(invalid(f"unrecognized layout for {spec.id}: {message}"))
    }

    let items = extracted?
    return Err(invalid(f"owner {spec.id} has no inventoried items")) when items.is_empty()
    expected = expected.set(spec.id, items)
  }
  Ok(expected.set("ir.values", reconcile_lowered_value_routes(expected.get("ir.lowered_value")?, expected.get("ir.values")?)?))
}

pure text_list(value: Any) -> List[Str]? {
  return null unless value is List[Any]
  let items = value.require(List[Any]) ?? []
  let texts = [item.require(Str) ?? "" for item in items if item is Str]
  if texts.len() == items.len() { texts } else { null }
}

## Fail when an inventoried owner list differs from its live items.
export pure compare_owner_items(owner_id: Str, inventoried: Any, live: List[Str]) -> Result[Unit, Error] {
  let items = text_list(inventoried) ?? ["\u{0}"]
  return Err(invalid(f"owner items for {owner_id} must be strings")) when items == ["\u{0}"] and text_list(inventoried) == null
  let _ = ensure_unique(items, owner_id)?
  if items != live {
    let missing = set_difference(set.from(live), set.from(items))
    let stale = set_difference(set.from(items), set.from(live))
    return Err(invalid(f"owner drift in {owner_id}: missing={repr_list(missing[..8])}, stale={repr_list(stale[..8])}"))
  }
  Ok()
}

# A Lean character literal that starts at `start` ends at the returned offset; -1 when it is not one.
# A non-ASCII character before the quote counts as alphanumeric, as Lean names use such letters.
pure lean_char_literal_end(source: Str, start: Int) -> Int {
  let size = source.byte_len()
  if start > 0 {
    let before = source.byte_at(start - 1) ?? 0
    return -1 when ident_byte(before) or before == 39 or before >= 128
  }
  var index = start + 1
  let first = source.byte_at(index) ?? 10
  return -1 when index >= size or first == 13 or first == 10
  if first == 92 {
    index += 1
    let escaped_byte = source.byte_at(index) ?? 10
    return -1 when index >= size or escaped_byte == 13 or escaped_byte == 10
    if source.byte_slice(index, length: 2) == "u{" {
      index += 2
      while index < size and !((source.byte_at(index) ?? 0) in [125, 13, 10]) { index += 1 }
      return -1 when index >= size or source.byte_at(index) != 125
    }
    index += char_width(source, index)
  } else {
    index += char_width(source, index)
  }
  if index < size and source.byte_at(index) == 39 { index + 1 } else { -1 }
}

## Lean source with each comment blanked; every line break stays where it was.
export pure strip_lean_comments(source: Str) -> Result[Str, Error] {
  let size = source.byte_len()
  let events = [found.start for found in regex.find_bytes("[\"'\\\\]", bytes.from_text(source), extended: true)?]
  let total = events.len()
  var cursor = 0
  var kept = 0
  var event = 0
  var dashes = -1
  var opens = -1
  let pieces: List[Str] = collect {
    while cursor < size {
      if dashes < cursor { dashes = source.find("--", start: cursor) ?? size }
      if opens < cursor { opens = source.find("/-", start: cursor) ?? size }
      while event < total and events[event] < cursor { event += 1 }
      let quote = if event < total { events[event] } else { size }
      let offset = if dashes < opens { dashes } else { opens }
      if quote < offset {
        event += 1
        let byte = source.byte_at(quote) ?? 0
        if byte == 39 {
          let end = lean_char_literal_end(source, quote)
          cursor = if end < 0 { quote + 1 } else { end }
        } else if byte == 34 {
          var scan = quote + 1
          var closed = false
          while event < total {
            let place = events[event]
            event += 1
            continue when place < scan
            let kind = source.byte_at(place) ?? 0
            if kind == 92 {
              scan = place + 1 + char_width(source, place + 1)
            } else if kind == 34 {
              scan = place + 1
              closed = true
              break
            }
          }

          cursor = if closed { scan } else { size }
        } else {
          cursor = quote + 1
        }

        continue
      }

      break when offset >= size
      yield source.byte_slice(kept, length: offset - kept)
      if offset == dashes {
        let newline = source.find("\n", start: offset) ?? size
        let carriage = source.find("\r", start: offset) ?? size
        let end = if carriage < newline { carriage } else { newline }
        yield " "
        kept = end
        cursor = end
      } else {
        var depth = 1
        var scan = offset + 2
        while depth > 0 and scan < size {
          let nested = source.find("/-", start: scan) ?? size
          let closing = source.find("-/", start: scan) ?? size
          if nested < closing {
            depth += 1
            scan = nested + 2
          } else if closing < size {
            depth -= 1
            scan = closing + 2
          } else {
            scan = size
          }
        }

        let comment = source.byte_slice(offset, length: scan - offset)
        yield if "\n" in comment or "\r" in comment { comment_text.replace(comment, with: " ") } else { " " }
        kept = scan
        cursor = scan
      }
    }

    yield source.byte_slice(kept)
  }
  Ok(pieces.join(""))
}

pure namespace_scope(scopes: List[Scope]) -> Str? {
  var found = null
  for scope in scopes {
    if scope.kind == "namespace" and (scope.name ?? "") != "" { found = scope.name }
  }
  found
}

pure captured(found: List[Str], index: Int) -> Str? {
  let value = found.get(index) ?? ""
  if value == "" { null } else { value }
}

## Theorems, definitions, and imports that a Lean source declares outside comments, with namespaces applied.
export pure lean_declarations(source: Str) -> Result[LeanDeclarations, Error] {
  let stripped = strip_lean_comments(source)?
  let found = regex.find_bytes(lean_candidate_lines, bytes.from_text(stripped), extended: true)?
  var scopes: List[Scope] = []
  var theorems: Set[Str] = set.from([])
  var definitions: Set[Str] = set.from([])
  var imports: Set[Str] = set.from([])
  var current = null
  for candidate in found {
    let start = if stripped.byte_at(candidate.start) == 10 { candidate.start + 1 } else { candidate.start }
    let line = stripped.byte_slice(start, length: candidate.end - start)
    let trimmed = line.trim()
    if trimmed.starts_with("theorem") or trimmed.starts_with("def") {
      let theorem = trimmed.starts_with("theorem")
      let declared = (if theorem { lean_theorem } else { lean_definition }).captures(line)
      continue when declared.is_empty()
      let qualified = if let outer = current { f"{outer}.{declared[1]}" } else { declared[1] }
      if theorem { theorems = theorems.add(qualified) } else { definitions = definitions.add(qualified) }
    } else if trimmed.starts_with("import ") {
      for name in trimmed.byte_slice(7).words() { imports = imports.add(name) }
    } else if trimmed.starts_with("namespace") {
      let namespace_match = lean_namespace.captures(line)
      continue when namespace_match.is_empty()
      let name = namespace_match[1]
      let qualified = if name.starts_with("Xsh.") or name == "Xsh" { name } else if let outer = current { f"{outer}.{name}" } else { name }
      scopes += [Scope(kind: "namespace", name: qualified)]
      current = qualified
    } else if trimmed.starts_with("section") {
      let section_match = lean_section.captures(line)
      if !section_match.is_empty() { scopes += [Scope(kind: "section", name: captured(section_match, 1))] }
    } else if trimmed.starts_with("mutual") {
      if lean_mutual.matches(line) { scopes += [Scope(kind: "mutual", name: null)] }
    } else if trimmed.starts_with("end") {
      let end_match = lean_end.captures(line)
      continue when end_match.is_empty()
      if let closing = captured(end_match, 1) {
        var index = scopes.len() - 1
        while index >= 0 {
          let name = scopes[index].name ?? ""
          if name != "" and (name == closing or name.split(".")[-1] == closing) {
            scopes = scopes[..index]
            break
          }
          index -= 1
        }
      } else if !scopes.is_empty() {
        scopes = scopes[..-1]
      }
      current = namespace_scope(scopes)
    }
  }
  Ok(LeanDeclarations(theorems:, definitions:, imports:))
}

# ---------------------------------------------------------------------------------------------------------
# Decoded JSON values. The checker reads `formal/coverage.json` as data of unknown shape.

pure fields_of(value: Any) -> Set[Str]? {
  if let record is Record = value {
    set.from(record.keys())
  } else {
    null
  }
}

pure has_shape(value: Any, keys: List[Str]) -> Bool {
  if let present = fields_of(value) { present == set.from(keys) } else { false }
}

pure at(value: Any, key: Str) -> Any {
  if let record is Record = value {
    record.get(key) ?? null
  } else {
    null
  }
}

pure text_of(value: Any) -> Str? {
  if let text is Str = value {
    text
  } else {
    null
  }
}

pure items_of(value: Any) -> List[Any]? {
  if let items is List[Any] = value {
    items
  } else {
    null
  }
}

pure int_of(value: Any) -> Int? {
  if let number is Int = value {
    number
  } else {
    null
  }
}

# True when a JSON value is the text `expected`, or JSON null when `expected` is null.
pure same_text(value: Any, expected: Str?) -> Bool {
  if let wanted = expected { text_of(value) == wanted } else { value is Null }
}

# Python's `str()` of a decoded JSON value.
pure str_any(value: Any) -> Str { text_of(value) ?? repr_any(value) }

pure require_text(value: Any, description: Str) -> Result[Str] {
  let text = text_of(value) ?? ""
  return Err(invalid(f"{description} must be nonempty text")) when text.trim() == ""
  Ok(text)
}

pure qualified_names(value: Any, description: Str, minimum: Int) -> Result[List[Str]] {
  let failure = invalid(f"{description} must list at least {minimum} distinct declarations")
  let items = items_of(value) ?? []
  return Err(failure) when !(value is List[Any]) or items.len() < minimum
  let names = [text_of(item) ?? "" for item in items]
  return Err(failure) when ![name for name in names if name.trim() == ""].is_empty() or set.from(names).len() != names.len()
  Ok(names)
}

# Python's `str.splitlines()`: every line boundary that Python knows, with no final empty line.
pure python_lines(text: Str) -> List[Str] {
  let unified = python_line_break.replace(text, with: "\n")
  let lines = unified.split("\n")
  if lines[-1] == "" { lines[..-1] } else { lines }
}

## Decode the JSON file `file`; a repeated object key is an error.
export proc load_json(file: Path) [fs] -> Result[Any, Error] {
  let text = file.read_text() ?? { |failure| return Err(invalid(f"cannot read {file}: {os_error(file, failure)}")) }
  match json.decode(text) {
    Ok(value) => Ok(value)
    Err(failure) => {
      let duplicate = duplicate_key.captures(failure.message)
      return Err(invalid(f"duplicate JSON object key {repr(duplicate[1])}")) unless duplicate.is_empty()
      Err(invalid(f"cannot read {file}: {failure.message}"))
    }
  }
}

# ---------------------------------------------------------------------------------------------------------
# The theorem plan and the Lean modules.

## Uppercase theorem IDs from the G0-G10 sections of the plan, each with its gate.
export pure required_plan_obligations(plan: Str) -> Result[Map[Str, Str], Error] {
  let headings = plan_heading.find(plan)
  return Err(invalid("Lean plan has no recognized G0-G10 sections")) when headings.is_empty()
  var obligations: Map[Str, Str] = {}
  for index in range(headings.len()) {
    let heading = headings[index]
    let gate = heading.text.words()[1]
    let stop = if index + 1 < headings.len() { headings[index + 1].start } else { plan.byte_len() }
    let body = plan.byte_slice(heading.end, length: stop - heading.end)
    for code in plan_code.find(body) {
      var prefix = null
      for part in code.text.byte_slice(1, length: code.text.byte_len() - 2).split("/") {
        let explicit = plan_explicit_id.find(part)
        if !explicit.is_empty() {
          let id = explicit[0].text
          return Err(invalid(f"duplicate plan obligation {id}")) when id in obligations
          obligations = obligations.set(id, gate)
          let pieces = id.split("-")
          prefix = pieces[..-1].join("-") + "-"
        } else if let shared = prefix {
          continue unless plan_suffix.matches(part.trim())
          let id = shared + part.trim()
          return Err(invalid(f"duplicate plan obligation {id}")) when id in obligations
          obligations = obligations.set(id, gate)
        }
      }
    }
  }
  Ok(obligations)
}

## The Lean modules below `formal_root` by module name; the `scripts` tree holds no modules.
export proc lean_module_sources(formal_root: Path) [fs, error] -> Result[Map[Str, Path], Error] {
  var modules: Map[Str, Path] = {}
  return Ok(modules) unless formal_root.is_dir() ?? false
  for entry in fs.walk(formal_root, gitignore: false, stat: false, hidden: true)? {
    continue unless entry.name.ends_with(".lean") and entry.name != ".lean"
    let relative = entry.path.relative_to(formal_root).display()
    let parts = relative.split("/")
    continue when "scripts" in parts
    modules = modules.set(relative.byte_slice(0, length: relative.byte_len() - 5).split("/").join("."), entry.path)
  }
  Ok(modules)
}

proc lean_index(root: Path) [fs, error] -> Result[Lean] {
  let modules = lean_module_sources(fp"{root}/formal")?
  return Err(invalid("Lean root module Xsh is missing")) unless "Xsh" in modules
  lean_of(root, modules)
}

## Read the declarations of the Lean `modules` of the checkout at `root`.
export proc lean_of(root: Path, modules: Map[Str, Path]) [fs, error] -> Result[Lean, Error] {
  var declarations: Map[Str, LeanDeclarations] = {}
  for unit in modules.keys() {
    declarations = declarations.set(unit, lean_declarations(read_text(modules.get(unit)?)?)?)
  }
  Ok(Lean(root:, modules:, declarations:))
}

## The live state of the checkout at `root`: owner items and the Lean modules that `Xsh` imports.
export proc live_state(root: Path) [fs, error] -> Result[Live, Error] {
  let lean = lean_index(root)?
  Ok(Live(owners: expected_owner_items(root)?, lean:, reachable: reachable_lean_modules(lean)?))
}

## The modules that the root module `Xsh` imports, directly or through other modules.
export pure reachable_lean_modules(lean: Lean) -> Result[Set[Str], Error] {
  var reachable = set.from(["Xsh"])
  var pending = ["Xsh"]
  while !pending.is_empty() {
    let unit = pending[-1]
    pending = pending[..-1]
    for imported in sorted(lean.declarations.get(unit)?.imports.to_list()) {
      continue unless imported in lean.modules and !(imported in reachable)
      reachable = reachable.add(imported)
      pending += [imported]
    }
  }
  Ok(reachable)
}

pure validate_artifact_certificates(certificates: Any, lean: Lean, reachable: Set[Str]) -> Result[Certified] {
  return Err(invalid("artifact_certificates must be an array")) unless certificates is List[Any]
  var ids: Set[Str] = set.from([])
  var declarations: Set[Str] = set.from([])
  var modules: Set[Str] = set.from([])
  for entry in items_of(certificates) ?? [] {
    return Err(invalid("artifact certificate row has an invalid shape")) unless has_shape(entry, ARTIFACT_CERTIFICATE_KEYS)
    let id = require_text(at(entry, "id"), "artifact certificate id")?
    return Err(invalid(f"duplicate artifact certificate id {id}")) when id in ids
    ids = ids.add(id)
    return Err(invalid(f"artifact certificate {id} must use ARTIFACT_CERTIFIED")) unless same_text(at(entry, "evidence_class"), "ARTIFACT_CERTIFIED")
    let kind = text_of(at(entry, "artifact_kind")) ?? ""
    return Err(invalid(f"artifact certificate {id} names an unknown artifact kind {repr_any(at(entry, "artifact_kind"))}")) unless kind in ARTIFACT_KINDS
    for field in ["proposition", "boundary"] { let _ = require_text(at(entry, field), f"artifact certificate {id} {field}")? }
    for field in ["artifact_module", "module"] {
      let name = text_of(at(entry, field)) ?? ""
      return Err(invalid(f"artifact certificate {id} {field} must name an Xsh module")) unless name.starts_with("Xsh.")
      return Err(invalid(f"artifact certificate {id} names missing module {name}")) unless name in lean.modules
      return Err(invalid(f"unreachable artifact certificate module {name}")) unless name in reachable
    }
    let artifact_module = text_of(at(entry, "artifact_module")) ?? ""
    let unit = text_of(at(entry, "module")) ?? ""
    let definitions = lean.declarations.get(artifact_module)?.definitions
    for name in qualified_names(at(entry, "artifact_definitions"), f"artifact certificate {id} definitions", 1)? {
      return Err(invalid(f"artifact certificate {id} identity is not a definition in {artifact_module}: {name}")) unless name in definitions
    }
    let theorems = lean.declarations.get(unit)?.theorems
    let certificate = require_text(at(entry, "certificate"), f"artifact certificate {id} theorem")?
    let supporting = qualified_names(at(entry, "supporting_theorems"), f"artifact certificate {id} supporting theorems", 0)?
    let rejection = qualified_names(at(entry, "rejection_theorems"), f"artifact certificate {id} rejection theorems", 1)?
    for name in [certificate, @supporting, @rejection] {
      return Err(invalid(f"artifact certificate {id} is not a public theorem in {unit}: {name}")) unless name in theorems
      return Err(invalid(f"duplicate artifact certificate declaration {name}")) when name in declarations
      declarations = declarations.add(name)
    }
    modules = modules.add(unit)
  }
  Ok(Certified(ids:, modules:, declarations:))
}

## The modules of the closed obligations' roots.
export pure closed_obligation_modules(obligations: Any) -> Set[Str] {
  let modules = collect {
    for entry in items_of(obligations) ?? [] {
      if same_text(at(entry, "status"), "closed") {
        if let unit = text_of(at(entry, "module")) { yield unit }
      }
    }
  }
  set.from(modules)
}

## Check the fragment roots and return their ids.
export pure validate_fragment_roots(roots: Any, lean: Lean, reachable: Set[Str], certified_modules: Set[Str], closed_modules: Set[Str]) -> Result[Set[Str], Error] {
  let entries = items_of(roots) ?? []
  return Err(invalid("fragment_roots must be a nonempty array")) when entries.is_empty()
  let expected_modules = set.from([unit for unit in lean.modules.keys() if unit.starts_with("Xsh.") and !lean.declarations.get(unit)?.theorems.is_empty()])
  let unreachable = sorted([unit for unit in expected_modules.to_list() if !(unit in reachable)])
  return Err(invalid(f"unreachable Lean theorem modules: {repr_list(unreachable)}")) unless unreachable.is_empty()
  var ids: Set[Str] = set.from([])
  var declarations: Set[Str] = set.from([])
  var seen_modules: Set[Str] = set.from([])
  for entry in entries {
    return Err(invalid("fragment root row has an invalid shape")) unless has_shape(entry, FRAGMENT_ROOT_KEYS)
    let id = text_of(at(entry, "id")) ?? ""
    return Err(invalid("fragment root id must be nonempty text")) when id.trim() == ""
    return Err(invalid(f"duplicate fragment root id {id}")) when id in ids
    ids = ids.add(id)
    let unit = text_of(at(entry, "module")) ?? ""
    return Err(invalid(f"fragment root {id} must name an Xsh module")) unless unit.starts_with("Xsh.")
    return Err(invalid(f"fragment root {id} names missing module {unit}")) unless unit in lean.modules
    return Err(invalid(f"unreachable fragment root module {unit}")) unless unit in reachable
    let declaration = text_of(at(entry, "declaration")) ?? ""
    return Err(invalid(f"fragment root {id} must name a qualified declaration")) when declaration.trim() == ""
    return Err(invalid(f"duplicate fragment root declaration {declaration}")) when declaration in declarations
    declarations = declarations.add(declaration)
    let theorems = if unit in expected_modules { lean.declarations.get(unit)?.theorems } else { set.from([]) }
    return Err(invalid(f"fragment root {id} is not a public theorem in {unit}: {declaration}")) unless declaration in theorems
    return Err(invalid(f"fragment root {id} must use SPEC_PROVED")) unless same_text(at(entry, "evidence_class"), "SPEC_PROVED")
    return Err(invalid(f"fragment root {id} must remain visibly fragmentary")) unless same_text(at(entry, "status"), "fragment")
    for field in ["scope", "boundary"] {
      return Err(invalid(f"fragment root {id} needs explicit {field} text")) when (text_of(at(entry, field)) ?? "").trim() == ""
    }
    seen_modules = seen_modules.add(unit)
  }
  let missing = sorted([unit for unit in expected_modules.to_list() if !(unit in seen_modules) and !(unit in certified_modules) and !(unit in closed_modules)])
  return Err(invalid(f"missing fragment roots for Lean modules: {repr_list(missing)}")) unless missing.is_empty()
  Ok(ids)
}

# ---------------------------------------------------------------------------------------------------------
# Theorem obligations.

pure validate_closed_root(id: Str, entry: Any, lean: Lean, reachable: Set[Str], fragment_declarations: Set[Str], closed: Set[Str]) -> Result[Set[Str]] {
  let unit = text_of(at(entry, "module")) ?? ""
  return Err(invalid(f"closed obligation {id} must name an Xsh module")) unless unit.starts_with("Xsh.")
  let declaration = text_of(at(entry, "declaration")) ?? ""
  return Err(invalid(f"closed obligation {id} must name a declaration qualified by {unit}")) unless declaration.starts_with(f"{unit}.")
  return Err(invalid(f"closed obligation {id} names missing module {unit}")) unless unit in lean.modules
  return Err(invalid(f"closed obligation {id} root module {unit} is unreachable from Xsh")) unless unit in reachable
  return Err(invalid(f"closed obligation {id} root is not a public theorem in {unit}: {declaration}")) unless declaration in lean.declarations.get(unit)?.theorems
  return Err(invalid(f"fragment root declaration {declaration} cannot close theorem obligation {id}")) when declaration in fragment_declarations
  return Err(invalid(f"closed obligation {id} reuses root declaration {declaration}")) when declaration in closed
  Ok(closed.add(declaration))
}

## Check the theorem obligations against the plan and return their ids.
export pure validate_obligation_entries(plan: Str, obligations: Any, fragment_root_ids: Set[Str], lean: Lean, reachable: Set[Str], fragment_declarations: Set[Str]) -> Result[List[Str], Error] {
  let required = required_plan_obligations(plan)?
  return Err(invalid("obligations must be an array")) unless obligations is List[Any]
  var seen: Set[Str] = set.from([])
  var seen_root_ids: Set[Str] = set.from([])
  var closed: Set[Str] = set.from([])
  for entry in items_of(obligations) ?? [] {
    let planned_shape = has_shape(entry, PLANNED_OBLIGATION_KEYS)
    let closed_shape = has_shape(entry, CLOSED_OBLIGATION_KEYS)
    return Err(invalid("obligation row has an invalid shape")) unless planned_shape or closed_shape
    let id_value = at(entry, "id")
    let id = text_of(id_value) ?? ""
    return Err(invalid(f"missing, malformed, or duplicate obligation id {repr_any(id_value)}")) unless id_value is Str and !(id in seen)
    seen = seen.add(id)
    let root_id = text_of(at(entry, "proof_root_id")) ?? ""
    return Err(invalid(f"theorem obligation {id} needs a proof-root id")) when root_id.trim() == ""
    return Err(invalid(f"fragment root {root_id} cannot close theorem obligation {id}")) when root_id in fragment_root_ids
    return Err(invalid(f"theorem obligation {id} has a missing or duplicate full proof-root id")) when root_id != f"full.{id}" or root_id in seen_root_ids
    seen_root_ids = seen_root_ids.add(root_id)
    return Err(invalid(f"theorem obligation {id} must use SPEC_PROVED")) unless same_text(at(entry, "evidence_class"), "SPEC_PROVED")
    let status = at(entry, "status")
    if same_text(status, "planned") {
      return Err(invalid(f"planned theorem obligation {id} cannot claim a proof root")) unless planned_shape
    } else if same_text(status, "closed") {
      return Err(invalid(f"closed theorem obligation {id} must name its root")) unless closed_shape
      closed = validate_closed_root(id, entry, lean, reachable, fragment_declarations, closed)?
    } else {
      return Err(invalid(f"theorem obligation {id} must be planned or closed, not {repr_any(status)}"))
    }
    let gate: Str? = if id in required { required.get(id)? } else { null }
    return Err(invalid(f"theorem obligation {id} is bound to the wrong plan gate")) unless same_text(at(entry, "gate"), gate)
  }
  let planned = sorted(required.keys())
  if seen != set.from(planned) {
    let missing = sorted([id for id in planned if !(id in seen)])
    let unknown = sorted([id for id in seen.to_list() if !(id in required)])
    return Err(invalid(f"plan obligation entries differ: missing={repr_list(missing)}, unknown={repr_list(unknown)}"))
  }
  Ok(planned)
}

# ---------------------------------------------------------------------------------------------------------
# The frozen source identity and the finite conformance cases.

proc resolve_git_object(root: Path, revision: Str, description: Str) [process] -> Result[Str] {
  let location = root.display()
  let ran = try { run.capture --text git -C $location -c f"safe.directory={location}" rev-parse --verify --end-of-options $revision }
  let result = ran ?? { |failure|
    let reason = if failure.message.starts_with("executable not found") { "[Errno 2] No such file or directory: 'git'" } else { failure.message }
    return Err(invalid(f"cannot verify frozen source {description}: {reason}"))
  }
  return Err(invalid(f"frozen source {description} does not exist in this repository")) unless result.status.ok
  Ok(result.stdout.trim())
}

proc validate_source_identity(root: Path, source_state: Any, source_identity: Any) [process, error] {
  if same_text(source_state, PROVISIONAL_SOURCE_STATE) {
    return Err(invalid("provisional source state cannot carry a frozen source identity")) unless source_identity is Null
    return
  }
  return Err(invalid(f"unknown source state {repr_any(source_state)}")) unless same_text(source_state, FROZEN_SOURCE_STATE)
  return Err(invalid("frozen source state requires exact commit and tree identities")) unless has_shape(source_identity, ["commit", "tree"])
  for field in ["commit", "tree"] {
    return Err(invalid(f"frozen source {field} must be a full lowercase Git object id")) unless git_object_id.matches(text_of(at(source_identity, field)) ?? "")
  }
  let commit_id = text_of(at(source_identity, "commit")) ?? ""
  let resolved_commit = resolve_git_object(root, commit_id + "^{commit}", "commit")?
  return Err(invalid("frozen source commit does not resolve to its exact full object id")) unless resolved_commit == commit_id
  let resolved_tree = resolve_git_object(root, commit_id + "^{tree}", "commit tree")?
  return Err(invalid("frozen source tree does not match the commit root tree")) unless same_text(at(source_identity, "tree"), resolved_tree)
  require_checked_out_ancestor(root, commit_id)
}

# A commit that only another branch holds can be rewritten or deleted with that branch, and the identity would
# stop resolving, so the commit must be in the history of the checkout.
proc require_checked_out_ancestor(root: Path, commit_id: Str) [process, error] {
  let location = root.display()
  let ran = try { run.capture --text git -C $location -c f"safe.directory={location}" merge-base --is-ancestor $commit_id HEAD }
  let result = ran ?? { |failure| return Err(invalid(f"cannot verify frozen source history: {failure.message}")) }
  if result.status.shell_code()? == 1 {
    return Err(invalid(
      "frozen source commit is not in the history of HEAD; name the commit with the same tree on this branch, or fetch the full history of a shallow clone",
    ))
  }
  return Err(invalid(f"cannot verify frozen source history: {result.stderr.trim()}")) unless result.status.ok
  Ok()
}

# The final component of a command path, as Python's `Path.name` reads it.
pure command_name(command: Str) -> Str {
  var trimmed = command
  while trimmed.ends_with("/") and trimmed != "/" { trimmed = trimmed.byte_slice(0, length: trimmed.byte_len() - 1) }
  let name = trimmed.split("/")[-1]
  if name == "." { "" } else { name }
}

pure validate_case_command(name: Str, test_id: Any, command_value: Any, profile: Str, target: Str, roles: Set[Str]) -> Result[Unit] {
  return Err(invalid(f"finite conformance case {name} needs a stable test identifier")) unless test_identifier.matches(text_of(test_id) ?? "")
  let id = text_of(test_id) ?? ""
  let arguments = items_of(command_value) ?? []
  let command = [text_of(argument) ?? "\u{0}" for argument in arguments]
  let malformed = arguments.is_empty() or command[0].trim() == "" or !["" for argument in command if "\u{0}" in argument].is_empty()
  return Err(invalid(f"finite conformance case {name} needs an exact argv command")) when malformed
  let runner = command_name(command[0])
  return Err(invalid(f"finite conformance case {name} uses an unsupported evidence runner")) unless runner in ["xsht", "cargo"]
  var required = []
  if runner == "xsht" {
    return Err(invalid(f"finite conformance case {name} needs an exact xsht test command")) unless command.len() == 4 and command[1..3] == ["test", "--exact"]
    return Err(invalid(f"finite conformance case {name} test identifier does not match argv")) unless command[3] == id
    required = ["xsh", "xsht"]
  } else {
    let common = ["test", "--profile", profile, "--target", target, "-p"]
    return Err(invalid(f"finite conformance case {name} needs a supported exact cargo test command")) when command[1..7] != common or command.len() < 12
    let package = command[7]
    return Err(invalid(f"finite conformance case {name} needs one explicit Cargo package")) when package == ""
    var test_target = ""
    var test_index = 0
    if command[8] == "--lib" and command.len() == 12 {
      test_target = "lib"
      test_index = 9
    } else if command[8] == "--test" and command.len() == 13 and command[9] != "" {
      test_target = command[9]
      test_index = 10
    } else {
      return Err(invalid(f"finite conformance case {name} needs one Cargo test target"))
    }
    return Err(invalid(f"finite conformance case {name} needs an exact Rust test filter")) unless command[test_index + 1..] == ["--", "--exact"]
    return Err(invalid(f"finite conformance case {name} test identifier does not match argv")) unless command[test_index] == id
    required = ["cargo", f"cargo-test:{package}:{test_target}"]
  }
  return Err(invalid(f"finite conformance case {name} binary roles must be {repr_list(sorted(required))}")) unless roles == set.from(required)
  Ok()
}

## Check the finite conformance cases against the source state.
export pure validate_finite_conformance(finite_conformance: Any, source_state: Any, source_identity: Any) -> Result[Unit, Error] {
  return Err(invalid("finite conformance has an invalid shape")) unless has_shape(finite_conformance, ["evidence_class", "status", "cases"])
  return Err(invalid("finite conformance must use RUST_CONFORMANCE")) unless same_text(at(finite_conformance, "evidence_class"), "RUST_CONFORMANCE")
  let cases_value = at(finite_conformance, "cases")
  return Err(invalid("finite conformance cases must be an array")) unless cases_value is List[Any]
  let cases = items_of(cases_value) ?? []
  if cases.is_empty() {
    return Err(invalid("empty finite conformance must remain planned")) unless same_text(at(finite_conformance, "status"), "planned")
    return
  }
  return Err(invalid("finite conformance cases require a frozen source identity")) unless same_text(source_state, FROZEN_SOURCE_STATE) and !(source_identity is Null)
  return Err(invalid("finite conformance with cases must have passed status")) unless same_text(at(finite_conformance, "status"), "passed")
  var names: Set[Str] = set.from([])
  for case in cases {
    return Err(invalid("finite conformance case has an invalid shape")) unless has_shape(case, CASE_KEYS)
    let name = text_of(at(case, "name")) ?? ""
    return Err(invalid("finite conformance case name must be nonempty text")) when name.trim() == ""
    return Err(invalid(f"duplicate finite conformance case name {name}")) when name in names
    names = names.add(name)
    return Err(invalid(f"finite conformance case {name} must use RUST_CONFORMANCE")) unless same_text(at(case, "evidence_class"), "RUST_CONFORMANCE")
    for field in ["profile", "target"] {
      return Err(invalid(f"finite conformance case {name} needs a binary {field}")) when (text_of(at(case, field)) ?? "").trim() == ""
    }
    let binaries = at(case, "binary_sha256s")
    let roles = fields_of(binaries) ?? set.from([])
    return Err(invalid(f"finite conformance case {name} needs role-keyed binary identities")) when roles.is_empty()
    for role in roles.to_list() {
      return Err(invalid(f"finite conformance case {name} has an empty binary role")) when role.trim() == ""
      return Err(invalid(f"finite conformance case {name} needs a binary SHA-256 per role")) unless sha256_digest.matches(text_of(at(binaries, role)) ?? "")
    }
    let _ = validate_case_command(name, at(case, "test_id"), at(case, "command"), text_of(at(case, "profile")) ?? "", text_of(at(case, "target")) ?? "", roles)?
    return Err(invalid(f"finite conformance case {name} must have passed status")) unless same_text(at(case, "status"), "passed")
    let test_id = text_of(at(case, "test_id")) ?? ""
    let runner = command_name(text_of((items_of(at(case, "command")) ?? [])[0]) ?? "")
    let expected = at(case, "expected_result")
    let _ = validate_expected_result(expected, name, test_id, runner)?
    let actual = at(case, "actual_result")
    let _ = validate_command_result(actual, name, "actual")?
    let outcome = normalized_test_outcome(name, runner, actual)?
    let same = outcome.test_id == test_id and outcome.exit_code == (int_of(at(expected, "exit_code")) ?? -1) and outcome.passed == (int_of(at(expected, "passed")) ?? -1)
      and outcome.failed == (int_of(at(expected, "failed")) ?? -1) and outcome.skipped == (int_of(at(expected, "skipped")) ?? -1)
      and outcome.filtered == int_of(at(expected, "filtered"))
    return Err(invalid(f"finite conformance case {name} result does not match expectation")) unless same
  }
  Ok()
}

pure counter(value: Any) -> Bool { (int_of(value) ?? -1) >= 0 }

pure validate_expected_result(value: Any, name: Str, test_id: Str, runner: Str) -> Result[Unit] {
  return Err(invalid(f"finite conformance case {name} expected result must be a normalized test outcome")) unless has_shape(value, OUTCOME_KEYS)
  let counters = [field for field in ["exit_code", "passed", "failed", "skipped"] if counter(at(value, field))]
  return Err(invalid(f"finite conformance case {name} expected result has invalid normalized fields")) unless same_text(at(value, "test_id"), test_id) and counters.len() == 4
  let filtered = at(value, "filtered")
  let bad_filtered = (runner == "xsht" and !(filtered is Null)) or (runner == "cargo" and !counter(filtered))
  return Err(invalid(f"finite conformance case {name} expected result has invalid filtered count")) when bad_filtered
  let passing = int_of(at(value, "exit_code")) == 0 and int_of(at(value, "passed")) == 1 and int_of(at(value, "failed")) == 0 and int_of(at(value, "skipped")) == 0
  return Err(invalid(f"finite conformance case {name} expected result must require one passing test")) unless passing
  Ok()
}

pure validate_command_result(value: Any, name: Str, field: Str) -> Result[Unit] {
  let valid = has_shape(value, ["exit_code", "stdout", "stderr"]) and at(value, "exit_code") is Int and at(value, "stdout") is Str and at(value, "stderr") is Str
  return Err(invalid(f"finite conformance case {name} {field} result must record exit_code, stdout, and stderr")) unless valid
  Ok()
}

type Outcome = {test_id: Str, exit_code: Int, passed: Int, failed: Int, skipped: Int, filtered: Int?}

pure count(text: Str) -> Int { text.parse_int() ?? -1 }

pure normalized_test_outcome(name: Str, runner: Str, actual: Any) -> Result[Outcome] {
  let exit_code = int_of(at(actual, "exit_code")) ?? -1
  let lines = python_lines(text_of(at(actual, "stdout")) ?? "")
  let content = [line for line in lines if line != ""]
  let headers = [line for line in lines if test_count_line.matches(line)]
  let summaries = [line for line in lines if line.starts_with("test result:")]
  let one_passing = invalid(f"finite conformance case {name} output must show exactly one passing test")
  if runner == "xsht" {
    let results = [line for line in lines if " ... " in line]
    return Err(one_passing) unless headers.len() == 1 and results.len() == 1 and summaries.len() == 1
    return Err(invalid(f"finite conformance case {name} has unexpected xsht result output")) unless content == [headers[0], results[0], summaries[0]]
    let header = xsht_header.captures(headers[0])
    let result = xsht_result.captures(results[0])
    let summary = xsht_summary.captures(summaries[0])
    return Err(invalid(f"finite conformance case {name} has an invalid xsht result transcript")) when header.is_empty() or result.is_empty() or summary.is_empty()
    let outcome = Outcome(test_id: result[1], exit_code:, passed: count(summary[2]), failed: count(summary[3]), skipped: count(summary[4]), filtered: null)
    let status = result[2]
    let expected = if status == "ok" { [1, 0, 0] } else if status == "FAILED" or status == "TIMEOUT" { [0, 1, 0] } else { [0, 0, 1] }
    let counts = [outcome.passed, outcome.failed, outcome.skipped]
    let verdict = if outcome.failed == 0 { "ok" } else { "FAILED" }
    return Err(one_passing) unless count(header[1]) == 1 and counts == [1, 0, 0] and summary[1] == verdict and expected == counts
    return Ok(outcome)
  }
  let results = [line for line in lines if line.starts_with("test ") and " ... " in line]
  return Err(one_passing) unless headers.len() == 1 and results.len() == 1 and summaries.len() == 1
  return Err(invalid(f"finite conformance case {name} has unexpected cargo test output")) unless content == [headers[0], results[0], summaries[0]]
  let header = cargo_header.captures(headers[0])
  let result = cargo_result.captures(results[0])
  let summary = cargo_summary.captures(summaries[0])
  return Err(invalid(f"finite conformance case {name} has an invalid cargo test result transcript")) when header.is_empty() or result.is_empty() or summary.is_empty()
  let outcome = Outcome(test_id: result[1], exit_code:, passed: count(summary[2]), failed: count(summary[3]), skipped: count(summary[4]), filtered: count(summary[6]))
  let status = result[2]
  let expected = if status == "ok" { [1, 0, 0] } else if status == "FAILED" { [0, 1, 0] } else { [0, 0, 1] }
  let counts = [outcome.passed, outcome.failed, outcome.skipped]
  let verdict = if outcome.failed == 0 { "ok" } else { "FAILED" }
  return Err(one_passing) unless count(header[1]) == 1 and count(summary[5]) == 0 and counts == [1, 0, 0] and summary[1] == verdict and expected == counts
  Ok(outcome)
}

# ---------------------------------------------------------------------------------------------------------
# Implementation proofs over extracted Rust.

# `root / relative` as Python joins paths: an absolute `relative` replaces the root.
pure joined(root: Path, relative: Str) -> Path { if relative.starts_with("/") { fp"{relative}" } else { fp"{root}/{relative}" } }

proc file_sha256(root: Path, relative: Any, description: Str) [fs, error] -> Result[Str] {
  let file = require_text(relative, f"{description} path")? |> joined(root, _)
  match file.read_bytes() {
    Ok(data) => Ok(hash.sha256(data).hex())
    Err(failure) => Err(invalid(f"cannot read {description} {str_any(relative)}: {os_error(file, failure)}"))
  }
}

## The lines of a Rust item that starts with the exact line `declaration`, with its attributes, through
## the first line that is exactly `}`.
export pure rust_item_block(source: Str, declaration: Any) -> Result[Str, Error] {
  let lines = python_lines(source)
  let wanted = text_of(declaration) ?? "\u{0}"
  var start = -1
  for index in range(lines.len()) {
    if lines[index] == wanted {
      start = index
      break
    }
  }
  return Err(invalid(f"declaration {repr_any(declaration)} is missing")) when start < 0
  var first = start
  while first > 0 and lines[first - 1].starts_with("#[") { first -= 1 }
  var end = -1
  for index in range(start, lines.len()) {
    if lines[index] == "}" {
      end = index
      break
    }
  }
  return Err(invalid(f"declaration {repr_any(declaration)} is not closed")) when end < 0
  Ok(lines[first..end + 1].join("\n") + "\n")
}

# True when no component of `relative` is `.lake`.
pure outside_lake(relative: Str) -> Bool { !(".lake" in relative.split("/")) }

proc harness_files(root: Path) [fs, error] -> Result[List[Path]] {
  let harness = fp"{root}/{IMPLEMENTATION_HARNESS}"
  return Ok([]) unless harness.is_dir() ?? false
  let files = collect {
    for entry in fs.walk(harness, gitignore: false, stat: false, hidden: true)? {
      continue unless outside_lake(entry.path.relative_to(harness).display())
      continue unless entry.kind == "file" or (entry.kind == "symlink" and (entry.path.is_file() ?? false))
      yield entry.path
    }
  }
  Ok(files)
}

proc expected_proof_sources(root: Path, lean: Lean, separately_hashed: Set[Str]) [fs, error] -> Result[Set[Str]] {
  var paths: Set[Str] = set.from([])
  let imported: List[Str] = collect {
    for file in harness_files(root)? {
      let relative = file.relative_to(root).display()
      if !(relative in separately_hashed) { paths = paths.add(relative) }
      continue unless file.name().ends_with(".lean") and file.name() != ".lean"
      for line in python_lines(read_text(file)?) {
        let declaration = line.split("--")[0].trim()
        yield @declaration.byte_slice(7).words() when declaration.starts_with("import ")
      }
    }
  }
  var pending = [name for name in sorted(imported) if name in lean.modules]
  var closure: Set[Str] = set.from([])
  while !pending.is_empty() {
    let unit = pending[-1]
    pending = pending[..-1]
    continue when unit in closure
    closure = closure.add(unit)
    pending += [name for name in sorted(lean.declarations.get(unit)?.imports.to_list()) if name in lean.modules]
  }
  for unit in closure.to_list() { paths = paths.add(lean.modules.get(unit)?.relative_to(root).display()) }
  Ok(paths)
}

pure validate_reproduction(id: Str, commands: Any) -> Result[Unit] {
  let steps = items_of(commands) ?? []
  return Err(invalid(f"implementation proof {id} needs reproduction commands")) when steps.is_empty()
  for item in steps {
    return Err(invalid(f"implementation proof {id} reproduction step has an invalid shape")) unless has_shape(item, ["command", "requires"])
    let command = items_of(at(item, "command")) ?? []
    return Err(invalid(f"implementation proof {id} reproduction step needs a command")) when command.is_empty()
    for part in command {
      let text = require_text(part, f"implementation proof {id} reproduction argument")?
      if text.starts_with(".work/") or "/.work/" in text {
        return Err(invalid(f"implementation proof {id} reproduction command uses the disposable .work tree: {text}"))
      }
    }
    let _ = require_text(at(item, "requires"), f"implementation proof {id} reproduction requirement")?
  }
  Ok()
}

proc harness_theorems(root: Path, project: Str) [fs, error] -> Result[Set[Str]] {
  var theorems: Set[Str] = set.from([])
  let directory = joined(root, project)
  return Ok(theorems) unless directory.is_dir() ?? false
  for entry in fs.walk(directory, gitignore: false, stat: false, hidden: true)? {
    continue unless entry.name.ends_with(".lean") and entry.name != ".lean" and outside_lake(entry.path.display())
    for name in lean_declarations(read_text(entry.path)?)?.theorems.to_list() { theorems = theorems.add(name) }
  }
  Ok(theorems)
}

pure pin(toolchain: Any, key: Str) -> Str { text_of(at(toolchain, key)) ?? "" }

proc validate_implementation_toolchain(root: Path, id: Str, toolchain: Any) [fs, error] {
  return Err(invalid(f"implementation proof {id} toolchain has an invalid shape")) unless has_shape(toolchain, IMPLEMENTATION_TOOLCHAIN_KEYS)
  for key in sorted(IMPLEMENTATION_TOOLCHAIN_KEYS) { let _ = require_text(at(toolchain, key), f"implementation proof {id} toolchain {key}")? }
  let harness = fp"{root}/{IMPLEMENTATION_HARNESS}"
  let extract = read_text(fp"{harness}/extract.sh")?
  for expected in [f"release={pin(toolchain, "aeneas_release")}\n", f"archive_sha256={pin(toolchain, "aeneas_archive_sha256")}\n", f"charon_version='{pin(toolchain, "charon")}'\n"] {
    return Err(invalid(f"stale implementation proof {id}: {IMPLEMENTATION_HARNESS}/extract.sh does not pin {repr(expected.trim())}")) unless expected in extract
  }
  let dockerfile = read_text(fp"{harness}/extract.Dockerfile")?
  let rust = f"--default-toolchain {pin(toolchain, "extraction_rust")} "
  return Err(invalid(f"stale implementation proof {id}: {IMPLEMENTATION_HARNESS}/extract.Dockerfile does not pin {repr(rust.trim())}")) unless rust in dockerfile
  let lean = f"leanprover/lean4:v{pin(toolchain, "lean")}\n"
  for relative in [f"{IMPLEMENTATION_HARNESS}/lean/lean-toolchain", "formal/lean-toolchain"] {
    return Err(invalid(f"stale implementation proof {id}: {relative} is not {lean.trim()}")) unless read_text(fp"{root}/{relative}")? == lean
  }
  let manifest = load_json(fp"{harness}/lean/lake-manifest.json")?
  let packages = items_of(at(manifest, "packages")) ?? []
  var revisions: Map[Str, Any] = {}
  for package in packages {
    if let name = text_of(at(package, "name")) { revisions = revisions.set(name, at(package, "rev")) }
  }
  for pair in [["aeneas", "aeneas_library"], ["mathlib", "mathlib"]] {
    let revision: Any = if pair[0] in revisions { revisions.get(pair[0])? } else { null }
    return Err(invalid(f"stale implementation proof {id}: the Lean manifest pins {pair[0]} at {repr_any(revision)}, not {repr(pin(toolchain, pair[1]))}")) unless same_text(revision, pin(toolchain, pair[1]))
  }
  let repository = pin(toolchain, "aeneas_library_repository")
  let aeneas_entries = [package for package in packages if same_text(at(package, "name"), "aeneas")]
  let aeneas: Any = if aeneas_entries.is_empty() { null } else { aeneas_entries[0] }
  let lakefile = read_text(fp"{harness}/lean/lakefile.toml")?
  let required = f"git = \"{repository}\"\nrev = \"{pin(toolchain, "aeneas_library")}\"\n"
  if !same_text(at(aeneas, "url"), repository) or !same_text(at(aeneas, "inputRev"), pin(toolchain, "aeneas_library")) or !(required in lakefile) {
    return Err(invalid(f"stale implementation proof {id}: the Lake configuration does not require aeneas from {repository} at {pin(toolchain, "aeneas_library")}"))
  }
  Ok()
}

## Check the implementation proofs against the sources at `root` and return their ids.
export proc validate_implementation_proofs(root: Path, proofs: Any, obligations: Any, lean: Lean) [fs, error] -> Result[List[Str], Error] {
  return Err(invalid("implementation_proofs must be an array")) unless proofs is List[Any]
  var statuses: Map[Str, Any] = {}
  for entry in items_of(obligations) ?? [] {
    if let id = text_of(at(entry, "id")) { statuses = statuses.set(id, at(entry, "status")) }
  }
  var formal_definitions: Set[Str] = set.from([])
  for unit in lean.declarations.keys() {
    for name in lean.declarations.get(unit)?.definitions.to_list() { formal_definitions = formal_definitions.add(name) }
  }
  var harness_theorem_cache: Map[Str, Set[Str]] = {}
  var seen = []
  for entry in items_of(proofs) ?? [] {
    return Err(invalid("implementation proof row has an invalid shape")) unless has_shape(entry, IMPLEMENTATION_PROOF_KEYS)
    let id = require_text(at(entry, "id"), "implementation proof id")?
    return Err(invalid(f"duplicate implementation proof id {id}")) when id in seen
    seen += [id]
    return Err(invalid(f"implementation proof {id} must use EXTRACTED_REFINEMENT")) unless same_text(at(entry, "evidence_class"), "EXTRACTED_REFINEMENT")
    let status = text_of(at(entry, "status")) ?? ""
    return Err(invalid(f"implementation proof {id} status must be checked or stale")) unless status in ["checked", "stale"]
    let obligation = at(entry, "obligation")
    let obligation_status: Any = if let name = text_of(obligation) { if name in statuses { statuses.get(name)? } else { null } } else { null }
    return Err(invalid(f"implementation proof {id} must name a planned obligation, not {repr_any(obligation)}")) unless same_text(obligation_status, "planned")
    let related = items_of(at(entry, "related_obligations")) ?? []
    let unknown = [item for item in related if !((text_of(item) ?? "\u{0}") in statuses)]
    return Err(invalid(f"implementation proof {id} names an unknown related obligation")) when related.is_empty() or !unknown.is_empty()
    for field in ["subject", "property", "domain", "boundary"] { let _ = require_text(at(entry, field), f"implementation proof {id} {field}")? }
    for field in ["callers", "assumptions"] {
      let listed = items_of(at(entry, field)) ?? []
      return Err(invalid(f"implementation proof {id} needs {field}")) when listed.is_empty()
      for item in listed { let _ = require_text(item, f"implementation proof {id} {field}")? }
    }
    return Err(invalid(f"implementation proof {id} needs measured resources")) when (fields_of(at(entry, "resources")) ?? set.from([])).is_empty()
    let _ = validate_reproduction(id, at(entry, "reproduction"))?

    let proof = at(entry, "proof")
    return Err(invalid(f"implementation proof {id} proof has an invalid shape")) unless has_shape(proof, IMPLEMENTATION_PROOF_PARTS)
    let project = f"{IMPLEMENTATION_HARNESS}/lean"
    return Err(invalid(f"implementation proof {id} names another proof project")) unless same_text(at(proof, "project"), project)
    if !(project in harness_theorem_cache) { harness_theorem_cache = harness_theorem_cache.set(project, harness_theorems(root, project)?) }
    let theorems = harness_theorem_cache.get(project)?
    let witnesses = qualified_names(at(proof, "witnesses"), f"implementation proof {id} witnesses", 1)?
    let controls = qualified_names(at(proof, "negative_controls"), f"implementation proof {id} negative controls", 1)?
    let theorem = at(proof, "theorem")
    return Err(invalid(f"implementation proof {id} names no theorem {str_any(theorem)}")) unless (text_of(theorem) ?? "\u{0}") in theorems
    for name in witnesses + controls {
      return Err(invalid(f"implementation proof {id} names no theorem {name}")) unless name in theorems
    }
    for name in qualified_names(at(proof, "specification"), f"implementation proof {id} specification", 1)? {
      return Err(invalid(f"implementation proof {id} specification {name} is not a formal definition")) unless name.starts_with("Xsh.") and name in formal_definitions
    }

    let translation = at(entry, "translation")
    return Err(invalid(f"implementation proof {id} translation has an invalid shape")) unless has_shape(translation, ["path", "sha256", "definition"])
    let translation_path = require_text(at(translation, "path"), "translation path")?
    let translated = lean_declarations(read_text(joined(root, translation_path))?)?.definitions
    let definition = at(translation, "definition")
    return Err(invalid(f"implementation proof {id} translation does not define {str_any(definition)}")) unless (text_of(definition) ?? "\u{0}") in translated
    let sources = items_of(at(entry, "sources")) ?? []
    let copies_value = at(entry, "copies")
    let copies = items_of(copies_value) ?? []
    return Err(invalid(f"implementation proof {id} needs source identities")) when sources.is_empty() or !(copies_value is List[Any])
    let proof_sources_value = at(entry, "proof_sources")
    let proof_sources = items_of(proof_sources_value) ?? []
    let bad_sources = [item for item in proof_sources if !has_shape(item, ["path", "sha256"])]
    return Err(invalid(f"implementation proof {id} proof sources have an invalid shape")) unless proof_sources_value is List[Any] and bad_sources.is_empty()
    continue when status == "stale"

    var separately_hashed = set.from([translation_path])
    for copy in copies {
      if let copied = text_of(at(copy, "path")) { separately_hashed = separately_hashed.add(copied) }
    }
    let recorded = [str_any(at(item, "path")) for item in proof_sources]
    let expected = expected_proof_sources(root, lean, separately_hashed)?
    let recorded_set = set.from(recorded)
    if recorded_set.len() != recorded.len() or recorded_set != expected {
      let missing = set_difference(expected, recorded_set)
      let unexpected = set_difference(recorded_set, expected)
      return Err(invalid(f"stale implementation proof {id}: proof sources differ from the harness and its formal import closure (missing {repr_list(missing[..4])}, unexpected {repr_list(unexpected[..4])})"))
    }
    for item in proof_sources {
      guard same_text(at(item, "sha256"), file_sha256(root, at(item, "path"), "proof source")?) else {
        return Err(invalid(f"stale implementation proof {id}: {str_any(at(item, "path"))} changed; recheck with {IMPLEMENTATION_HARNESS}/check.sh and update the record"))
      }
    }
    for source in sources {
      return Err(invalid(f"implementation proof {id} source has an invalid shape")) unless has_shape(source, ["path", "sha256"])
      if !same_text(at(source, "sha256"), file_sha256(root, at(source, "path"), "source")?) {
        return Err(invalid(f"stale implementation proof {id}: {str_any(at(source, "path"))} changed; regenerate with {IMPLEMENTATION_HARNESS}/extract.sh, recheck, and update the record"))
      }
    }
    for copy in copies {
      return Err(invalid(f"implementation proof {id} copy has an invalid shape")) unless has_shape(copy, ["path", "sha256", "of", "declaration"])
      if !same_text(at(copy, "sha256"), file_sha256(root, at(copy, "path"), "copy")?) {
        return Err(invalid(f"stale implementation proof {id}: {str_any(at(copy, "path"))} changed"))
      }
      let original = joined(root, require_text(at(copy, "of"), "copy origin")?) |> read_text(_)?
      let copied = joined(root, text_of(at(copy, "path")) ?? "") |> read_text(_)?
      if copied != rust_item_block(original, at(copy, "declaration"))? {
        return Err(invalid(f"stale implementation proof {id}: {str_any(at(copy, "path"))} is not the verbatim {repr_any(at(copy, "declaration"))} of {str_any(at(copy, "of"))}"))
      }
    }
    if !same_text(at(translation, "sha256"), file_sha256(root, translation_path, "translation")?) {
      return Err(invalid(f"stale implementation proof {id}: {translation_path} changed"))
    }
    let _ = validate_implementation_toolchain(root, id, at(entry, "toolchain"))?
  }
  Ok(seen)
}

# ---------------------------------------------------------------------------------------------------------
# The whole coverage record.

## Check a decoded coverage record against the repository at `root` and count what it covers.
## `live`, when given, is `live_state(root)` computed before; tests pass it to check many records quickly.
export proc validate_coverage(root: Path, coverage: Any, live: Live? = null) [fs, process, error] -> Result[Summary, Error] {
  return Err(invalid("coverage root must be an object")) unless coverage is Record
  let keys = fields_of(coverage) ?? set.from([])
  if keys != set.from(COVERAGE_KEYS) {
    let missing = set_difference(set.from(COVERAGE_KEYS), keys)
    let unknown = set_difference(keys, set.from(COVERAGE_KEYS))
    return Err(invalid(f"coverage root keys differ: missing={repr_list(missing)}, unknown={repr_list(unknown)}"))
  }
  return Err(invalid("unsupported coverage schema")) unless int_of(at(coverage, "schema")) == 4
  let _ = validate_source_identity(root, at(coverage, "source_state"), at(coverage, "source_identity"))?
  return Err(invalid("scope must state the inventory denominator")) when (text_of(at(coverage, "scope")) ?? "").trim() == ""

  let owners = at(coverage, "core_inventory")
  return Err(invalid("owners must be an object")) unless owners is Record
  let owner_ids = fields_of(owners) ?? set.from([])
  let specs = owner_specs()
  let spec_ids = set.from([spec.id for spec in specs])
  if owner_ids != spec_ids {
    return Err(invalid(f"owner entries differ: missing={repr_list(set_difference(spec_ids, owner_ids))}, unknown={repr_list(set_difference(owner_ids, spec_ids))}"))
  }
  let owner_items = if let known = live { known.owners } else { expected_owner_items(root)? }
  for spec in specs {
    let entry = at(owners, spec.id)
    let has_description = spec.derivation != null or spec.boundary != null
    let expected_keys = ["source", "declaration", "extractor", "items", @if has_description { ["derivation", "boundary"] } else { [] }]
    return Err(invalid(f"owner entry {spec.id} has an invalid shape")) unless has_shape(entry, expected_keys)
    let canonical = same_text(at(entry, "source"), spec.source) and same_text(at(entry, "declaration"), spec.declaration) and same_text(at(entry, "extractor"), spec.extractor)
    return Err(invalid(f"owner entry {spec.id} does not match its canonical owner")) unless canonical
    if let derivation = spec.derivation {
      return Err(invalid(f"owner entry {spec.id} has stale derivation metadata")) unless same_text(at(entry, "derivation"), derivation)
    }
    if let boundary = spec.boundary {
      return Err(invalid(f"owner entry {spec.id} has stale boundary metadata")) unless same_text(at(entry, "boundary"), boundary)
    }
    let _ = compare_owner_items(spec.id, at(entry, "items"), owner_items.get(spec.id)?)?
  }

  let classes = items_of(at(coverage, "evidence_classes")) ?? []
  return Err(invalid("evidence_classes must name the five campaign evidence classes")) unless at(coverage, "evidence_classes") is List[Any] and classes.len() == EVIDENCE_CLASSES.len()
  var class_names: Set[Str] = set.from([])
  for entry in classes {
    return Err(invalid("evidence class row has an invalid shape")) unless has_shape(entry, ["class", "status"])
    let name = at(entry, "class")
    let text = text_of(name) ?? "\u{0}"
    return Err(invalid(f"unknown or duplicate evidence class {repr_any(name)}")) unless text in EVIDENCE_CLASSES and !(text in class_names)
    return Err(invalid(f"evidence class {text} must remain visibly planned")) unless same_text(at(entry, "status"), "planned")
    class_names = class_names.add(text)
  }
  return Err(invalid("one or more campaign evidence classes are missing")) unless class_names == set.from(EVIDENCE_CLASSES)

  let plan_path = fp"{root}/{PLAN_PATH}"
  let plan = plan_path.read_text() ?? { |failure| return Err(invalid(f"cannot read formal plan {plan_path}: {os_error(plan_path, failure)}")) }
  let lean = if let known = live { known.lean } else { lean_index(root)? }
  let reachable = if let known = live { known.reachable } else { reachable_lean_modules(lean)? }
  let certified = validate_artifact_certificates(at(coverage, "artifact_certificates"), lean, reachable)?
  let obligations = at(coverage, "universal_theorems")
  let fragment_root_ids = validate_fragment_roots(at(coverage, "fragment_roots"), lean, reachable, certified.modules, closed_obligation_modules(obligations))?
  let fragment_declarations = set.from([text_of(at(entry, "declaration")) ?? "" for entry in items_of(at(coverage, "fragment_roots")) ?? []])
  let overlap = sorted([name for name in fragment_declarations.to_list() if name in certified.declarations])
  return Err(invalid(f"declarations recorded as both fragment roots and artifact certificates: {repr_list(overlap[..4])}")) unless overlap.is_empty()
  let root_ids = set.from(fragment_root_ids.to_list() + certified.ids.to_list())
  let claimed = set.from(fragment_declarations.to_list() + certified.declarations.to_list())
  let obligation_ids = validate_obligation_entries(plan, obligations, root_ids, lean, reachable, claimed)?
  let _ = validate_finite_conformance(at(coverage, "finite_conformance"), at(coverage, "source_state"), at(coverage, "source_identity"))?
  let implementation_proofs = validate_implementation_proofs(root, at(coverage, "implementation_proofs"), obligations, lean)?
  let closed = [entry for entry in items_of(obligations) ?? [] if same_text(at(entry, "status"), "closed")]
  Ok(Summary(
    owners: owner_items.keys().len(),
    fragment_roots: fragment_root_ids.len(),
    artifact_certificates: certified.ids.len(),
    obligations: obligation_ids.len(),
    closed_obligations: closed.len(),
    implementation_proofs: implementation_proofs.len(),
  ))
}

## Load `coverage_path` and check it against the repository at `root`.
export proc check(root: Path, coverage_path: Path) [fs, process, error] -> Result[Summary, Error] {
  validate_coverage(root, load_json(coverage_path)?)
}
