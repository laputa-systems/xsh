##! The sites of the frozen typing cohort and how they are classified.
##!
##! The port of the `inventory` generator of `typing/cohort.py`, which
##! `cohort.xsh` and `validate.xsh` share. `inventory` reads the committed
##! inventory table next to this module and each site's source file below the
##! original views, and classifies every site: a schema or an exported interface
##! is never erased, a few parameters and locals supply a runtime validation
##! target, and the rest are eligible private annotations.

use performance.corpus.tsv

## The number of sites the committed inventory holds.
export const SITE_COUNT = 9194
# Parameters that supply the target of an implicit `require()`.
const VALIDATION_PARAMETERS = [
  "pure encode_typed_report_json parameter report",
  "pure render_typed_text parameter report",
  "pure compare_cpu_id_sets parameter candidate",
  "pure ip_address_scope parameter value",
  "pure ip_rule_hex parameter value",
  "pure ip_route_flags parameter names",
  "pure parse_major_minor_reference parameter value",
]
const ONLY_DIGITS = rx"^[0-9]+$"

## The two source projects of the cohort.
export enum Project: Str { Xsh = "xsh", Laputa = "laputa" }

## What may happen to a site: untouched, required by the program, or eligible
## for erasure as a local annotation or a private signature.
export enum Category: Str {
  Schema = "schema",
  Interface = "interface",
  Required = "required",
  EntryEffect = "entry-effect",
  EligibleLocal = "eligible-local",
  EligibleInternal = "eligible-internal",
}

## What kind of declaration part a site annotates.
export enum SiteKind: Str {
  SchemaDeclaration = "schema-declaration",
  ParameterType = "parameter-type",
  ReturnType = "return-type",
  LocalType = "local-type",
  EffectList = "effect-list",
  ModuleContract = "module-contract",
}

## The project's directory name in a view and its name in the tables.
export pure project_name(project: Project) -> Str {
  match project {
    Xsh => "xsh"
    Laputa => "laputa"
  }
}

## The category's name in the tables.
export pure category_name(category: Category) -> Str {
  match category {
    Schema => "schema"
    Interface => "interface"
    Required => "required"
    EntryEffect => "entry-effect"
    EligibleLocal => "eligible-local"
    EligibleInternal => "eligible-internal"
  }
}

## The kind's name in the tables.
export pure kind_name(kind: SiteKind) -> Str {
  match kind {
    SchemaDeclaration => "schema-declaration"
    ParameterType => "parameter-type"
    ReturnType => "return-type"
    LocalType => "local-type"
    EffectList => "effect-list"
    ModuleContract => "module-contract"
  }
}

## A half-open byte range of a source file.
export type Span = {start: Int, end: Int}

## One classified site. `line` and `owner` are the inventory's own text.
export type CohortSite = {
  index: Int,
  project: Project,
  path: Str,
  kind: SiteKind,
  line: Str,
  annotation: Span,
  owner: Str,
  edit: Span?,
  category: Category,
  reason: Str,
}

# Parses a `start..end` byte span.
pure span(text: Str) -> Result[Span, Error] {
  let pieces = text.split("..")
  guard pieces.len() == 2 else { return Err(TableError.Malformed(f"invalid span {text}")) }
  Span(start: pieces[0] as Int, end: pieces[1] as Int)
}

error TableError = Malformed

## The bytes that remain of `source` after erasing `start..end`, as Python's
## `source[:start] + source[end:]`.
export pure erase(source: Bytes, start: Int, end: Int) -> Bytes {
  bytes.concat([source[..start], source[end..]])
}

## The site numbers listed in the first column of a retained table, ignoring
## rows whose first field is not a number.
export proc retained_sites(table: Path) [fs, error] -> Result[Map[Bool], Error] {
  var retained: Map[Bool] = {}
  for row in tsv.rows(table.read_text()?)? {
    retained[f"{row[0] as Int}"] = true when !row.is_empty() and ONLY_DIGITS.matches(row[0])
  }
  retained
}

## Whether a site number is in a retained table.
export pure is_retained(retained: Map[Bool], index: Int) -> Bool {
  f"{index}" in retained
}

# The category of a site and why, from the inventory fields that decide it.
type Classification = {category: Category, reason: Str}

pure classify(row: List[Str], kind: SiteKind, owner_source: Str) -> Classification {
  let class = row[4]
  let owner = row[10]
  if class == "domain-wire-schema" {
    Classification(Schema, "schema definition; no field or declaration erasure")
  } else if class == "exported-interface" {
    Classification(Interface, "unchanged exported signature, schema interface or module contract")
  } else if owner == "proc main parameter argv" or owner == "proc main parameter raw" {
    Classification(Required, "entry argument binding selects byte or text decoding")
  } else if owner == "proc main effects" {
    Classification(EntryEffect, "retain explicit entry effect upper bound; not private helper inference")
  } else if owner in VALIDATION_PARAMETERS {
    Classification(Required, "parameter supplies implicit require() runtime validation target")
  } else if owner == "proc grammar_reference return" {
    Classification(Required, "return supplies implicit require() runtime validation target")
  } else if kind == .LocalType and ".require()" in owner_source and owner != "let rules" and owner != "let mounts" {
    Classification(Required, "local supplies implicit require() runtime validation target")
  } else {
    let category: Category = if kind == .LocalType { EligibleLocal } else { EligibleInternal }
    Classification(category:, reason: "private implementation annotation; schema references remain eligible")
  }
}

## Reads the committed inventory in `repo` and classifies its sites against
## the sources below `originals`, in inventory order. Fails when the
## inventory does not hold `SITE_COUNT` sites or a span lies outside its file.
export proc inventory(repo: Path, originals: Path) [fs, error] -> Result[List[CohortSite], Error] {
  let table = tsv.rows(fp"{repo}/dev/performance/corpus/typing/typing-cohort-inventory.tsv".read_text()?)?
  let rows = [row for row in table if !row.is_empty() and row[0] == "site" and row.len() > 1 and ONLY_DIGITS.matches(row[1])]
  guard rows.len() == SITE_COUNT else { return Err(TableError.Malformed(f"the inventory holds {rows.len()} sites, expected {SITE_COUNT}")) }
  var sources: Map[Bytes] = {}
  let sites: List[CohortSite] = collect {
    for index in range(rows.len()) {
      let row = rows[index]
      guard row.len() > 10 else { return Err(TableError.Malformed(f"inventory row {index} has {row.len()} fields")) }
      let project: Project = if "typing-cohort-laputa/" in row[2] { Laputa } else { Xsh }
      let marker = f"typing-cohort-{project_name(project)}/"
      let pieces = row[2].split(marker)
      guard pieces.len() > 1 else { return Err(TableError.Malformed(f"inventory row {index} path has no {marker}")) }
      let relative = pieces[1]
      let path = fp"{originals}/{project_name(project)}/{relative}"
      if path.display() not in sources {
        sources[path.display()] = path.read_bytes()?
      }
      let source = sources[path.display()]
      let annotation = span(row[5])?
      guard 0 <= annotation.start and annotation.start < annotation.end and annotation.end <= source.len() else {
        return Err(TableError.Malformed(f"inventory row {index} span {row[5]} is outside {path}"))
      }
      let kind: SiteKind = row[3].require()?
      let owner_span = span(row[6])?
      let owner_source = source[owner_span.start..owner_span.end] as Str
      let classified = classify(row, kind, owner_source)
      yield CohortSite(
        index:,
        project:,
        path: relative,
        kind:,
        line: row[8],
        annotation:,
        owner: row[10],
        edit: if row[7] == "-" { null } else { span(row[7])? },
        ...classified,
      )
    }
  }
  sites
}
