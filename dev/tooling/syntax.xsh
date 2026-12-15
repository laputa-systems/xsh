## Typed source observations. Offsets are half-open UTF-8 byte ranges on
## the exact source snapshot read by the parser.
export type Finding = {kind: Str, name: Str?, start: UInt, end: UInt}

## Read just the root declarations; imports are not followed.
export proc declarations(xsht: Path, source: Path) [process, error] -> Result[List[Finding], Error] {
  let observed = run.text $xsht ast --format json $source?
  json.decode(observed)?.require(List[Finding])
}

## Read enclosing source groups and declarations, from narrowest to widest.
export proc enclosing(xsht: Path, source: Path, offset: UInt) [process, error] -> Result[List[Finding], Error] {
  let byte_offset = f"{offset}"
  let observed = run.text $xsht ast --format json --at $byte_offset $source?
  json.decode(observed)?.require(List[Finding])
}

## Filter already observed findings without rerunning the parser.
export pure of_kind(findings: List[Finding], kind: Str) -> List[Finding] {
  var selected: List[Finding] = []
  for finding in findings {
    if finding.kind == kind {
      selected += [finding]
    }
  }
  selected
}
