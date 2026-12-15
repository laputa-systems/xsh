use source_snapshot as snapshots
use lint_imports

test typed_alias_report { |ctx|
  let source = "# café\nuse checks.disk as disk\nuse a.b as other\n"
  let inspected = snapshots.inspect(source)
  assert inspected.diagnostics.is_empty()
  let findings = lint_imports.redundant_use_aliases(source)
  assert findings.len() == 1
  let finding = findings[0]
  assert finding.code == "lint.redundant-use-alias"
  assert finding.severity == "warning"
  assert finding.start == 8
  assert source.byte_slice(finding.start, finding.end - finding.start) == "use checks.disk as disk"
  let edit = finding.deletion?
  assert source.byte_slice(edit.start, edit.end - edit.start) == " as disk"
}

test malformed_has_no_findings { |ctx|
  let inspected = snapshots.inspect("pure missing(")
  assert inspected.findings.is_empty()
  assert !inspected.diagnostics.is_empty()
}

test import_order_keeps_comments_manual { |ctx|
  let imports: List[lint_imports.ImportKey] = [{path: "z", alias: null}, {path: "a", alias: "one"}, {path: "a", alias: null}]
  let fixed = lint_imports.import_order("use z\nuse a as one\nuse a", imports)?
  assert !fixed.manual
  assert fixed.replacement == "use a\nuse a as one\nuse z\n"
  let manual = lint_imports.import_order("use z # retain this\nuse a as one\nuse a", imports)?
  assert manual.manual
  assert manual.replacement == ""
  let sorted: List[lint_imports.ImportKey] = [{path: "a", alias: null}, {path: "z", alias: null}]
  assert lint_imports.import_order("use a\nuse z", sorted) == null
}
