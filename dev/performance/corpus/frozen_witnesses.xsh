##! Writes one minimal source witness record per retained site of the frozen
##! 1,040-edit typing corpus, and validates retained-site candidates against
##! that frozen cohort.
##!
##!     xsh dev/performance/corpus/frozen_witnesses.xsh -- VIEWS_ROOT [--select {all,proc,effects,remaining}]
##!     xsh dev/performance/corpus/frozen_witnesses.xsh -- VIEWS_ROOT --prepare-semantic-candidate
##!     xsh dev/performance/corpus/frozen_witnesses.xsh -- [VIEWS_ROOT] --validate-retained-candidate ACCEPTED CANDIDATE
##!
##! The frozen eligibility, retained, inventory and individual-effect tables
##! are read from Git history at checkpoint `CHECKPOINT`, with every inherited
##! `GIT_*` variable removed and replace refs disabled. VIEWS_ROOT holds the
##! prepared `original` and `reduced-1040` source views, each with an `xsh`
##! and a `laputa` project; their digests must equal the accepted ones.
##!
##! Witness rows and candidate rows go to standard output as tab-separated
##! tables quoted as Python's `csv` module quotes them. A failed check prints
##! its message on standard error and exits 1; a refused command line prints
##! the usage and exits 2.

use compare_tree
use typing.view_digest

## The Git commit whose tables froze the corpus.
export const CHECKPOINT = "93617191c26012d89e6cfdc2a2fc0588ee69b865"

## The frozen eligibility table at `CHECKPOINT`.
export const ELIGIBILITY_PATH = "dev/consolidation/typing-corpus/eligibility.tsv"

const RETAINED_PATH = "dev/consolidation/typing-corpus/retained.tsv"
const INVENTORY_PATH = "dev/consolidation/evidence/typing-cohort-inventory.tsv"
const INDIVIDUAL_EFFECTS_PATH = "dev/consolidation/evidence/typing-corpus-host-obligations/individual-effects-sites.tsv"
const EFFECT_TARGETS_PATH = "dev/performance/corpus/effect-facts-targets.tsv"
const EFFECT_FACTS_PATH = "dev/performance/corpus/effect-facts-r6.tsv"
const EXPECTED_VIEW_ENTRIES = 14287

## The retained reason of a Proc parameter contract.
export const PROC_PARAMETER_REASON = "current grammar requires nondefault proc/stream parameter type"

## The retained reason of a Proc return contract.
export const PROC_RETURN_REASON = "omitted proc return defaults to Unit; preserve explicit value-return contract"

## The retained reason of an explicit private effect set.
export const EFFECT_REASON = "retain explicit private effect set; individual lint proof does not establish joint equivalence through declared-call cycles"

## The site whose parameter type selects the nominal `context.Context` family.
export const HOST_LINK_CONTEXT_SITE = 3209

## The reason a candidate may give site `HOST_LINK_CONTEXT_SITE`.
export const HOST_LINK_CONTEXT_REASON = "source meaning selector: context.Context supplies the nominal family for target-typed .Linux and .X86_64 variants in proc host_link_tools"

## How many retained rows each classification holds, in the order the
## classifications are listed.
export const EXPECTED_COUNTS: Map[Int] = {
  "proc-parameter-contract": 549,
  "proc-return-contract": 209,
  "effect-joint-proof-pending": 202,
  "empty-map-record-selection": 149,
  "map-literal-selection": 1,
  "replace-overload-control": 2,
  "interpolation-contract-pending": 1,
  "source-context-pending": 17,
  "historical-diagnostic-only-pending": 713,
}

## How many source-context sites each source shape holds.
export const EXPECTED_SOURCE_CONTEXT_SHAPES: Map[Int] = {
  "nullable-branch-join": 10,
  "empty-list-accumulator": 1,
  "nullable-record-state-with-later-producer": 1,
  "schema-projection-and-typed-call": 1,
  "single-visible-variant-spelling": 1,
  "shared-variant-spelling": 1,
  "enum-membership-operands": 2,
}

## One source shape of the historical diagnostic-only rows: its retained
## sites and declaration groups.
export type DiagnosticShape = {shape: Str, sites: Int, groups: Int}

## The historical diagnostic-only shapes, in the order Python listed them.
export const EXPECTED_DIAGNOSTIC_SOURCE_SHAPES = [
  DiagnosticShape(shape: "coupled-parameter-return", sites: 330, groups: 131),
  DiagnosticShape(shape: "mixed-strong-cues", sites: 116, groups: 89),
  DiagnosticShape(shape: "iteration-collection", sites: 64, groups: 40),
  DiagnosticShape(shape: "optional-row-join", sites: 80, groups: 55),
  DiagnosticShape(shape: "record-variant-construction", sites: 39, groups: 16),
  DiagnosticShape(shape: "typed-call-method", sites: 38, groups: 29),
  DiagnosticShape(shape: "operator-member-index", sites: 17, groups: 8),
  DiagnosticShape(shape: "format-interpolation", sites: 13, groups: 4),
  DiagnosticShape(shape: "variant-match", sites: 7, groups: 7),
  DiagnosticShape(shape: "empty-collection-initializer", sites: 8, groups: 8),
  DiagnosticShape(shape: "other-typed-initializer", sites: 1, groups: 1),
]

## The source shape of one source-context site.
export type SourceContextClass = {site: Int, shape: Str}

## The 17 source-context sites and their shapes.
export const SOURCE_CONTEXT_CLASSES = [
  SourceContextClass(site: 2483, shape: "schema-projection-and-typed-call"),
  SourceContextClass(site: 2332, shape: "nullable-branch-join"),
  SourceContextClass(site: 2543, shape: "nullable-branch-join"),
  SourceContextClass(site: 3406, shape: "nullable-branch-join"),
  SourceContextClass(site: 3407, shape: "nullable-branch-join"),
  SourceContextClass(site: 3476, shape: "nullable-branch-join"),
  SourceContextClass(site: 6436, shape: "nullable-branch-join"),
  SourceContextClass(site: 6564, shape: "nullable-branch-join"),
  SourceContextClass(site: 7427, shape: "nullable-branch-join"),
  SourceContextClass(site: 7822, shape: "nullable-branch-join"),
  SourceContextClass(site: 7823, shape: "nullable-branch-join"),
  SourceContextClass(site: 2285, shape: "empty-list-accumulator"),
  SourceContextClass(site: 6338, shape: "nullable-record-state-with-later-producer"),
  SourceContextClass(site: 973, shape: "single-visible-variant-spelling"),
  SourceContextClass(site: 3914, shape: "shared-variant-spelling"),
  SourceContextClass(site: 9111, shape: "enum-membership-operands"),
  SourceContextClass(site: 9112, shape: "enum-membership-operands"),
]

# The four wc return types restored as meaning selectors: site, owner and the
# annotation the source must hold.
type WcSelector = {site: Int, owner: Str, annotation: Str}

const WC_RETURN_SELECTORS = [
  WcSelector(site: 17, owner: "byte_count", annotation: "ByteCount"),
  WcSelector(site: 20, owner: "add_bytes", annotation: "ByteCount"),
  WcSelector(site: 79, owner: "count_data", annotation: "Counts"),
  WcSelector(site: 82, owner: "add_counts", annotation: "Counts"),
]

const EXPECTED_VIEW_DIGESTS: Map[Str] = {
  original: "e3429dcf2abe9524754a28458651443bc56523b50130268a1c1ff44c03e36899",
  "reduced-1040": "b67b498467a1dfe613573690288a8c514b9c03d0f895a4a3b20e4fd3b55968f9",
}

const STRONG_SOURCE_SHAPE_CUES = ["iter", "join", "construction", "match"]

# The source-shape cues. Python's patterns used lookbehind and lookahead,
# which these regexes do not have; each one here matches some text exactly
# when the Python pattern matched some text.
const CUE_ITER = rx"\b(for|while|collect|yield)\b"
const CUE_JOIN = rx"\?\?|\.\.\.|\b(?:None|null)\b"
const CUE_CONSTRUCTION = rx"\{\s*[A-Za-z_]\w*\s*:|\b(?:Some|None|Ok|Err|List|Map|Set|Bytes|Str|Int|Bool)\s*\("
const CUE_MATCH = rx"\bmatch\b"
# `(?<![.\w])[A-Za-z][A-Za-z0-9_]*\s*\(`
const CUE_CALL = rx"(?:^|[^.\w])[A-Za-z][A-Za-z0-9_]*\s*\("
const CUE_METHOD = rx"\.[A-Za-z_]\w*\s*\("
# `(?<![=!<>])[+\-*/%](?![=])`
const CUE_ARITH = rx"(?:^|[^=!<>])[+\-*/%](?:[^=]|$)"
# `\.[A-Za-z_]\w*(?!\s*\()`: `\w*` may give back letters, so only a
# one-letter member directly before `\s*(` fails.
const CUE_FIELD = rx"\.[A-Za-z_]\s*(?:[^\s(]|$)"
const CUE_INDEX = rx"\[[^\]]+\]"
const CUE_FORMAT = rx"\bf\x22"
const OS_ERROR = rx"^.*: (.+) \(os error ([0-9]+)\)$"
const UNQUALIFIED_NAME = rx"^[A-Za-z_][A-Za-z0-9_]*$"
const DECIMAL = rx"^[0-9]+$"
# A field that starts with a double quote, which `csv` reads as quoted.
const QUOTED_FIELD = rx"(?:^|[\t\n\r])\x22"

const USAGE = """usage: frozen_witnesses.xsh [-h] [--prepare-semantic-candidate]
                            [--validate-retained-candidate ACCEPTED CANDIDATE]
                            [--select {all,proc,effects,remaining}]
                            [views_root]
"""

const HELP = """
positional arguments:
  views_root

options:
  -h, --help            show this help message and exit
  --prepare-semantic-candidate
  --validate-retained-candidate ACCEPTED CANDIDATE
  --select {all,proc,effects,remaining}"""

const SELECTIONS = ["all", "proc", "effects", "remaining"]

const WITNESS_HEADER = [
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

## A frozen table, source view or candidate does not describe the frozen
## corpus; the message says what differs, in Python's words.
export error CorpusError = Invalid

## A half-open byte span.
export type Span = {start: Int, end: Int}

## One frozen inventory site, with its retained reason or an empty one.
export type Site = {
  site: Int,
  project: Str,
  path: Str,
  line: Int,
  kind: Str,
  category: Str,
  owner: Str,
  reason: Str,
  span: Span,
  owner_span: Span,
  edit_span: Span,
}

## The frozen corpus: its sites in site order, the eligibility and retained
## rows by site, the sites with historical individual effect evidence, and
## the R6 effect facts by `effect_key`.
export type Corpus = {
  sites: List[Site],
  eligibility: Map[Int, Map[Str]],
  retained: Map[Int, Map[Str]],
  individual_effect_ids: Set[Int],
  effect_facts: Map[Str, Map[Str]],
}

## The bytes of one site in a source view: the whole file, the annotation, the
## owner, and the context from the owner's start to the end of the
## annotation's line.
export type SiteBytes = {source: Bytes, annotation: Bytes, owner: Bytes, context: Bytes}

## A retained site's classification and the witness that rechecks it.
export type Classification = {kind: Str, witness_type: Str}

## A lexical effect-spelling candidate edge between two effect clauses.
export type EffectPair = {caller: Int, callee: Int}

## The effect-spelling candidate graph: a label per effect site, the
## candidate edges, and how many components have each size.
export type EffectComponents = {labels: Map[Int, Str], pairs: List[EffectPair], sizes: Map[Int, Int]}

type InventorySite = {
  project: Str,
  path: Str,
  kind: Str,
  span: Span,
  owner_span: Span,
  edit_span: Span?,
  line: Int,
  owner: Str,
}

type EffectEvidence = {individual: Set[Int], facts: Map[Str, Map[Str]]}

type Cohorts = {proc_sites: Set[Int], effect_sites: Set[Int]}

type RemovedSpans = {keys: List[Str], spans: Map[Str, List[Span]]}

type Options = {views_root: Str?, prepare: Bool, accepted: Str?, candidate: Str?, select: Str}

pure invalid(message: Str) -> Error {
  CorpusError.Invalid(message)
}

## The number of bytes in `span`.
export pure span_length(span: Span) -> Int {
  span.end - span.start
}

## The key of an effect fact: project, path and function, tab separated.
export pure effect_key(project: Str, source: Str, function: Str) -> Str {
  f"{project}\t{source}\t{function}"
}

## The shape of a source-context site, or null for any other site.
export pure source_context_class(site: Int) -> Str? {
  for entry in SOURCE_CONTEXT_CLASSES {
    return entry.shape when entry.site == site
  }

  null
}

# Python's `repr` of a string.
pure py_repr(text: Str) -> Result[Str, Error] {
  let quote = if "'" in text and "\"" not in text { "\"" } else { "'" }
  var shown = text.replace("\\", with: "\\\\").replace(quote, with: f"\\{quote}")
  shown = shown.replace("\t", with: "\\t").replace("\n", with: "\\n").replace("\r", with: "\\r")
  for code in range(32) {
    continue when code in [9, 10, 13]
    let character = bytes.from_ints([code])?.utf8()?
    let digits = "0123456789abcdef"
    let escape = f"\\x{digits.byte_slice(code / 16, length: 1)}{digits.byte_slice(code % 16, length: 1)}"
    shown = shown.replace(character, with: escape) when character in shown
  }

  shown = shown.replace("\u{7f}", with: "\\x7f")
  f"{quote}{shown}{quote}"
}

# Python's `repr` of a list of strings.
pure py_list_repr(items: List[Str]) -> Result[Str, Error] {
  let shown = [py_repr(item)? for item in items]
  f"[{shown.join(", ")}]"
}

# Python's `repr` of a `Counter` whose keys came in `order`: most common
# first, ties in insertion order.
pure counter_repr(order: List[Str], counts: Map[Int], quoted: Bool) -> Result[Str, Error] {
  return "Counter()" when order.is_empty()
  var remaining = order
  let ranked: List[Str] = collect {
    while ! remaining.is_empty() {
      var best = remaining[0]
      for key in remaining {
        best = key when counts[key] > counts[best]
      }

      yield best
      remaining = [key for key in remaining if key != best]
    }
  }

  let shown = [f"{if quoted { py_repr(key)? } else { key }}: {counts[key]}" for key in ranked]
  f"Counter({{{shown.join(", ")}}})"
}

# The string Python's `PurePosixPath` gives `text`: no empty or `.`
# components and no trailing slash.
pure py_path(text: Str) -> Str {
  let leading = if text.starts_with("//") and ! text.starts_with("///") {
    "//"
  } else if text.starts_with("/") {
    "/"
  } else {
    ""
  }
  let parts = [part for part in text.split("/") if part != "" and part != "."]
  let joined = leading + parts.join("/")
  if joined == "" { "." } else { joined }
}

# `base / part` as `pathlib` joins and prints it.
pure py_join(base: Str, part: Str) -> Str {
  return "/" + part when base == "/"
  py_path(f"{base}/{part}")
}

# The components of a relative source path as `PurePosixPath.parts` lists them.
pure path_parts(text: Str) -> List[Str] {
  let pieces = text.split("/")
  return pieces when pieces |> all . != "" and . != "."
  [part for part in pieces if part != "" and part != "."]
}

pure is_decimal(text: Str) -> Bool {
  DECIMAL.matches(text)
}

pure decimal(text: Str) -> Result[Int, Error] {
  guard is_decimal(text) else {
    return Err(invalid(f"invalid literal for int() with base 10: {py_repr(text)?}"))
  }

  text as Int
}

pure is_space(byte: Int) -> Bool {
  byte == 32 or (byte >= 9 and byte <= 13)
}

# Python's `bytes.strip()`: ASCII whitespace off both ends.
pure strip(data: Bytes) -> Bytes {
  var start = 0
  var end = data.len()
  while start < end and is_space(data.byte_at(start) ?? 0) {
    start += 1
  }

  while end > start and is_space(data.byte_at(end - 1) ?? 0) {
    end -= 1
  }

  data[start..end]
}

# Python's `bytes.count`: occurrences that do not overlap.
pure count_bytes(data: Bytes, needle: Bytes) -> Int {
  return data.len() + 1 when needle.is_empty()
  var count = 0
  var start = 0
  while true {
    guard let found = data.find(needle, start:) else { break }
    count += 1
    start = found + needle.len()
  }

  count
}

# The bytes after the first `needle` in `data`, or all of `data` without one,
# as Python's `data.split(needle, 1)[-1]`.
pure after_first(data: Bytes, needle: Bytes) -> Bytes {
  guard let found = data.find(needle) else { return data }
  data[found + needle.len()..]
}

# Rows of a tab-separated table read as Python's `csv.reader` reads them; a
# blank line is an empty row.
pure tsv_rows(text: Str) -> Result[List[List[Str]], Error] {
  return quoted_tsv_rows(text) when "\"" in text and QUOTED_FIELD.matches(text)
  var lines = text.split("\n")
  lines = lines[..-1] when text.ends_with("\n")
  collect {
    for line in lines {
      let bare = if line.ends_with("\r") { line.byte_slice(0, length: line.byte_len() - 1) } else { line }
      yield if bare == "" { [] } else { bare.split("\t") }
    }
  }
}

# `csv.reader` with quoted fields: a field that starts with `"` runs to the
# next lone `"`, `""` inside it is one `"`, and text after its closing quote
# joins the field.
pure quoted_tsv_rows(text: Str) -> Result[List[List[Str]], Error] {
  let data = bytes.from_text(text)
  var rows = []
  var row = []
  var field = []
  var state = "record"
  var index = 0
  while index < data.len() {
    let byte = data.byte_at(index) ?? 0
    let single = data[index..index + 1]
    index += 1
    let line_end = byte == 10 or byte == 13
    if line_end and byte == 13 and data.byte_at(index) == 10 {
      index += 1
    }

    if state == "record" {
      if line_end {
        rows += [[]]
        continue
      }

      state = "field"
    }

    if state == "quoted" {
      if byte == 34 {
        state = "quote"
      } else {
        field += [single]
      }
    } else if state == "quote" and byte == 34 {
      field += [single]
      state = "quoted"
    } else if line_end {
      row += [bytes.concat(field) as Str]
      rows += [row]
      row = []
      field = []
      state = "record"
    } else if byte == 9 {
      row += [bytes.concat(field) as Str]
      field = []
      state = "field"
    } else if state == "field" and byte == 34 {
      state = "quoted"
    } else {
      field += [single]
      state = "in"
    }
  }

  if state != "record" {
    row += [bytes.concat(field) as Str]
    rows += [row]
  }

  Ok(rows)
}

# One field as Python's `csv` writer quotes it with a tab delimiter.
pure csv_field(field: Str) -> Str {
  guard "\t" in field or "\"" in field or "\n" in field or "\r" in field else { return field }
  let doubled = field.replace("\"", with: "\"\"")
  f"\"{doubled}\""
}

# A table as Python's `csv` writer writes it with a tab delimiter and `\n`
# line ends.
pure tsv_text(rows: List[List[Str]]) -> Str {
  let lines = [[csv_field(field) for field in row].join("\t") + "\n" for row in rows]
  lines.join("")
}

## The text of `relative` at `CHECKPOINT` in the repository at `root`. Git
## runs without any inherited `GIT_*` variable and with replace refs off.
export proc frozen_table(root: Path, relative: Str) [process, env, error] -> Result[Str, Error] {
  # An `env` scope cannot remove a variable, so env(1) removes each one.
  let unset = collect {
    for entry in env.entries() {
      if entry.name.starts_with(b"GIT_") {
        yield "-u"
        yield entry.name as Str
      }
    }
  }
  let safe = f"safe.directory={root}"
  let revision = f"{CHECKPOINT}:{relative}"
  let output = try run.text env @unset GIT_NO_REPLACE_OBJECTS=1 git -C $root -c $safe show $revision
  if let Ok(text) = output {
    Ok(text)
  } else {
    Err(invalid(f"cannot read frozen checkpoint table {relative}"))
  }
}

# Rows of a table with a header, as `csv.DictReader` gives them; missing
# trailing fields are absent and blank lines are skipped.
pure read_rows(text: Str, required: List[Str]) -> Result[List[Map[Str]], Error] {
  let rows = tsv_rows(text)?
  let header = if rows.is_empty() { [] } else { rows[0] }
  if rows.is_empty() or (required |> any { |name| name not in header }) {
    return Err(invalid(f"table is missing columns: {py_list_repr(required |> sort)?}"))
  }

  collect {
    for row in rows[1..] {
      continue when row.is_empty()
      var values: Map[Str] = {}
      for index in range(row.len()) {
        values[header[index]] = row[index] when index < header.len()
      }

      yield values
    }
  }
}

pure value(row: Map[Str], name: Str) -> Str {
  row.get(name) ?? ""
}

## Parses a `START..END` byte span of a nonempty range; `field` names the span
## in the error.
export pure parse_span(text: Str, field: Str) -> Result[Span, Error] {
  return Err(invalid(f"missing {field} byte span")) when text == "-"
  let pieces = text.split("..")
  if pieces.len() != 2 or ! (pieces |> all is_decimal(.)) {
    return Err(invalid(f"invalid {field} byte span: {text}"))
  }

  let span = Span(start: pieces[0] as Int, end: pieces[1] as Int)
  return Err(invalid(f"empty or reversed {field} byte span: {text}")) when span.end <= span.start
  Ok(span)
}

pure parse_inventory(text: Str) -> Result[List[InventorySite], Error] {
  let inventory: List[InventorySite] = collect {
    for row in tsv_rows(text)? {
      continue when row.len() < 12 or row[0] != "site" or ! is_decimal(row[1])
      let source_parts = path_parts(row[2])
      let marker = if "typing-cohort-xsh" in source_parts {
        "typing-cohort-xsh"
      } else if "typing-cohort-laputa" in source_parts {
        "typing-cohort-laputa"
      } else {
        return Err(invalid(f"inventory source path has no project root: {row[2]}"))
      }
      let project = if marker == "typing-cohort-xsh" { "xsh" } else { "laputa" }
      var marker_index = 0
      while source_parts[marker_index] != marker {
        marker_index += 1
      }

      let relative = source_parts[marker_index + 1..]
      if relative.is_empty() or ".." in relative {
        let shown = if relative.is_empty() { "." } else { relative.join("/") }
        return Err(invalid(f"invalid project-relative source path: {shown}"))
      }

      let edit_span = if row[7] == "-" { null } else { parse_span(row[7], "edit")? }
      yield InventorySite(
        project:,
        path: relative.join("/"),
        kind: row[3],
        span: parse_span(row[5], "annotation")?,
        owner_span: parse_span(row[6], "owner")?,
        edit_span:,
        line: decimal(row[8])?,
        owner: row[10],
      )
    }
  }
  if inventory.len() != 9194 {
    return Err(invalid(f"frozen inventory has {inventory.len()} sites; expected 9194"))
  }

  Ok(inventory)
}

proc load_effect_evidence(root: Path, sites: List[Site]) [fs, process, env, error] -> Result[EffectEvidence, Error] {
  let individual_rows = read_rows(frozen_table(root, INDIVIDUAL_EFFECTS_PATH)?, ["site", "project", "path", "owner"])?
  var individual_by_id = {[decimal(value(row, "site"))?]: row for row in individual_rows}
  let individual_ids = individual_by_id.keys().to_set()
  if individual_ids.len() != individual_rows.len() {
    return Err(invalid("historical individual effect table contains duplicate sites"))
  }

  if individual_ids.len() != 142 {
    return Err(invalid(f"historical individual effect table has {individual_ids.len()} sites; expected 142"))
  }

  for {key: site_id, value: row} in individual_by_id {
    let matches = site_id < sites.len() and value(row, "project") == sites[site_id].project
      and value(row, "path") == sites[site_id].path and value(row, "owner") == sites[site_id].owner
    return Err(invalid(f"historical individual effect identity differs at site {site_id}")) unless matches
  }

  let targets_path = fp"{root}/{EFFECT_TARGETS_PATH}"
  var line_number = 0
  let targets: List[Str] = collect {
    for line in targets_path.lines()? {
      line_number += 1
      let fields = line.split("\t")
      return Err(invalid(f"{targets_path}:{line_number}: expected three columns")) when fields.len() != 3
      yield effect_key(fields[0], fields[1], fields[2])
    }
  }

  let target_keys = targets.to_set()
  if targets.len() != 60 or target_keys.len() != 60 {
    return Err(invalid(f"effect target table has {targets.len()} unique rows; expected 60"))
  }

  let fact_rows = read_rows(
    fp"{root}/{EFFECT_FACTS_PATH}".read_text()?,
    ["project", "path", "function", "declared", "effective", "required", "source_call_sites"],
  )?
  var facts = {
    [effect_key(value(row, "project"), value(row, "path"), value(row, "function"))]: row
    for row in fact_rows
  }
  if fact_rows.len() != 60 or facts.keys().to_set() != target_keys {
    return Err(invalid("R6 effect facts do not match the frozen 60 target declarations"))
  }

  let effect_ids = set.from(
    [
      site.site
      for site in sites
      if site.kind == "effect-list" and site.reason == EFFECT_REASON
    ],
  )
  if effect_ids.len() != 202 or ! (individual_ids - effect_ids).is_empty() {
    return Err(invalid("historical effect rows do not match the frozen 202 clauses"))
  }

  var fact_ids: Set[Int] = set.empty()
  for site in sites {
    continue when site.site not in effect_ids
    let tokens = site.owner.fields()
    if tokens.len() != 3 or tokens[0] != "proc" or tokens[2] != "effects" {
      return Err(invalid(f"unexpected effect owner at site {site.site}: {site.owner}"))
    }

    if effect_key(site.project, site.path, tokens[1]) in target_keys {
      fact_ids = fact_ids.add(site.site)
    } else if site.site not in individual_ids {
      return Err(invalid(f"effect site {site.site} has no frozen source evidence"))
    }
  }

  if fact_ids.len() != 60 or ! (fact_ids & individual_ids).is_empty() or fact_ids | individual_ids != effect_ids {
    return Err(invalid("the historical 142 and R6 60 evidence sets do not partition all 202 clauses"))
  }

  Ok(EffectEvidence(individual: individual_ids, facts:))
}

## Reads the frozen tables of the repository at `root` and checks their
## denominators and the effect evidence partition.
export proc load_corpus(root: Path) [fs, process, env, error] -> Result[Corpus, Error] {
  let eligibility_rows = read_rows(
    frozen_table(root, ELIGIBILITY_PATH)?,
    ["site", "project", "path", "line", "kind", "category", "owner"],
  )?
  let retained_rows = read_rows(frozen_table(root, RETAINED_PATH)?, ["site", "reason"])?
  if eligibility_rows.len() != 9194 or retained_rows.len() != 1843 {
    return Err(invalid("frozen eligibility or retained-site count changed"))
  }

  var eligibility = {[decimal(value(row, "site"))?]: row for row in eligibility_rows}
  var retained = {[decimal(value(row, "site"))?]: row for row in retained_rows}
  if eligibility.len() != eligibility_rows.len() or retained.len() != retained_rows.len() {
    return Err(invalid("frozen site tables contain duplicate site identities"))
  }

  if eligibility.keys() != [site_id for site_id in range(9194)] {
    return Err(invalid("frozen eligibility site identities are not contiguous from zero"))
  }

  let inventory = parse_inventory(frozen_table(root, INVENTORY_PATH)?)?
  if inventory.len() != eligibility.len() {
    return Err(invalid("frozen inventory and eligibility counts differ"))
  }

  let sites: List[Site] = collect {
    for site_id in range(inventory.len()) {
      let entry = inventory[site_id]
      let row = eligibility[site_id]
      let same = value(row, "project") == entry.project and value(row, "path") == entry.path
        and value(row, "kind") == entry.kind and decimal(value(row, "line"))? == entry.line
        and value(row, "owner") == entry.owner
      return Err(invalid(f"inventory identity differs from frozen eligibility at site {site_id}")) unless same
      let reason = if site_id in retained { value(retained[site_id], "reason") } else { "" }
      yield Site(
        site: site_id,
        project: entry.project,
        path: entry.path,
        line: entry.line,
        kind: entry.kind,
        category: value(row, "category"),
        owner: entry.owner,
        reason:,
        span: entry.span,
        owner_span: entry.owner_span,
        edit_span: entry.edit_span ?? Span(start: 0, end: 0),
      )
    }
  }

  for {key: site_id} in retained {
    return Err(invalid("retained table names a site outside the frozen inventory")) when site_id not in eligibility
  }

  for {key: site_id} in retained {
    if value(eligibility[site_id], "category") not in ["eligible-local", "eligible-internal"] {
      return Err(invalid(f"retained site {site_id} is outside the frozen eligible denominator"))
    }
  }

  if (sites |> where .category == "eligible-local" |> count()) != 693 {
    return Err(invalid("frozen local denominator changed"))
  }

  if (sites |> where .category == "eligible-internal" |> count()) != 2190 {
    return Err(invalid("frozen internal denominator changed"))
  }

  let evidence = load_effect_evidence(root, sites)?
  Ok(Corpus(sites:, eligibility:, retained:, individual_effect_ids: evidence.individual, effect_facts: evidence.facts))
}

# The kind of `target` without following a final link, or null when it
# cannot be read.
proc entry_kind(target: Str) [fs] -> Str? {
  if let Ok(info) = fs.stat(fp"{target}", follow_symlinks: false) {
    info.kind
  } else {
    null
  }
}

## The directory of `project` in the source view at `view_root`; both must be
## real directories.
export proc project_root(view_root: Str, project: Str) [fs, error] -> Result[Str, Error] {
  let root = py_path(view_root)
  if entry_kind(root) != "dir" {
    return Err(invalid(f"source view root must be a real directory: {root}"))
  }

  let source_root = py_join(root, project)
  if entry_kind(source_root) != "dir" {
    return Err(invalid(f"project source root must be a real directory: {source_root}"))
  }

  Ok(source_root)
}

## The digest line of the source view at `view_root`.
export proc source_view_digest(view_root: Str) [fs, error] -> Result[view_digest.ViewDigest, Error] {
  if let Ok(found) = view_digest.view_digest(fp"{view_root}") {
    Ok(found)
  } else {
    Err(invalid(f"cannot digest source view {py_path(view_root)}"))
  }
}

## Fails unless the source view at `view_root` has the expected digest line.
export proc verify_view_digest(view_root: Str, expected: view_digest.ViewDigest) [fs, error] -> Result[Unit, Error] {
  let found = source_view_digest(view_root)?
  if found != expected {
    return Err(invalid(f"{expected.name} source view does not match the accepted 1,040-edit digest"))
  }
}

pure retained_rows_by_site(rows: List[List[Str]], source_name: Str) -> Result[Map[Int, List[Str]], Error] {
  var values: Map[Int, List[Str]] = {}
  for row in rows {
    if row.len() != 2 or ! is_decimal(row[0]) or row[1] == "" {
      return Err(invalid(f"invalid retained row in {source_name}: {py_list_repr(row)?}"))
    }

    let site_id = row[0] as Int
    return Err(invalid(f"duplicate retained site {site_id} in {source_name}")) when site_id in values
    values[site_id] = row
  }

  Ok(values)
}

pure meaning_selector_reason(selector: WcSelector) -> Str {
  f"source meaning selector: {selector.annotation} UInt fields and return schema in pure {selector.owner}"
}

## The reason of the nominal context selector at `HOST_LINK_CONTEXT_SITE`,
## after checking that `site` and its annotation in the view at `original`
## are the frozen ones.
export proc host_link_context_selector_reason(original: Str, site: Site) [fs, error] -> Result[Str, Error] {
  let found = exact_site_bytes(original, site)?
  let same = site.site == HOST_LINK_CONTEXT_SITE and site.project == "xsh" and site.path == "dev/docker.xsh"
    and site.kind == "parameter-type" and site.category == "eligible-internal"
    and site.owner == "proc host_link_tools parameter ctx" and site.reason == PROC_PARAMETER_REASON
    and found.annotation == b"context.Context"
  return Err(invalid(f"nominal context meaning selector differs from frozen source at site {site.site}")) unless same
  Ok(HOST_LINK_CONTEXT_REASON)
}

# Proc contract sites and joint-effect sites among the retained ones.
pure retained_cohorts(corpus: Corpus) -> Cohorts {
  let retained = [site for site in corpus.sites if site.site in corpus.retained]
  {
    proc_sites: set.from([site.site for site in retained if site.reason in [PROC_PARAMETER_REASON, PROC_RETURN_REASON]]),
    effect_sites: set.from(
      [
        site.site
        for site in retained
        if site.kind == "effect-list" and site.reason == EFFECT_REASON
      ],
    ),
  }
}

# Python's `re.match(rb"Result\s*\[", annotation)`.
pure is_result_annotation(annotation: Bytes) -> Bool {
  return false unless annotation.starts_with(b"Result")
  var index = 6
  while is_space(annotation.byte_at(index) ?? 0) {
    index += 1
  }

  annotation.byte_at(index) == 91
}

# The retained rows of the semantic candidate: all retained rows except the
# selected Proc contracts and the joint effects, with the four wc meaning
# selectors restored and the nominal context reason revised.
proc semantic_joint_candidate_rows(views_root: Str, corpus: Corpus) [fs, error] -> Result[List[List[Str]], Error] {
  let original = py_join(views_root, "original")
  let cohorts = retained_cohorts(corpus)
  var plain_returns: Set[Int] = set.empty()
  for site in corpus.sites {
    if site.site in corpus.retained and site.reason == PROC_RETURN_REASON {
      plain_returns = plain_returns.add(site.site) unless is_result_annotation(
        exact_site_bytes(original, site)?.annotation,
      )
    }
  }

  if cohorts.proc_sites.len() != 758 or cohorts.effect_sites.len() != 202 or plain_returns.len() != 39 {
    return Err(invalid("semantic candidate does not preserve the frozen Proc and effect partition"))
  }

  let dropped = cohorts.proc_sites - plain_returns | cohorts.effect_sites
  var rows: Map[Int, List[Str]] = {}
  for {key: site_id, value: row} in corpus.retained {
    rows[site_id] = [f"{site_id}", value(row, "reason")] when site_id not in dropped
  }

  for selector in WC_RETURN_SELECTORS {
    let site = corpus.sites[selector.site]
    let found = exact_site_bytes(original, site)?
    let same = site.project == "xsh" and site.path == "core/wc.xsh" and site.kind == "return-type"
      and site.owner == f"pure {selector.owner} return" and found.annotation == bytes.from_text(selector.annotation)
    return Err(invalid(f"meaning selector differs from frozen source at site {selector.site}")) unless same
    rows[selector.site] = [f"{selector.site}", meaning_selector_reason(selector)]
  }

  rows[HOST_LINK_CONTEXT_SITE] = [
    f"{HOST_LINK_CONTEXT_SITE}",
    host_link_context_selector_reason(original, corpus.sites[HOST_LINK_CONTEXT_SITE])?,
  ]
  let accepted = [[f"{site_id}", value(row, "reason")] for {key: site_id, value: row} in corpus.retained]
  let result = [row for {value: row} in rows]
  validate_frozen_candidate_rows(accepted, result, cohorts.proc_sites, cohorts.effect_sites)
  Ok(result)
}

## Fails unless the candidate retained rows differ from the accepted rows only
## as the frozen cohorts allow: Proc contract rows removed, all joint-effect
## rows or none removed, all four wc meaning selectors or none restored, and
## the nominal context reason revised.
export pure validate_frozen_candidate_rows(
  accepted_rows: List[List[Str]],
  candidate_rows: List[List[Str]],
  proc_sites: Set[Int],
  effect_sites: Set[Int],
) -> Result[Unit, Error] {
  let accepted = retained_rows_by_site(accepted_rows, "accepted table")?
  let candidate = retained_rows_by_site(candidate_rows, "candidate table")?
  let accepted_sites = accepted.keys().to_set()
  let candidate_sites = candidate.keys().to_set()
  let expected_rows = EXPECTED_COUNTS.values() |> sum
  if accepted_sites.len() != expected_rows or proc_sites.len() != 758 or effect_sites.len() != 202
    or ! (proc_sites - accepted_sites).is_empty() or ! (effect_sites - accepted_sites).is_empty()
    or ! (proc_sites & effect_sites).is_empty() {
    return Err(invalid("candidate validation inputs do not describe the frozen retained cohorts"))
  }

  let selectors = set.from([selector.site for selector in WC_RETURN_SELECTORS])
  let restored = candidate_sites - accepted_sites
  if ! (restored - selectors).is_empty() {
    return Err(invalid("candidate introduces rows outside the frozen retained cohort"))
  }

  if ! restored.is_empty() and restored != selectors {
    return Err(invalid("candidate must restore all four verified wc meaning selectors"))
  }

  for selector in WC_RETURN_SELECTORS {
    if selector.site in restored and candidate[selector.site][1] != meaning_selector_reason(selector) {
      return Err(invalid("candidate changes a verified meaning selector reason"))
    }
  }

  let removed = accepted_sites - candidate_sites
  if ! (removed - proc_sites - effect_sites).is_empty() {
    return Err(invalid("candidate removes a retained row outside selected Proc and joint-effect cohorts"))
  }

  let removed_effects = removed & effect_sites
  if ! removed_effects.is_empty() and removed_effects != effect_sites {
    return Err(invalid("candidate must remove either zero or all 202 joint-effect rows"))
  }

  for site_id in candidate_sites & accepted_sites {
    continue when candidate[site_id] == accepted[site_id]
    let revised = site_id == HOST_LINK_CONTEXT_SITE and accepted[site_id][1] == PROC_PARAMETER_REASON
      and candidate[site_id][1] == HOST_LINK_CONTEXT_REASON
    return Err(invalid("candidate changes a frozen retained row")) unless revised
  }
}

# An operating-system failure `message` on `source` as Python words it:
# `[Errno N] strerror: 'source'`; any other message is kept.
pure os_error_text(message: Str, source: Str) -> Result[Str, Error] {
  return message when ! OS_ERROR.matches(message)
  let found = OS_ERROR.captures(message)
  Ok(f"[Errno {found[2]}] {found[1]}: {py_repr(source)?}")
}

# The rows after the header of a retained table at `source`.
proc retained_file(source: Str) [fs, error] -> Result[List[List[Str]], Error] {
  let text = fp"{source}".read_text() ?? { |failure|
    return Err(invalid(os_error_text(failure.message, source)?))
  }
  let rows = tsv_rows(text)?
  if rows.is_empty() or rows[0] != ["site", "reason"] {
    return Err(invalid(f"invalid retained table header: {source}"))
  }

  Ok(rows[1..])
}

## Validates the retained table at `candidate_path` against the accepted table
## at `accepted_path`, which must equal the frozen retained cohort. With a
## `views_root`, the source views are verified first and a revised nominal
## context reason is checked against the original view.
export proc validate_frozen_candidate(
  root: Path,
  accepted_path: Str,
  candidate_path: Str,
  views_root: Str?,
) [fs, process, env, error] -> Result[Unit, Error] {
  let corpus = load_corpus(root)?
  if views_root != null {
    validate_views(views_root, corpus)
  }

  let accepted_rows = retained_file(accepted_path)?
  let accepted = retained_rows_by_site(accepted_rows, accepted_path)?
  var expected = {
    site_id: [f"{site_id}", value(row, "reason")]
    for {key: site_id, value: row} in corpus.retained
  }
  return Err(invalid("accepted table does not match the frozen retained cohort")) when accepted != expected
  let cohorts = retained_cohorts(corpus)
  let candidate_rows = retained_file(candidate_path)?
  validate_frozen_candidate_rows(accepted_rows, candidate_rows, cohorts.proc_sites, cohorts.effect_sites)
  if views_root != null and [f"{HOST_LINK_CONTEXT_SITE}", HOST_LINK_CONTEXT_REASON] in candidate_rows {
    let site = corpus.sites[HOST_LINK_CONTEXT_SITE]
    let _ = py_join(views_root, "original") |> host_link_context_selector_reason(_, site)?
  }
}

## The path of `relative` in `project` of the source view at `view_root`. Each
## component must exist and must not be a symbolic link, the parents must be
## directories and the file a regular file.
export proc safe_source_file(view_root: Str, project: Str, relative: Str) [fs, error] -> Result[Str, Error] {
  let base = project_root(view_root, project)?
  let parts = path_parts(relative)
  if relative.starts_with("/") or parts.is_empty() or ".." in parts {
    return Err(invalid(f"source path is not project-relative: {relative}"))
  }

  var current = base
  for index in range(parts.len()) {
    current = py_join(current, parts[index])
    let kind = entry_kind(current)
    return Err(invalid(f"source path is unavailable: {current}")) when kind == null
    return Err(invalid(f"source file path contains a symlink: {current}")) when kind == "symlink"
    if index < parts.len() - 1 and kind != "dir" {
      return Err(invalid(f"source path parent is not a directory: {current}"))
    }

    if index == parts.len() - 1 and kind != "file" {
      return Err(invalid(f"source path is not a regular file: {current}"))
    }
  }

  Ok(current)
}

pure sorted_spans(spans: List[Span]) -> List[Span] {
  spans |> sort-by { |span| span.start * 4294967296 + span.end }
}

# The accepted removal spans by `effect_key(project, path, "")`, sorted, with
# the keys in the order their first site came.
pure spans_by_file(sites: List[Site], eligible_ids: Set[Int], retained_ids: Set[Int]) -> Result[RemovedSpans, Error] {
  var removed: Map[Str, List[Span]] = {}
  let keys: List[Str] = collect {
    for site in sites {
      continue when site.site not in eligible_ids or site.site in retained_ids
      return Err(invalid(f"removed site {site.site} has no edit span")) when span_length(site.edit_span) == 0
      let key = f"{site.project}\t{site.path}"
      if key not in removed {
        yield key
        removed[key] = []
      }

      removed[key] = removed[key] + [site.edit_span]
    }
  }

  var total = 0
  for key in keys {
    let spans = sorted_spans(removed[key])
    removed[key] = spans
    total += spans.len()
    for index in range(1, spans.len()) {
      continue when spans.len() < 2
      if spans[index - 1].end > spans[index].start {
        let names = key.split("\t")
        return Err(invalid(f"accepted removal spans overlap in {names[0]}:{names[1]}"))
      }
    }
  }

  return Err(invalid("accepted source view does not contain the frozen 1,040-removal set")) when total != 1040
  Ok(RemovedSpans(keys:, spans: removed))
}

## `source` with every span removed; the spans must not overlap or reach past
## the end.
export pure erase_spans(source: Bytes, spans: List[Span]) -> Result[Bytes, Error] {
  let ordered = sorted_spans(spans) |> sort-by(desc: true) { |span| span.start * 4294967296 + span.end }
  for index in range(1, ordered.len()) {
    continue when ordered.len() < 2
    return Err(invalid("source edit spans overlap")) when ordered[index - 1].start < ordered[index].end
  }

  var result = source
  for span in ordered {
    return Err(invalid("source edit span is outside its source file")) when span.end > result.len()
    result = bytes.concat([result[..span.start], result[span.end..]])
  }

  Ok(result)
}

pure bytes_before(spans: List[Span], offset: Int) -> Int {
  spans |> where .end <= offset |> map span_length(.) |> sum
}

# What Python's `compare_tree` tuple held at index 1 for `entry`.
pure entry_identity(entry: compare_tree.TreeEntry) -> Str {
  if entry.kind == "symlink" {
    entry.target
  } else if entry.kind == "other" {
    f"{entry.format}"
  } else {
    f"{entry.mode}"
  }
}

## Verifies the `original` and `reduced-1040` source views below `views_root`:
## their digests, and that the reduced view differs from the original only by
## the frozen 1,040 removals.
export proc validate_views(views_root: Str, corpus: Corpus) [fs, error] -> Result[Unit, Error] {
  let original_root = py_join(views_root, "original")
  let reduced_root = py_join(views_root, "reduced-1040")
  for view in [original_root, reduced_root] {
    guard entry_kind(view) == "dir" else {
      return Err(invalid(f"expected immutable source view directory: {view}"))
    }

    for project in ["xsh", "laputa"] {
      let _ = project_root(view, project)?
    }
  }

  for name in ["original", "reduced-1040"] {
    let expected = view_digest.ViewDigest(name:, count: EXPECTED_VIEW_ENTRIES, digest: EXPECTED_VIEW_DIGESTS[name])
    verify_view_digest(py_join(views_root, name), expected)
  }

  let eligible_ids = set.from(
    [
      site_id
      for {key: site_id, value: row} in corpus.eligibility
      if value(row, "category") in ["eligible-local", "eligible-internal"]
    ],
  )
  let retained_ids = corpus.retained.keys().to_set()
  if eligible_ids.len() != 2883 or (eligible_ids - retained_ids).len() != 1040 {
    return Err(invalid("frozen eligible and retained counts no longer describe 1,040 removals"))
  }

  let removed = spans_by_file(corpus.sites, eligible_ids, retained_ids)?
  for project in ["xsh", "laputa"] {
    let original_project = project_root(original_root, project)?
    let reduced_project = project_root(reduced_root, project)?
    let original_entries = compare_tree.entries(fp"{original_project}")?
    let reduced_entries = compare_tree.entries(fp"{reduced_project}")?
    if original_entries.keys() != reduced_entries.keys() {
      return Err(invalid(f"{project} source views contain different paths"))
    }

    for relative in original_entries.keys() |> sort-by compare_tree.path_order(.) {
      let left_entry = original_entries[relative]
      let right_entry = reduced_entries[relative]
      if left_entry.kind != right_entry.kind or entry_identity(left_entry) != entry_identity(right_entry) {
        return Err(invalid(f"source view metadata differs at {project}:{relative}"))
      }

      continue when left_entry.kind != "file"
      let key = f"{project}\t{relative}"
      let spans = if key in removed.spans { removed.spans[key] } else { [] }
      let expected_size = left_entry.size - (spans |> map span_length(.) |> sum)
      if right_entry.size != expected_size {
        return Err(invalid(f"source view size differs from accepted spans at {project}:{relative}"))
      }

      let left = fp"{py_join(original_project, relative)}".read_bytes()?
      let right = fp"{py_join(reduced_project, relative)}".read_bytes()?
      if spans.is_empty() {
        return Err(invalid(f"unselected source bytes differ at {project}:{relative}")) when left != right
      } else if right != erase_spans(left, spans)? {
        return Err(invalid(f"source bytes differ from accepted spans at {project}:{relative}"))
      }
    }
  }
}

pure line_at(source: Bytes, offset: Int) -> Int {
  source[..offset].split(b"\n").len()
}

## The bytes of `site` in the source view at `view_root`, after checking its
## line and that its spans nest.
export proc exact_site_bytes(view_root: Str, site: Site) [fs, error] -> Result[SiteBytes, Error] {
  let source = fp"{safe_source_file(view_root, site.project, site.path)?}".read_bytes()?
  if site.span.end > source.len() or site.owner_span.end > source.len() {
    return Err(invalid(f"source span is outside {site.project}:{site.path} at site {site.site}"))
  }

  if line_at(source, site.span.start) != site.line {
    return Err(invalid(f"source line differs at frozen site {site.site}"))
  }

  let nested = site.owner_span.start <= site.span.start and site.span.start < site.span.end
    and site.span.end <= site.owner_span.end
  return Err(invalid(f"site {site.site} falls outside its frozen owner span")) unless nested
  let edited = site.edit_span.end == 0 or (site.edit_span.start <= site.span.start
    and site.span.start < site.span.end and site.span.end <= site.edit_span.end)
  return Err(invalid(f"site {site.site} falls outside its edit span")) unless edited
  let annotation = source[site.span.start..site.span.end]
  let owner = source[site.owner_span.start..site.owner_span.end]
  if annotation.is_empty() or owner.is_empty() {
    return Err(invalid(f"site {site.site} has empty source evidence"))
  }

  let line_end = source.find(b"\n", start: site.span.end) ?? source.len()
  Ok(SiteBytes(source:, annotation:, owner:, context: source[site.owner_span.start..line_end]))
}

## The span of a retained site's annotation in the reduced view, after
## checking that the annotation and the owner's other bytes survived the
## accepted removals in `removed_spans` (keyed `project`, tab, `path`).
export pure reduced_site_bytes(
  site: Site,
  original: Bytes,
  reduced: Bytes,
  removed_spans: Map[Str, List[Span]],
) -> Result[Span, Error] {
  let key = f"{site.project}\t{site.path}"
  let file_spans = if key in removed_spans { removed_spans[key] } else { [] }
  if file_spans |> any { |span| span.start < site.span.end and site.span.start < span.end } {
    return Err(invalid(f"retained annotation overlaps an accepted removal at site {site.site}"))
  }

  let original_annotation = original[site.span.start..site.span.end]
  let reduced_start = site.span.start - bytes_before(file_spans, site.span.start)
  if reduced[reduced_start..reduced_start + original_annotation.len()] != original_annotation {
    return Err(invalid(f"retained annotation bytes changed in the reduced view at site {site.site}"))
  }

  let owner_spans = [
    Span(start: span.start - site.owner_span.start, end: span.end - site.owner_span.start)
    for span in file_spans
    if site.owner_span.start <= span.start and span.end <= site.owner_span.end
  ]
  let owner_overlaps = file_spans |> where { |span|
    span.start < site.owner_span.end and site.owner_span.start < span.end
  }
  if owner_spans.len() != owner_overlaps.len() {
    return Err(invalid(f"an accepted removal crosses the owner boundary at site {site.site}"))
  }

  let expected_owner = erase_spans(original[site.owner_span.start..site.owner_span.end], owner_spans)?
  let reduced_owner_start = site.owner_span.start - bytes_before(file_spans, site.owner_span.start)
  if reduced[reduced_owner_start..reduced_owner_start + expected_owner.len()] != expected_owner {
    return Err(invalid(f"owner source bytes changed in the reduced view at site {site.site}"))
  }

  Ok(Span(start: reduced_start, end: reduced_start + original_annotation.len()))
}

## The classification of a retained site from its reason and its source
## bytes; fails for a site no frozen class covers.
export pure classification(site: Site, annotation: Bytes, owner: Bytes) -> Result[Classification, Error] {
  if site.reason == PROC_PARAMETER_REASON {
    if site.kind != "parameter-type" or ! site.owner.starts_with("proc ") {
      return Err(invalid(f"unexpected Proc parameter contract at site {site.site}"))
    }

    return Ok(Classification(kind: "proc-parameter-contract", witness_type: "declaration-recheck"))
  }

  if site.reason == PROC_RETURN_REASON {
    if site.kind != "return-type" or ! site.owner.starts_with("proc ") {
      return Err(invalid(f"unexpected Proc return contract at site {site.site}"))
    }

    return Ok(Classification(kind: "proc-return-contract", witness_type: "declaration-recheck"))
  }

  if site.kind == "effect-list" and site.reason == EFFECT_REASON {
    return Ok(Classification(kind: "effect-joint-proof-pending", witness_type: "all-202-effects-joint"))
  }

  let single = count_bytes(owner, annotation) == 1
  if site.site == 3598 {
    let initializer = strip(if single { after_first(owner, annotation) } else { b"" })
    let braced = initializer.starts_with(b"= {") and initializer.ends_with(b"}")
    let matches_selector = strip(annotation) == b"Map[Str]" and b"fence_labels" in owner and braced
      and ! strip(initializer[3..-1]).is_empty()
    return Err(invalid("frozen nonempty Map selector at site 3598 changed")) unless matches_selector
    return Ok(Classification(kind: "map-literal-selection", witness_type: "one-site-source-meaning-control"))
  }

  if site.kind == "local-type" and annotation.starts_with(b"Map[") and single
    and strip(after_first(owner, annotation)) == b"= {}" {
    return Ok(Classification(kind: "empty-map-record-selection", witness_type: "one-site-source-meaning-control"))
  }

  if site.site in [3599, 3665] {
    if strip(annotation) != b"Str" or b".replace(" not in owner {
      return Err(invalid(f"frozen ambiguous replace control changed at site {site.site}"))
    }

    return Ok(Classification(kind: "replace-overload-control", witness_type: "one-site-negative-control"))
  }

  if site.site == 2850 {
    if b"{field}" not in owner or b"meminfo." not in owner {
      return Err(invalid("frozen interpolation-only input at site 2850 changed"))
    }

    return Ok(
      Classification(kind: "interpolation-contract-pending", witness_type: "source-observation-contract-recheck"),
    )
  }

  if source_context_class(site.site) != null {
    return Ok(Classification(kind: "source-context-pending", witness_type: "source-shape-review"))
  }

  if site.reason.starts_with("joint check check.") {
    return Ok(Classification(kind: "historical-diagnostic-only-pending", witness_type: "declaration-group-recheck"))
  }

  Err(invalid(f"no frozen source classification for retained site {site.site}"))
}

## The declaration group of a site: project, path and the declaration's
## keyword and name, or the whole owner for other owners.
export pure declaration_key(site: Site) -> Str {
  let tokens = site.owner.fields()
  if tokens.len() > 1 and tokens[0] in ["pure", "proc", "stream"] {
    return f"{site.project}:{site.path}:{tokens[0]} {tokens[1]}"
  }

  f"{site.project}:{site.path}:{site.owner}"
}

## The source shape of a historical diagnostic-only declaration group from
## the cues in its owner's body and the kinds of its retained sites.
export pure historical_source_shape(site: Site, owner: Bytes, declaration_kinds: Set[Str]) -> Result[Str, Error] {
  let declared = site.owner.starts_with("pure ") or site.owner.starts_with("proc ") or site.owner.starts_with("stream ")
  let raw_body = if declared { after_first(owner, b"{") } else { after_first(owner, b"=") }
  let body = raw_body as Str
  var cues: Set[Str] = set.empty()
  cues = cues.add("iter") when CUE_ITER.matches(body)
  cues = cues.add("join") when CUE_JOIN.matches(body)
  cues = cues.add("construction") when CUE_CONSTRUCTION.matches(body)
  cues = cues.add("match") when CUE_MATCH.matches(body)
  cues = cues.add("call") when CUE_CALL.matches(body)
  cues = cues.add("method") when CUE_METHOD.matches(body)
  cues = cues.add("arith") when CUE_ARITH.matches(body)
  cues = cues.add("field") when CUE_FIELD.matches(body)
  cues = cues.add("index") when CUE_INDEX.matches(body)
  cues = cues.add("format") when CUE_FORMAT.matches(body)
  let strong = [cue for cue in STRONG_SOURCE_SHAPE_CUES if cue in cues]
  return Ok("coupled-parameter-return") when "parameter-type" in declaration_kinds and "return-type" in declaration_kinds
  return Ok("mixed-strong-cues") when strong.len() > 1
  if strong.len() == 1 {
    let shape = if strong[0] == "iter" {
      "iteration-collection"
    } else if strong[0] == "join" {
      "optional-row-join"
    } else if strong[0] == "construction" {
      "record-variant-construction"
    } else {
      "variant-match"
    }
    return Ok(shape)
  }

  return Ok("typed-call-method") when "call" in cues or "method" in cues
  return Ok("operator-member-index") when "arith" in cues or "field" in cues or "index" in cues
  return Ok("format-interpolation") when "format" in cues
  if "local-type" in declaration_kinds {
    return Ok(if strip(raw_body) == b"[]" { "empty-collection-initializer" } else { "other-typed-initializer" })
  }

  Err(invalid(f"historical site {site.site} has no source-shape cue"))
}

## The lexical effect-spelling candidate graph over the 202 retained effect
## clauses: an edge where an R6 fact's call names exactly one other effect
## clause of the same file. Candidates are not resolved call edges.
export pure effect_spelling_candidate_components(corpus: Corpus) -> Result[EffectComponents, Error] {
  let effect_sites = [
    site
    for site in corpus.sites
    if site.site in corpus.retained and site.kind == "effect-list" and site.reason == EFFECT_REASON
  ]
  var site_by_target: Map[Str, Int] = {}
  var adjacency: Map[Int, Set[Int]] = {}
  for site in effect_sites {
    let key = effect_key(site.project, site.path, site.owner.fields()[1])
    if key in site_by_target {
      let parts = key.split("\t")
      return Err(
        invalid(
          f"duplicate effect target source site: ({py_list_repr(parts)?.byte_slice(1, length: py_list_repr(parts)?.byte_len() - 2)})",
        ),
      )
    }

    site_by_target[key] = site.site
    adjacency[site.site] = set.empty()
  }

  var pair_keys: Set[Str] = set.empty()
  let pairs: List[EffectPair] = collect {
    for {key, value: fact} in corpus.effect_facts {
      guard let caller = site_by_target.get(key) else {
        let parts = key.split("\t")
        let listed = py_list_repr(parts)?
        return Err(
          invalid(f"effect fact has no retained source site: ({listed.byte_slice(1, length: listed.byte_len() - 2)})"),
        )
      }

      let names = key.split("\t")
      for call in value(fact, "source_call_sites").split(";") {
        let separator = call.find(":")
        continue when separator == null
        let callee_name = call.byte_slice(separator + 1)
        continue when ! UNQUALIFIED_NAME.matches(callee_name)
        guard let callee = site_by_target.get(effect_key(names[0], names[1], callee_name)) else { continue }
        continue when caller == callee
        let pair_key = f"{caller}:{callee}"
        if pair_key not in pair_keys {
          pair_keys = pair_keys.add(pair_key)
          yield EffectPair(caller:, callee:)
        }

        adjacency[caller] = adjacency[caller].add(callee)
        adjacency[callee] = adjacency[callee].add(caller)
      }
    }
  }

  var labels: Map[Int, Str] = {}
  var size_order = []
  var size_counts: Map[Int] = {}
  var visited: Set[Int] = set.empty()
  for {key: start} in adjacency {
    continue when start in visited
    var component: Set[Int] = set.empty()
    var pending = [start]
    var next = 0
    visited = visited.add(start)
    while next < pending.len() {
      let current = pending[next]
      next += 1
      component = component.add(current)
      for neighbor in adjacency[current] - visited {
        visited = visited.add(neighbor)
        pending += [neighbor]
      }
    }

    let size = f"{component.len()}"
    if size not in size_counts {
      size_order += [size]
      size_counts[size] = 0
    }

    size_counts[size] = size_counts[size] + 1
    let members = component.to_list()
    if members.len() > 1 {
      for member in members {
        labels[member] = f"lexical-candidate-component:{members[0]}"
      }
    } else {
      let site = corpus.sites[members[0]]
      let key = effect_key(site.project, site.path, site.owner.fields()[1])
      labels[members[0]] = if key in corpus.effect_facts {
        "source-fact-no-spelling-candidate"
      } else {
        "lint-only-outgoing-spellings-unavailable"
      }
    }
  }

  if effect_sites.len() != 202 or corpus.effect_facts.len() != 60 {
    return Err(invalid("effect spelling graph no longer covers the frozen 202 sites and 60 fact rows"))
  }

  let expected_sizes: Map[Int] = {"1": 157, "2": 4, "3": 1, "9": 1, "25": 1}
  if pairs.len() != 42 or size_counts != expected_sizes {
    return Err(
      invalid(
        f"effect spelling graph changed: {pairs.len()} pairs, {counter_repr(size_order, size_counts, false)?} components",
      ),
    )
  }

  var sizes = {[key as Int]: count for {key, value: count} in size_counts}
  Ok(EffectComponents(labels:, pairs:, sizes:))
}

## `value` decoded as UTF-8 with backslashes, tabs, carriage returns and
## newlines escaped.
export pure format_bytes(value: Bytes) -> Result[Str, Error] {
  let text = value as Str
  text.replace("\\", with: "\\\\").replace("\t", with: "\\t").replace("\r", with: "\\r").replace("\n", with: "\\n")
}

pure selected(row: List[Str], selection: Str) -> Bool {
  let proc_row = row[7] in ["proc-parameter-contract", "proc-return-contract"]
  let effect_row = row[7] == "effect-joint-proof-pending"
  if selection == "proc" {
    proc_row
  } else if selection == "effects" {
    effect_row
  } else if selection == "remaining" {
    ! proc_row and ! effect_row
  } else {
    true
  }
}

## The witness rows of the retained sites in the source views below
## `views_root`, limited to `selection` (`all`, `proc`, `effects` or
## `remaining`); each row holds the 19 fields of the witness table.
export proc witness_rows(
  views_root: Str,
  corpus: Corpus,
  selection: Str,
) [fs, error] -> Result[List[List[Str]], Error] {
  let original_root = py_join(views_root, "original")
  let reduced_root = py_join(views_root, "reduced-1040")
  let eligible_ids = set.from(
    [
      site_id
      for {key: site_id, value: row} in corpus.eligibility
      if value(row, "category") in ["eligible-local", "eligible-internal"]
    ],
  )
  let removed = spans_by_file(corpus.sites, eligible_ids, corpus.retained.keys().to_set())?
  let effect_components = effect_spelling_candidate_components(corpus)?
  var diagnostic_kinds: Map[Str, Set[Str]] = {}
  var diagnostic_owners: Map[Str, Bytes] = {}
  var first_site_by_group: Map[Str, Site] = {}
  let rows: List[List[Str]] = collect {
    for site in corpus.sites {
      continue when site.site not in corpus.retained
      let group_key = declaration_key(site)
      first_site_by_group[group_key] = site when group_key not in first_site_by_group
      let found = exact_site_bytes(original_root, site)?
      let reduced = fp"{safe_source_file(reduced_root, site.project, site.path)?}".read_bytes()?
      let reduced_span = reduced_site_bytes(site, found.source, reduced, removed.spans)?
      let classified = classification(site, found.annotation, found.owner)?
      var effect_evidence = ""
      var group_name = group_key
      var effect_component = ""
      if classified.kind == "effect-joint-proof-pending" {
        if site.site in corpus.individual_effect_ids {
          effect_evidence = "historical individual lint finding; not a joint proof"
        } else {
          let fact = corpus.effect_facts[effect_key(site.project, site.path, site.owner.fields()[1])]
          effect_evidence = f"R6 declared={value(fact, "declared")}; effective={value(fact, "effective")}; "
            + f"required={value(fact, "required")}; calls={value(fact, "source_call_sites")}"
        }

        group_name = "all-202-effect-clauses"
        effect_component = effect_components.labels[site.site]
      }

      if classified.kind == "historical-diagnostic-only-pending" {
        let kinds: Set[Str] = if group_name in diagnostic_kinds { diagnostic_kinds[group_name] } else { set.empty() }
        diagnostic_kinds[group_name] = kinds.add(site.kind)
        diagnostic_owners[group_name] = found.owner
      }

      yield [
        f"{site.site}",
        site.project,
        site.path,
        f"{site.line}",
        site.kind,
        site.owner,
        site.reason,
        classified.kind,
        "in-scope; source-only; pending executable recheck; no necessity or removal claim",
        classified.witness_type,
        group_name,
        f"site:{site.site}",
        f"{site.span.start}..{site.span.end}",
        f"{reduced_span.start}..{reduced_span.end}",
        format_bytes(found.annotation)?,
        format_bytes(found.context)?,
        effect_evidence,
        source_context_class(site.site) ?? "",
        effect_component,
      ]
    }
  }

  var diagnostic_shapes = {
    group_name: historical_source_shape(first_site_by_group[group_name], owner, diagnostic_kinds[group_name])?
    for {key: group_name, value: owner} in diagnostic_owners
  }
  var shape_sites: Map[Int] = {}
  var shape_groups: Map[Str, Set[Str]] = {}
  var context_counts: Map[Int] = {}
  let context_order: List[Str] = collect {
    for row in rows {
      if row[7] == "historical-diagnostic-only-pending" {
        let shape = diagnostic_shapes[row[10]]
        shape_sites[shape] = (shape_sites.get(shape) ?? 0) + 1
        let groups: Set[Str] = if shape in shape_groups { shape_groups[shape] } else { set.empty() }
        shape_groups[shape] = groups.add(row[10])
      } else if row[7] == "source-context-pending" {
        if row[17] not in context_counts {
          yield row[17]
          context_counts[row[17]] = 0
        }

        context_counts[row[17]] = context_counts[row[17]] + 1
      }
    }
  }

  var summary_matches = true
  let summary: List[Str] = collect {
    for expected in EXPECTED_DIAGNOSTIC_SOURCE_SHAPES {
      let sites = shape_sites.get(expected.shape) ?? 0
      let groups = if expected.shape in shape_groups { shape_groups[expected.shape].len() } else { 0 }
      summary_matches = summary_matches and sites == expected.sites and groups == expected.groups
      yield f"{py_repr(expected.shape)?}: ({sites}, {groups})"
    }
  }

  if ! summary_matches {
    return Err(invalid(f"historical source-shape partition changed: {{{summary.join(", ")}}}"))
  }

  if context_counts != EXPECTED_SOURCE_CONTEXT_SHAPES {
    return Err(invalid(f"source-context shape partition changed: {counter_repr(context_order, context_counts, true)?}"))
  }

  let shaped = collect {
    for row in rows {
      yield if row[7] == "historical-diagnostic-only-pending" {
        [@row[..17], diagnostic_shapes[row[10]], @row[18..]]
      } else {
        row
      }
    }
  }
  var counts: Map[Int] = {}
  let count_order: List[Str] = collect {
    for row in shaped {
      if row[7] not in counts {
        yield row[7]
        counts[row[7]] = 0
      }

      counts[row[7]] = counts[row[7]] + 1
    }
  }

  if counts != EXPECTED_COUNTS {
    let shown = [f"{py_repr(key)?}: {counts[key]}" for key in count_order]
    return Err(invalid(f"frozen classifications changed: {{{shown.join(", ")}}}"))
  }

  return Err(invalid(f"unknown witness selection: {selection}")) when selection not in SELECTIONS
  Ok(shaped |> where { |row| selected(row, selection) })
}

# Prints the usage and an argparse error, and exits 2.
proc refuse(message: Str) [io] {
  eprint f"{USAGE}frozen_witnesses.xsh: error: {message}"
  exit 2
}

# Whether argparse would take `argument` as an option string rather than a
# value: it starts with `-`, is not `-` alone, and is not a negative number.
pure option_like(argument: Str) -> Bool {
  argument.starts_with("-") and argument != "-" and ! rx"^-\d+$|^-\d*\.\d+$".matches(argument)
}

# The long option that `argument` names, by its full name or a unique
# prefix, or null.
pure long_option(argument: Str) -> Str? {
  return null unless argument.starts_with("--") and argument.byte_len() > 2
  for option in ["--help", "--prepare-semantic-candidate", "--validate-retained-candidate", "--select"] {
    return option when option.starts_with(argument)
  }

  null
}

# Parses the command line as the Python entry point's argparse parser did.
proc parse_options(argv: List[Str]) [error, io] -> Options {
  var options = Options(views_root: null, prepare: false, accepted: null, candidate: null, select: "all")
  var unrecognized = []
  var positional = []
  var index = 0
  var options_done = false
  while index < argv.len() {
    let argument = argv[index]
    index += 1
    if options_done or ! option_like(argument) {
      positional += [argument]
      continue
    }

    if argument == "--" {
      options_done = true
      continue
    }

    let pieces = argument.split("=", maxsplit: 1)
    let explicit = if pieces.len() == 2 and argument.starts_with("--") { pieces[1] } else { null }
    let option = if argument.starts_with("-h") { "--help" } else { long_option(pieces[0]) }
    if option == null {
      unrecognized += [argument]
    } else if option == "--help" {
      print f"{USAGE}{HELP}"
      exit 0
    } else if option == "--prepare-semantic-candidate" {
      if explicit != null {
        refuse(f"argument --prepare-semantic-candidate: ignored explicit argument {py_repr(explicit) ?? explicit}")
      }

      options.prepare = true
    } else if option == "--select" {
      var choice = explicit ?? ""
      if explicit == null {
        if index >= argv.len() or option_like(argv[index]) {
          refuse("argument --select: expected one argument")
        }

        choice = argv[index]
        index += 1
      }

      if choice not in SELECTIONS {
        let listed = [py_repr(selection) ?? selection for selection in SELECTIONS]
        refuse(f"argument --select: invalid choice: {py_repr(choice) ?? choice} (choose from {listed.join(", ")})")
      }

      options.select = choice
    } else {
      if explicit != null or index + 1 >= argv.len() or option_like(argv[index]) or option_like(argv[index + 1]) {
        refuse("argument --validate-retained-candidate: expected 2 arguments")
      }

      options.accepted = argv[index]
      options.candidate = argv[index + 1]
      index += 2
    }
  }

  if ! positional.is_empty() {
    options.views_root = positional[0]
    unrecognized += positional[1..]
  }

  refuse(f"unrecognized arguments: {unrecognized.join(" ")}") unless unrecognized.is_empty()
  options
}

# Prints a failed check's message and exits 1.
proc fail_with(failure: Error) [io] {
  eprint $failure.message
  exit 1
}

proc main(...argv: List[Str]) [fs, process, env, error, io] {
  let options = parse_options(argv)
  let root = process.script_path()?.resolve()?.parent().parent().parent().parent()
  if options.prepare {
    if options.views_root == null or options.accepted != null or options.select != "all" {
      refuse("--prepare-semantic-candidate requires only the frozen views root")
    }

    let views_root = options.views_root ?? ""
    let result = try {
      let corpus = load_corpus(root)?
      validate_views(views_root, corpus)
      semantic_joint_candidate_rows(views_root, corpus)?
    }
    match result {
      Ok(rows) => io.write_stdout(tsv_text([["site", "reason"], @rows]))
      Err(failure) => fail_with(failure)
    }

    return
  }

  if options.accepted != null {
    refuse("--select cannot be combined with --validate-retained-candidate") when options.select != "all"
    let checked = validate_frozen_candidate(root, options.accepted, options.candidate ?? "", options.views_root)
    if let Err(failure) = checked {
      fail_with(failure)
    }

    return
  }

  refuse("views_root is required") when options.views_root == null
  let views_root = options.views_root ?? ""
  let result = try {
    let corpus = load_corpus(root)?
    validate_views(views_root, corpus)
    witness_rows(views_root, corpus, options.select)?
  }
  match result {
    Ok(rows) => io.write_stdout(tsv_text([WITNESS_HEADER, @rows]))?
    Err(failure) => fail_with(failure)
  }
}
