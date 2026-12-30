##! Tests for `dev/xnet_closure.xsh`: the xnet reachable-closure manifest
##! check, its runtime-surface validation and its repository drift checks.

use xnet_closure

const MAIN_SOURCE = "use bytes\n\nexport pure answer() -> Int { 1 }\n"
const LIB_SOURCE = "export pure lib() -> Int { 2 }\n"
const EXTRA_SOURCE = "export pure extra() -> Int { 3 }\n"

const SURFACE_TEXT = """{"schema_version":1,"modules":[{"name":"bytes","functions":[{"name":"concat","overloads":1}]},{"name":"path","functions":[{"name":"absolute","overloads":1}]}],"method_receivers":[{"name":"Path methods","methods":[{"name":"chmod","overloads":1}]},{"name":"TcpConnection","methods":[{"name":"send","overloads":1},{"name":"constructor -> module.net.connect","overloads":1}]}]}"""

pure fixture_surface() -> Result[xnet_closure.Surface, Error] {
  xnet_closure.parse_surface(SURFACE_TEXT)
}

pure row_total(rows: List[xnet_closure.ModuleRow]) -> xnet_closure.Totals {
  var lines = 0
  var bytes = 0
  for row in rows {
    lines += row.lines
    bytes += row.bytes
  }
  xnet_closure.Totals(modules: rows.len(), lines:, bytes:)
}

pure manifest_model(main: Str, lib: Str, extra: Str) -> xnet_closure.Manifest {
  let reachable = [
    xnet_closure.ModuleRow(path: "src/lib.xsh", lines: xnet_closure.count_lines(lib), bytes: lib.byte_len()),
    xnet_closure.ModuleRow(path: "src/main.xsh", lines: xnet_closure.count_lines(main), bytes: main.byte_len()),
  ]
  let unreachable = [
    xnet_closure.ModuleRow(path: "src/extra.xsh", lines: xnet_closure.count_lines(extra), bytes: extra.byte_len()),
  ]
  let reachable_totals = row_total(reachable)
  let unreachable_totals = row_total(unreachable)
  xnet_closure.Manifest(
    schema_version: 1,
    generator: "dev/n6/native-compile/closure.xsh",
    entrypoints: ["src/main.xsh"],
    pending_entrypoints: [],
    reachable_modules: reachable,
    unreachable_modules: unreachable,
    xsh_modules: [xnet_closure.Capability(name: "bytes", symbols: ["bytes.concat"], used_by: ["src/main.xsh"])],
    xsh_method_calls: [xnet_closure.MethodCall("send", ["src/main.xsh"])],
    totals: xnet_closure.ManifestTotals(
      reachable: reachable_totals,
      unreachable: unreachable_totals,
      all: xnet_closure.Totals(
        modules: reachable_totals.modules + unreachable_totals.modules,
        lines: reachable_totals.lines + unreachable_totals.lines,
        bytes: reachable_totals.bytes + unreachable_totals.bytes,
      ),
    ),
  )
}

pure valid_manifest() -> xnet_closure.Manifest {
  manifest_model(MAIN_SOURCE, LIB_SOURCE, EXTRA_SOURCE)
}

pure drifted(drifts: List[Str], needle: Str) -> Bool {
  drifts |> any { .find(needle) != null }
}

proc manifest_tree(ctx: TestContext, name: Str, main: Str, lib: Str, extra: Str) [fs, error] -> Result[Path, Error] {
  let root = test.temp_dir(ctx, name:)?
  fp"{root}/src".mkdir()
  fp"{root}/src/main.xsh".write(main)
  fp"{root}/src/lib.xsh".write(lib)
  fp"{root}/src/extra.xsh".write(extra)
  root
}

test a_matching_manifest_has_no_drift_or_notes {
  let checked = xnet_closure.validate(valid_manifest(), fixture_surface()?)?
  assert checked.drifts == [], checked.drifts.join("; ")
  assert checked.notes == [], checked.notes.join("; ")
  guard let info = checked.info else { fail "a valid manifest needs summary counts" }
  assert info.reachable_modules == 2
  assert info.unreachable_modules == 1
  assert info.reachable_bytes == LIB_SOURCE.byte_len() + MAIN_SOURCE.byte_len()
  assert info.xsh_symbols == 1
  assert info.xsh_method_calls == 1
}

test bad_schema_version_is_drift {
  let manifest = {...valid_manifest(), schema_version: 2}
  let checked = xnet_closure.validate(manifest, fixture_surface()?)?
  assert drifted(checked.drifts, "schema_version: expected 1, found 2"), checked.drifts.join("; ")
}

test totals_must_match_the_module_lists {
  let base = valid_manifest()
  let reachable = xnet_closure.Totals(
    modules: base.totals.reachable.modules,
    lines: base.totals.reachable.lines,
    bytes: base.totals.reachable.bytes + 1,
  )
  let totals = xnet_closure.ManifestTotals(reachable:, unreachable: base.totals.unreachable, all: base.totals.all)
  let manifest = {...base, totals: totals}
  let checked = xnet_closure.validate(manifest, fixture_surface()?)?
  assert drifted(checked.drifts, "totals.reachable.bytes"), checked.drifts.join("; ")
}

test duplicate_module_paths_are_drift {
  let base = valid_manifest()
  let manifest = {...base, reachable_modules: [@base.reachable_modules, base.reachable_modules[0]]}
  let checked = xnet_closure.validate(manifest, fixture_surface()?)?
  assert drifted(checked.drifts, "reachable_modules.path: duplicate entry src/lib.xsh"), checked.drifts.join("; ")
}

test unsorted_module_lists_are_drift {
  let base = valid_manifest()
  let manifest = {...base, reachable_modules: [base.reachable_modules[1], base.reachable_modules[0]]}
  let checked = xnet_closure.validate(manifest, fixture_surface()?)?
  assert drifted(checked.drifts, "reachable_modules: entries are not sorted"), checked.drifts.join("; ")
}

test unknown_runtime_module_is_drift {
  let base = valid_manifest()
  let module = {...base.xsh_modules[0], name: "not_a_module"}
  let manifest = {...base, xsh_modules: [module]}
  let checked = xnet_closure.validate(manifest, fixture_surface()?)?
  assert drifted(checked.drifts, "xsh_modules: unknown runtime module not_a_module"), checked.drifts.join("; ")
}

test unknown_runtime_symbol_is_drift {
  let base = valid_manifest()
  let module = {...base.xsh_modules[0], symbols: ["bytes.nope"]}
  let manifest = {...base, xsh_modules: [module]}
  let checked = xnet_closure.validate(manifest, fixture_surface()?)?
  assert drifted(checked.drifts, "unknown XSH runtime symbol bytes.nope"), checked.drifts.join("; ")
}

test unknown_method_call_is_drift {
  let base = valid_manifest()
  let call = {...base.xsh_method_calls[0], name: "not_a_method"}
  let manifest = {...base, xsh_method_calls: [call]}
  let checked = xnet_closure.validate(manifest, fixture_surface()?)?
  assert drifted(checked.drifts, "unknown XSH runtime method not_a_method"), checked.drifts.join("; ")
}

test a_method_member_outside_the_module_namespace_is_noted_not_failed {
  let base = valid_manifest()
  let module = xnet_closure.Capability(name: "path", symbols: ["path.chmod"], used_by: ["src/main.xsh"])
  let manifest = {...base, xsh_modules: [module]}
  let checked = xnet_closure.validate(manifest, fixture_surface()?)?
  assert checked.drifts == [], checked.drifts.join("; ")
  assert checked.notes.len() == 1, checked.notes.join("; ")
  assert "path.chmod is not a path function" in checked.notes[0], checked.notes[0]
}

test repository_files_must_match_their_rows_and_imports { |ctx|
  let manifest = valid_manifest()
  let surface = fixture_surface()?
  let checked = xnet_closure.validate(manifest, surface)?
  let root = manifest_tree(ctx, "closure-files", MAIN_SOURCE, LIB_SOURCE, EXTRA_SOURCE)?
  let files = xnet_closure.validate_files(root, manifest, surface, checked)?
  assert files.drifts == [], files.drifts.join("; ")
  assert files.info?.files_checked == 3

  fp"{root}/src/lib.xsh".write(LIB_SOURCE + "x")
  let changed = xnet_closure.validate_files(root, manifest, surface, files)?
  assert drifted(changed.drifts, "reachable_modules: src/lib.xsh bytes: manifest"), changed.drifts.join("; ")

  fp"{root}/src/extra.xsh".remove()
  let missing = xnet_closure.validate_files(root, manifest, surface, changed)?
  assert drifted(missing.drifts, "unreachable_modules: missing file src/extra.xsh"), missing.drifts.join("; ")
}

test repository_imports_must_name_reachable_or_listed_modules { |ctx|
  let main = "use other\n\nexport pure answer() -> Int { 1 }\n"
  let manifest = manifest_model(main, LIB_SOURCE, EXTRA_SOURCE)
  let surface = fixture_surface()?
  let checked = xnet_closure.validate(manifest, surface)?
  let root = manifest_tree(ctx, "closure-imports", main, LIB_SOURCE, EXTRA_SOURCE)?
  let files = xnet_closure.validate_files(root, manifest, surface, checked)?
  assert drifted(files.drifts, "imports: src/main.xsh uses unknown module other"), files.drifts.join("; ")
}

test pending_entrypoints_must_not_exist_under_the_repository { |ctx|
  let base = valid_manifest()
  let manifest = {...base, pending_entrypoints: ["src/pending.xsh"]}
  let surface = fixture_surface()?
  let checked = xnet_closure.validate(manifest, surface)?
  let root = manifest_tree(ctx, "closure-pending", MAIN_SOURCE, LIB_SOURCE, EXTRA_SOURCE)?
  fp"{root}/src/pending.xsh".write("export pure pending() -> Int { 0 }\n")
  let files = xnet_closure.validate_files(root, manifest, surface, checked)?
  assert drifted(files.drifts, "pending_entrypoints: src/pending.xsh exists"), files.drifts.join("; ")
}

test the_live_runtime_surface_parses_from_xsht_api_summary { |ctx|
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let result = run.capture --text $xsht api summary --format jsonl
  assert result.status.exited_with(0), result.stderr
  let parsed = xnet_closure.parse_surface(result.stdout)?
  guard let bytes = parsed.modules.get("bytes") else { fail "bytes must be a standard module" }
  assert "concat" in bytes
  assert parsed.receivers >= 20
  assert parsed.methods_count >= 100
}

test cli_prints_a_summary_and_exits_one_on_drift { |ctx|
  let script = fp"{ctx.file.parent().parent()}/xnet_closure.xsh"
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let manifest = valid_manifest()
  let root = manifest_tree(ctx, "closure-cli", MAIN_SOURCE, LIB_SOURCE, EXTRA_SOURCE)?
  let manifest_path = fp"{root}/closure.json"
  manifest_path.write(json.encode(manifest, pretty: true)? + "\n")

  let ok = run.capture --text $ctx.xsh_bin $script -- --manifest $manifest_path --repo $root --xsht $xsht
  assert ok.status.exited_with(0), ok.stderr
  assert ok.stderr == "", ok.stderr
  assert ok.stdout.starts_with("xnet-closure ok "), ok.stdout
  assert "reachable_modules=2 reachable_lines=" in ok.stdout, ok.stdout
  assert "xsh_modules: bytes=1" in ok.stdout, ok.stdout
  assert "entrypoints: src/main.xsh" in ok.stdout, ok.stdout
  assert "files_checked=3" in ok.stdout, ok.stdout

  manifest_path.write(json.encode({...manifest, schema_version: 2})? + "\n")
  let bad = run.capture --text $ctx.xsh_bin $script -- --manifest $manifest_path --xsht $xsht
  assert bad.status.exited_with(1), bad.stdout
  assert bad.stdout == "", bad.stdout
  assert "drift: schema_version: expected 1, found 2" in bad.stderr, bad.stderr
  assert "xnet-closure: 1 drift items" in bad.stderr, bad.stderr
}
