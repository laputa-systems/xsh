##! Pure policy for import aliases and ordering.
## Source-only import observations used by the import lint.
export type Import = {kind: Str, name: Str?, import_binding: Str?, start: Int, end: Int}

## Half-open source byte range to remove.
export type Deletion = {start: Int, end: Int}
## A redundant-import diagnostic and an optional proposed edit.
export type Finding = {code: Str, severity: Str, message: Str, label: Str, start: Int, end: Int, deletion: Deletion?}

pure blank(byte: Int) -> Bool {
  byte == 32 or byte == 9
}

pure skip_blanks(text: Str, start: Int) -> Int {
  var at = start
  while blank(text.byte_at(at) ?? -1) {
    at += 1
  }
  at
}

# No edits if comments or line breaks are between use/path/as/name.
pure redundant_alias_deletion(source: Str, finding: Import, alias: Str) -> Deletion? {
  let text = source.byte_slice(finding.start, finding.end - finding.start)
  if !text.starts_with("use") {
    return null
  }
  let path_start = skip_blanks(text, 3)
  if path_start == 3 {
    return null
  }
  var path_end = path_start
  while path_end < text.byte_len() and !blank(text.byte_at(path_end) ?? -1) {
    path_end += 1
  }
  let as_start = skip_blanks(text, path_end)
  if !text.byte_slice(as_start).starts_with("as") {
    return null
  }
  let alias_start = skip_blanks(text, as_start + 2)
  let tail = text.byte_slice(alias_start)
  if alias_start == as_start + 2 or !tail.starts_with(alias) or !tail.byte_slice(alias.byte_len()).trim().is_empty() {
    return null
  }
  {start: finding.start + path_end, end: finding.start + alias_start + alias.byte_len()}
}

## Apply the alias rule to observations from an existing parser snapshot.
export pure alias_findings(source: Str, imports: List[Import]) -> List[Finding] {
  var out: List[Finding] = []
  for finding in imports {
    continue when finding.kind != "use"
    if let alias = finding.name {
      if finding.import_binding == alias {
        out += [{
          code: "lint.redundant-use-alias",
          severity: "warning",
          message: f"`as {alias}` repeats the name this `use` already binds",
          label: "the last path segment is the binding",
          start: finding.start,
          end: finding.end,
          deletion: redundant_alias_deletion(source, finding, alias),
        }]
      }
    }
  }
  out
}


## Find aliases that restate the default import binding.
export pure redundant_use_aliases(source: Str) -> List[Finding] {
  alias_findings(source, syntax.inspect(source, false).findings)
}

## Canonical sort key from a parsed import.
export type ImportKey = {path: Str, alias: Str?}
## An import-order recommendation and optional replacement.
export type SortAdvice = {manual: Bool, replacement: Str}

pure byte_order_before(a: Str, b: Str) -> Bool {
  var offset = 0
  while offset < a.byte_len() and offset < b.byte_len() {
    let left = a.byte_at(offset) ?? -1
    let right = b.byte_at(offset) ?? -1
    if left != right {
      return left < right
    }
    offset += 1
  }
  a.byte_len() < b.byte_len()
}

pure import_before(a: ImportKey, b: ImportKey) -> Bool {
  if a.path != b.path {
    return byte_order_before(a.path, b.path)
  }
  if let left = a.alias {
    if let right = b.alias {
      return byte_order_before(left, right)
    }
    return false
  }
  b.alias != null
}

## Recommend ordering by module path, then alias; comments require a manual edit.
export pure import_order(source: Str, imports: List[ImportKey]) -> SortAdvice? {
  var ordered = imports
  var at = 1
  var changed = false
  while at < ordered.len() {
    let next = ordered[at]
    var insert_at = at
    while insert_at > 0 and import_before(next, ordered[insert_at - 1]) {
      ordered[insert_at] = ordered[insert_at - 1]
      insert_at -= 1
    }
    if insert_at != at {
      ordered[insert_at] = next
      changed = true
    }
    at += 1
  }
  if !changed {
    return null
  }
  if "#" in source {
    return {manual: true, replacement: ""}
  }
  var lines: List[Str] = []
  for row in ordered {
    if let alias = row.alias {
      lines += [f"use {row.path} as {alias}"]
    } else {
      lines += [f"use {row.path}"]
    }
  }
  {manual: false, replacement: lines.join("\n") + "\n"}
}
