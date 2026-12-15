export type Import = {kind: Str, name: Str?, import_binding: Str?, start: Int, end: Int}

export type Deletion = {start: Int, end: Int}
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


export pure redundant_use_aliases(source: Str) -> List[Finding] {
  alias_findings(source, syntax.inspect(source, false).findings)
}
