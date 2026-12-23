const get_pattern_read = r"""    if let Ok(previous) = out.get(f"{i - 1}") {
      if i == 0 or previous[0] != "a" { return -1 }
    } else if i != 0 { return -2 }"""

const get_fallback_read = r"""    let previous: List[Str] = out.get(f"{i - 1}") ?? ["missing"]
    if i == 0 and previous[0] != "missing" { return -1 }
    if i > 0 and previous[0] != "a" { return -2 }"""

type OwnershipProfileSite = {name: Str, kind: Str, calls: Int, alloc_bytes: Int}

type OwnershipProfile = {complete: Bool, sites: List[OwnershipProfileSite]}

proc generic_map_read_alloc_bytes(ctx: TestContext, count: Int, read: Str, frames: Bool) -> Result[Int] {
  let root = test.temp_dir(ctx, name: "generic-map-read")?
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let script = fp"{root}/probe.xsh"
  let report = fp"{root}/profile.json"
  let output = fp"{root}/stdout"
  let errors = fp"{root}/stderr"
  let before = r"""proc fill(n: Int, ignored) [] -> Int {
  var out: Map[List[Str]] = {}
  for i in range(n) {
"""
  let after = r"""
    out[f"{i}"] = ["a"]
  }
  out.len()
}
"""
  script.write(before + read + after + f"print (fill({count}, 0))\n")
  var profile_env: Map[Str, Bytes] = {HOME: root.bytes(), XSH_PREPARED_CACHE: b"off"}
  # The profile subprocess has a clean environment regardless of the test runner's route.
  if frames { profile_env["XSH_INTERNAL_TEST_FORCE_FRAMES"] = b"1" }

  let status = process.run(
    process.command_argv(
      xsht,
      [xsht, "profile", "--quiet", "--json", report, script],
      cwd: root,
      stdout: output,
      stderr: errors,
      env_clear: true,
      env: profile_env,
    ),
  )?
  assert status.exited_with(0), errors.read_text()?
  assert errors.read_text()? == ""
  assert output.read_text()? == f"{count}\n"
  let profile = json.decode(report.read_text()?)?.require(OwnershipProfile)?
  assert profile.complete
  let calls = [site for site in profile.sites if site.name == "fill" and site.kind == "proc"]
  assert calls.len() == 1 and calls[0].calls == 1
  Ok(calls[0].alloc_bytes)
}

proc expect_generic_map_read_linear(ctx: TestContext, label: Str, read: Str, frames: Bool) {
  let route = if frames { "frames" } else { "default" }
  let small = generic_map_read_alloc_bytes(ctx, 128, read, frames)?
  let large = generic_map_read_alloc_bytes(ctx, 512, read, frames)?
  assert small > 0 and large < small * 6, f"generic {label} allocation bytes ({route}): 128={small}, 512={large}"
  Ok()
}

test test_generic_map_membership_does_not_copy_on_next_write { |ctx|
  expect_generic_map_read_linear(ctx, "membership", "    if f\"{i}\" in out { continue }", false)
}

test test_generic_map_membership_does_not_copy_on_next_write_in_frames { |ctx|
  expect_generic_map_read_linear(ctx, "membership", "    if f\"{i}\" in out { continue }", true)
}

test test_generic_map_len_does_not_copy_on_next_write { |ctx|
  expect_generic_map_read_linear(ctx, "len", "    if out.len() > n { continue }", false)
}

test test_generic_map_len_does_not_copy_on_next_write_in_frames { |ctx|
  expect_generic_map_read_linear(ctx, "len", "    if out.len() > n { continue }", true)
}

test test_generic_map_get_pattern_does_not_copy_on_next_write { |ctx|
  expect_generic_map_read_linear(ctx, "get pattern", get_pattern_read, false)
}

test test_generic_map_get_pattern_does_not_copy_on_next_write_in_frames { |ctx|
  expect_generic_map_read_linear(ctx, "get pattern", get_pattern_read, true)
}

test test_generic_map_get_fallback_does_not_copy_on_next_write { |ctx|
  expect_generic_map_read_linear(ctx, "get fallback", get_fallback_read, false)
}

test test_generic_map_get_fallback_does_not_copy_on_next_write_in_frames { |ctx|
  expect_generic_map_read_linear(ctx, "get fallback", get_fallback_read, true)
}

test test_generic_map_read_keeps_real_alias_and_needle_order { |ctx|
  let result = test.expect(
    ctx,
    r"""
proc needle() [io] -> Str { print "needle"; "old" }
proc replacement() [io] -> List[Str] { print "rhs"; ["second"] }
proc check_snapshot(ignored) [io] -> Int {
  var out: Map[List[Str]] = {}
  out["old"] = ["first"]
  let snapshot = out
  if needle() in out { print "found" }
  print (out.len())
  out["old"] = replacement()
  out["new"] = ["third"]
  print (snapshot["old"][0]) (out["old"][0])
  snapshot.len()
}
print (check_snapshot(0))
""",
    status: 0,
  )?
  assert result.stdout == "needle\nfound\n1\nrhs\nfirst second\n1\n", result.stdout
  assert result.stderr == "", result.stderr
  Ok()
}

test test_generic_map_membership_reads_after_effectful_needle_mutates_it { |ctx|
  let result = test.expect(
    ctx,
    r"""
proc changed_inside_needle(ignored) [io, error] -> Int {
  var out: Map[List[Str]] = {}
  out["old"] = ["first"]
  let snapshot = out
  let has_new = (if true {
    print "needle"
    out["new"] = ["second"]
    "new"
  } else { "old" }) in out
  assert has_new
  assert "new" not in snapshot
  assert snapshot.len() == 1
  assert out.len() == 2
  print (snapshot["old"][0]) (out["new"][0])
  out.len()
}
print (changed_inside_needle(0))
""",
    status: 0,
  )?
  assert result.stdout == "needle\nfirst second\n2\n", result.stdout
  assert result.stderr == "", result.stderr
  Ok()
}
