type Site = {name: Str, kind: Str, calls: Int, inclusive_ns: Int, alloc_bytes: Int}
type Edge = {caller: Int, callee: Int, calls: Int}
type Report = {complete: Bool, sites: List[Site], edges: List[Edge]}
type Profile = {stdout: Bytes, report: Report}

proc collect_profile(ctx: TestContext, root: Path, cwd: Path, script: Path, cache: Union[Str, Path]) -> Result[Profile] {
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let json_path = fp"{root}/profile.json"
  let status = process.run(process.command_argv(
    tool, [tool, "profile", "--quiet", "--json", json_path, script],
    cwd:, stdout:, stderr:, env_clear: true, env: {HOME: root, XSH_PREPARED_CACHE: cache},
  ))?
  assert status.success, stderr.read_text()?
  let report = json.decode(json_path.read_text()?)?.require(Report)?
  Ok({stdout: stdout.read_bytes()?, report})
}

pure site_index(report: Report, name: Str, kind: Str) -> Int {
  for i in range(report.sites.len()) {
    let site = report.sites[i]
    return i when site.name == name and (kind == "" or site.kind == kind)
  }
  -1
}

pure edge_calls(report: Report, caller: Int, callee: Int, calls: Int) -> Bool {
  for edge in report.edges {
    return true when edge.caller == caller and edge.callee == callee and edge.calls == calls
  }
  false
}

pure phases(report: Report, prepare: Int) -> List[Str] {
  collect {
    for edge in report.edges {
      let site = report.sites[edge.callee]
      yield site.name when edge.caller == prepare and site.kind == "prepare-phase"
    }
  }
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
  let cold = collect_profile(ctx, root, fixtures, p"modules.xsh", cache)?.report
  let warm = collect_profile(ctx, root, fixtures, p"modules.xsh", cache)?.report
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

type DenseModuleBytes = {check: Int, lower: Int}
proc dense_module_prepare_bytes(ctx: TestContext, count: Int, body: Str) -> Result[DenseModuleBytes] {
  let root = test.temp_dir(ctx)?
  let globals = [f"let bump_{i} = {i}\n" for i in range(count)].join("")
  let functions = [
    f"## Compute an amount.\nexport proc case_{i}(input: Int) [] -> Int {{\n" +
      "  let items = [input + offset for offset in [0, 1, 2, 3]]\n" + body +
      f"\n  let row = {{value: total + {i}}}\n  row.value\n}}\n"
    for i in range(count)
  ].join("")
  fp"{root}/large.xsh".write("##! Generated compound procedures.\n" + globals + functions)
  let script = fp"{root}/probe.xsh"
  script.write(
    "type Cases = module {\n export proc case_0(input: Int) [] -> Int\n" +
      f" export proc case_{count - 1}(input: Int) [] -> Int\n}}\n" +
      "let cases = module.load(p\"large.xsh\")?.require(Cases)?\nprint (cases.case_0(9))\n" +
      f"print (cases.case_{count - 1}(9))\n",
  )
  let actual = collect_profile(ctx, root, root, script, "off")?
  assert actual.report.complete
  assert actual.stdout as Str == f"42\n{42 + count - 1}\n"
  let check_index = site_index(actual.report, "check", "prepare-phase")
  let lower_index = site_index(actual.report, "lower", "prepare-phase")
  assert check_index >= 0 and lower_index >= 0
  let check = actual.report.sites[check_index]
  let lower = actual.report.sites[lower_index]
  assert check.calls == 1 and check.alloc_bytes > 0
  assert lower.calls == 1 and lower.alloc_bytes > 0
  Ok({check: check.alloc_bytes, lower: lower.alloc_bytes})
}

test test_dense_module_preparation_allocation_traffic_scales_with_declarations { |ctx|
  let bodies = [
    "  let total = items[0] + items[1] + items[2] + items[3]",
    "  var total = 0\n  total = items[0] + items[1] + items[2] + items[3]",
    "  let total = items[0] + items[1] + items[2] + items[3]\n  for item in items { let seen = item + total }",
    "  var total = 0\n  for item in items { total += item }",
  ]
  for body in bodies {
    let small = dense_module_prepare_bytes(ctx, 128, body)?
    let large = dense_module_prepare_bytes(ctx, 512, body)?
    assert large.check < small.check * 6, f"checker allocation bytes: 128={small.check}, 512={large.check}"
    assert large.lower < small.lower * 6, f"lowering allocation bytes: 128={small.lower}, 512={large.lower}"
  }
}
