##! Typed parser data and read-only source queries for tooling.
## Offsets are half-open UTF-8 byte ranges on the exact source supplied to
## the parser. No temporary file, subprocess, or serialization is involved.
export type Finding = {kind: Str, name: Str?, import_binding: Str?, start: Int, end: Int}
## A parser diagnostic with snapshot-relative spans when available.
export type ParserDiagnostic = {severity: Str, code: Str?, message: Str, start: Int?, end: Int?}
## One immutable parser result without references into Rust arenas.
export type Snapshot = {findings: List[Finding], diagnostics: List[ParserDiagnostic]}

## Parse the supplied source without following imports.
export pure inspect(source: Str, include_groups = false) -> Snapshot {
  syntax.inspect(source, include_groups)
}

## Select findings by their source kind.
export pure of_kind(snapshot: Snapshot, kind: Str) -> List[Finding] {
  [finding for finding in snapshot.findings if finding.kind == kind]
}

## Return findings whose ranges enclose the UTF-8 byte offset.
export pure enclosing(snapshot: Snapshot, offset: Int) -> List[Finding] {
  [finding for finding in snapshot.findings if finding.start <= offset and offset < finding.end]
}

## Return findings contained inside the selected source span.
export pure contained(snapshot: Snapshot, start: Int, end: Int) -> List[Finding] {
  [finding for finding in snapshot.findings if start <= finding.start and finding.end <= end]
}
