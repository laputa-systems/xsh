type Site = {name: Str, kind: Str, calls: Int, inclusive_ns: Int, alloc_bytes: Int}
type Edge = {caller: Int, callee: Int, calls: Int}
type Report = {complete: Bool, sites: List[Site], edges: List[Edge]}
type Profile = {stdout: Bytes, report: Report}

proc collect_profile(ctx: TestContext, root: Path, cwd: Path, script: Path, cache: Str) -> Result[Profile] {
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let json_path = fp"{root}/profile.json"
  let status = process.run(process.command_argv(
    tool, [tool, "profile", "--quiet", "--json", json_path, script],
    cwd:, stdout:, stderr:, env_clear: true, env: {HOME: root.display(), XSH_PREPARED_CACHE: cache},
  ))?
  assert status.success, stderr.read_text()?
  let report = json.decode(json_path.read_text()?)?.require(Report)?
  Ok({stdout: stdout.read_bytes()?, report})
}

pure site_index(report: Report, name: Str, kind: Str) -> Int {
  for i in range(report.sites.len()) {
    let site = report.sites[i]
    if site.name == name and (kind == "" or site.kind == kind) { return i }
  }
  -1
}

pure edge_calls(report: Report, caller: Int, callee: Int, calls: Int) -> Bool {
  for edge in report.edges {
    if edge.caller == caller and edge.callee == callee and edge.calls == calls { return true }
  }
  false
}

pure phases(report: Report, prepare: Int) -> List[Str] {
  var found: List[Str] = []
  for edge in report.edges {
    let site = report.sites[edge.callee]
    if edge.caller == prepare and site.kind == "prepare-phase" {
      found += [site.name]
    }
  }
  found
}

test test_profile_reports_native_operations_at_the_dispatch_site { |ctx|
  let root = test.temp_dir(ctx)?
  let script = fp"{root}/names.xsh"
  script.write(r"""let payload = "mango"
print payload.replace("ma", with: "ta")
print json.encode(payload)?
""")
  let actual = collect_profile(ctx, root, root, script, "off")?
  assert actual.stdout == b"tango\n\"mango\"\n"
  for pair in [{name: "replace", kind: "method"}, {name: "json.encode", kind: "module"}] {
    let i = site_index(actual.report, pair.name, "")
    assert i >= 0, pair.name
    assert actual.report.sites[i].kind == pair.kind
    assert actual.report.sites[i].calls == 1
  }
}

test test_profile_resolves_project_modules_used_by_the_script { |ctx|
  let root = test.temp_dir(ctx)?
  fp"{root}/lib".mkdir()
  fp"{root}/xsht-config.ini".write("module_path = lib\n")
  let exported = f"profile_answer_{process.current_pid()?}"
  fp"{root}/lib/choice.xsh".write("##! Project values.\n## Returns the configured answer.\nexport pure " + exported + "() -> Int { 42 }\n")
  let script = fp"{root}/probe.xsh"
  script.write(f"use choice\nprint choice.{exported}()\n")
  let actual = collect_profile(ctx, root, root, script, "off")?
  assert actual.stdout == b"42\n"
  assert actual.report.complete
  let i = site_index(actual.report, exported, "")
  assert i >= 0, exported
  assert actual.report.sites[i].calls == 1
}

test test_profile_dynamic_module_reports_load_prepare_and_init_edges { |ctx|
  let root = test.temp_dir(ctx)?
  let fixtures = p"crates/xsht/tests/fixtures/profile".resolve()?
  let cases = [
    {script: p"modules.xsh", paths: ["one.xsh", "two.xsh", "three.xsh"], calls: 1},
    {script: p"modules-repeated.xsh", paths: ["one.xsh"], calls: 3},
  ]
  for fixture in cases {
    let report = collect_profile(ctx, root, fixtures, fixture.script, "off")?.report
    assert report.complete
    assert site_index(report, "answer", "pure") >= 0
    for name in fixture.paths {
      let load = site_index(report, name, "module")
      let prepare = site_index(report, name, "module-prepare")
      let init = site_index(report, name, "module-init")
      assert load >= 0 and prepare >= 0 and init >= 0, name
      assert report.sites[load].calls == fixture.calls, name
      assert report.sites[prepare].calls == 1 and report.sites[init].calls == 1, name
      assert report.sites[prepare].inclusive_ns > 0 and report.sites[prepare].alloc_bytes > 0, name
      assert edge_calls(report, load, prepare, 1) and edge_calls(report, load, init, 1), name
      var found_calculate = false
      for edge in report.edges {
        if edge.caller == init and report.sites[edge.callee].name == "calculate" and edge.calls == 1 {
          found_calculate = true
        }
      }
      assert found_calculate, name
      for phase in ["parse", "check", "lower"] {
        var found_phase = false
        for edge in report.edges {
          let site = report.sites[edge.callee]
          if edge.caller == prepare and site.kind == "prepare-phase" and site.name == phase {
            assert site.calls == 1, phase
            found_phase = true
          }
        }
        assert found_phase, phase
      }
    }
    var prepares = 0
    var inits = 0
    for site in report.sites {
      if site.kind == "module-prepare" { prepares += site.calls }
      if site.kind == "module-init" { inits += site.calls }
    }
    assert prepares == fixture.paths.len() and inits == fixture.paths.len()
  }
}

test test_profile_warm_dynamic_module_omits_check_phase { |ctx|
  let root = test.temp_dir(ctx)?
  let cache = fp"{root}/cache"
  cache.mkdir()
  cache.chmod(0o700)
  let fixtures = p"crates/xsht/tests/fixtures/profile".resolve()?
  let cold = collect_profile(ctx, root, fixtures, p"modules.xsh", cache.display())?.report
  let warm = collect_profile(ctx, root, fixtures, p"modules.xsh", cache.display())?.report
  assert cold.complete and warm.complete
  for name in ["one.xsh", "two.xsh", "three.xsh"] {
    let before = site_index(cold, name, "module-prepare")
    let after = site_index(warm, name, "module-prepare")
    let cold_init = site_index(cold, name, "module-init")
    let warm_init = site_index(warm, name, "module-init")
    assert before >= 0 and after >= 0 and cold_init >= 0 and warm_init >= 0, name
    assert cold.sites[before].calls == 1 and warm.sites[after].calls == 1, name
    assert cold.sites[cold_init].calls == 1 and warm.sites[warm_init].calls == 1, name
    let cold_phases = phases(cold, before)
    let warm_phases = phases(warm, after)
    assert cold_phases.len() == 3 and "check" in cold_phases and "lower" in cold_phases and "parse" in cold_phases, name
    assert warm_phases.len() == 2 and "lower" in warm_phases and "parse" in warm_phases, name
  }
}
