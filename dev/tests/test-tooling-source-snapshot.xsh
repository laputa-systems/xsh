use tooling.lint_imports
use tooling.source_snapshot as snapshots

test typed_alias_report {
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
  if let edit = finding.deletion {
    assert source.byte_slice(edit.start, edit.end - edit.start) == " as disk"
  } else {
    assert false, "expected an alias deletion"
  }
}

test malformed_has_no_findings {
  let inspected = snapshots.inspect("pure missing(")
  assert inspected.findings.is_empty()
  assert !inspected.diagnostics.is_empty()
  assert inspected.diagnostics[0].start != null
}

test import_order_keeps_comments_manual {
  let imports: List[lint_imports.ImportKey] = [{path: "z", alias: null}, {path: "a", alias: "one"}, {path: "a", alias: null}]
  if let fixed = lint_imports.import_order("use z\nuse a as one\nuse a", imports) {
    assert !fixed.manual
    assert fixed.replacement == "use a\nuse a as one\nuse z\n"
  } else {
    assert false, "expected an import replacement"
  }
  if let manual = lint_imports.import_order("use z # retain this\nuse a as one\nuse a", imports) {
    assert manual.manual
    assert manual.replacement == ""
  } else {
    assert false, "expected a manual suggestion"
  }
  let sorted: List[lint_imports.ImportKey] = [{path: "a", alias: null}, {path: "z", alias: null}]
  assert lint_imports.import_order("use a\nuse z", sorted) == null
}


test source_queries_keep_snapshot_ranges {
  let source = "pure measured() -> Int { (42) }"
  let inspected = snapshots.inspect(source, include_groups: true)
  assert inspected.diagnostics.is_empty()
  let declarations = snapshots.of_kind(inspected, "pure")
  assert declarations.len() == 1
  assert declarations[0].name == "measured"
  let inner = snapshots.enclosing(inspected, 27)
  assert inner.len() == 3
  let contents = snapshots.contained(inspected, declarations[0].start, declarations[0].end)
  assert contents.len() == 4
}
