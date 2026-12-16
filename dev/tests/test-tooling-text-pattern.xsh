use tooling.lint_text_pattern

test typed_text_pattern_order_and_unicode_ranges {
  let source = "let parts = line.split(\"=\")\nparts[0] + parts[1]\nif line.starts_with(\"é\") { line.byte_slice(2, 1) }"
  let rows: List[lint_text_pattern.Statement] = [{start: 0,end: 27,tokens: [{tag: "Ident",start: 0,end: 3},{tag: "Ident",start: 4,end: 9},{tag: "Eq",start: 10,end: 11},{tag: "Ident",start: 12,end: 16},{tag: "Dot",start: 16,end: 17},{tag: "Ident",start: 17,end: 22},{tag: "LParen",start: 22,end: 23},{tag: "String",start: 23,end: 26},{tag: "RParen",start: 26,end: 27}],split: {name: "parts",separator: [{tag: "String",start: 23,end: 26}]}},{start: 28,end: 47,tokens: [{tag: "Ident",start: 28,end: 33},{tag: "LBracket",start: 33,end: 34},{tag: "Int",start: 34,end: 35},{tag: "RBracket",start: 35,end: 36},{tag: "Plus",start: 37,end: 38},{tag: "Ident",start: 39,end: 44},{tag: "LBracket",start: 44,end: 45},{tag: "Int",start: 45,end: 46},{tag: "RBracket",start: 46,end: 47}],split: null},{start: 48,end: 99,tokens: [{tag: "Ident",start: 48,end: 50},{tag: "Ident",start: 51,end: 55},{tag: "Dot",start: 55,end: 56},{tag: "Ident",start: 56,end: 67},{tag: "LParen",start: 67,end: 68},{tag: "String",start: 68,end: 72},{tag: "RParen",start: 72,end: 73},{tag: "LBrace",start: 74,end: 75},{tag: "Ident",start: 76,end: 80},{tag: "Dot",start: 80,end: 81},{tag: "Ident",start: 81,end: 91},{tag: "LParen",start: 91,end: 92},{tag: "Int",start: 92,end: 93},{tag: "Comma",start: 93,end: 94},{tag: "Int",start: 95,end: 96},{tag: "RParen",start: 96,end: 97},{tag: "RBrace",start: 98,end: 99}],split: null}]
  let findings = lint_text_pattern.positional_text(source, rows, true, true)
  let split_only = lint_text_pattern.positional_text(source, rows, true, false)
  let prefix_only = lint_text_pattern.positional_text(source, rows, false, true)
  assert split_only.len() == 1 and split_only[0].detail == findings[0].detail
  assert prefix_only.len() == 1 and prefix_only[0].detail == findings[1].detail
  assert lint_text_pattern.positional_text(source, rows, false, false).is_empty()
  assert findings.len() == 2
  assert findings[0].split and !findings[1].split
  assert findings[0].detail == "`parts[N]` is read below; consider `if let f\"{a}={b}\" = ...`"
  assert findings[1].detail == "`line.byte_slice(2, ...)` follows; consider `if let f\"é{rest}\" = line`"
  assert findings[1].start == 51
  assert findings[1].end == 73
}
