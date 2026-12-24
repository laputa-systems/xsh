use fixtures
use fs
use gates
use test_workflows
use unix

test test_native_prebuilt_checks_the_plan_and_all_executables { |ctx|
  let root = test.temp_dir(ctx, name: "native-product-receipt")?
  let workflow = fixtures.linux_context(root, "verification")?
  let profile = test_workflows.Verification
  let dir = test_workflows.product_path(workflow, profile, test_workflows.Xsh).parent()
  dir.mkdir()
  let plan = test_workflows.plan_directory(workflow)
  plan.mkdir()
  let repo = root.display()
  run git -C $repo init --quiet
  run git -C $repo -c user.name=fixture -c "user.email=fixture@example.invalid" commit --allow-empty --message=fixture --quiet
  json.write(plan / "native-ids.json", ["example.xsh::first"])
  for name in ["xsh", "xsht", "xshi", "xsh-test-helper"] {
    (dir / name).write(f"fixture {name}", mode: 0o755)
  }
  let receipt = plan / "native-products.json"
  assert test_workflows.check_native_products(workflow, profile) is Err(_)
  let saved = test_workflows.native_product_receipt(workflow, profile)?
  json.write(receipt, saved)
  test_workflows.check_native_products(workflow, profile)
  assert saved.products.len() == 4
  json.write(receipt, {...saved, target: "wrong-target"})
  assert test_workflows.check_native_products(workflow, profile) is Err(_)
  json.write(receipt, {...saved, profile: "wrong-profile"})
  assert test_workflows.check_native_products(workflow, profile) is Err(_)
  json.write(receipt, saved)
  json.write(plan / "native-ids.json", ["example.xsh::changed"])
  assert test_workflows.check_native_products(workflow, profile) is Err(_)
  json.write(plan / "native-ids.json", ["example.xsh::first"])
  for name in ["xsh", "xsht", "xshi", "xsh-test-helper"] {
    let product = dir / name
    product.write("different bytes")
    assert test_workflows.check_native_products(workflow, profile) is Err(_), name
    product.remove()
    assert test_workflows.check_native_products(workflow, profile) is Err(_), name
    product.write(f"fixture {name}", mode: 0o755)
  }
  test_workflows.check_native_products(workflow, profile)
  run git -C $repo -c user.name=fixture -c "user.email=fixture@example.invalid" commit --allow-empty --message=next --quiet
  assert test_workflows.check_native_products(workflow, profile) is Err(_)
}

test test_linux_root_native_tests_use_the_host_identity_and_home { |ctx|
  if system.uname()?.sysname != "Linux" or unix.id()?.euid != 0 {
    test.skip("requires a root Linux test process")
    return
  }

  let fixture_root = test.temp_dir(ctx, name: "native-root-identity")?
  fixture_root.chmod(0o777)
  let work_root = fp"{fixture_root}/.work"
  work_root.mkdir()
  work_root.chmod(0o2777)
  let target_dir = fp"{fixture_root}/target"
  target_dir.mkdir()
  let product_dir = fp"{target_dir}/x86_64-unknown-linux-musl/verification"
  product_dir.parent().mkdir()
  product_dir.mkdir()
  let log = fp"{fixture_root}/observed"
  fp"{product_dir}/xsht".write(
    f"""#!{ctx.xsh_bin}
use unix
let home = env.get("HOME")?
let temp = env.get("TMPDIR")?
let cache = env.get("XDG_CACHE_HOME")?
fp"{{home}}/probe".write("writable")?
fp"{{temp}}/probe".write("temporary")?
p"{log}".write(f"{{unix.id()?.euid}}|{{unix.id()?.egid}}|{{home}}|{{temp}}|{{cache}}|{{args.join("|")}}")?
""",
    mode: 0o755,
  )
  let workflow_context = {
    ...fixtures.linux_context(fixture_root, "verification")?,
    target_dir: target_dir,
  }
  let host_uid = 10001
  let host_gid = 10002
  let scratch = fp"{work_root}/tmp/native-tests-{host_uid}-{host_gid}"
  let home = fp"{scratch}/home"
  let temp = fp"{scratch}/tmp"
  let padded_uid = f"00{host_uid}"
  let padded_gid = f"0{host_gid}"

  env ({HOST_UID: padded_uid, HOST_GID: padded_gid, XDG_CACHE_HOME: "/root/.cache"}) {
    test_workflows.native(workflow_context, test_workflows.Verification,
      ["--exact", "native-workflow-contract"])
  }

  assert log.read_text()? == f"{host_uid}|{host_gid}|{home}|{temp}|{home}/.cache|test|--exact|native-workflow-contract"
  assert fp"{home}/probe".read_text()? == "writable"
  assert fp"{temp}/probe".read_text()? == "temporary"
  assert fs.stat(scratch)?.uid == host_uid and fs.stat(scratch)?.gid == host_gid
  assert fs.stat(home)?.uid == host_uid and fs.stat(home)?.gid == host_gid
  assert fs.stat(temp)?.uid == host_uid and fs.stat(temp)?.gid == host_gid
  assert fs.stat(scratch)?.mode.bit_and(0o2777) == 0o700
  assert fs.stat(home)?.mode.bit_and(0o2777) == 0o700
  assert fs.stat(temp)?.mode.bit_and(0o2777) == 0o700
}

test test_linux_root_native_tests_fail_when_setpriv_is_unavailable_or_identity_is_missing { |ctx|
  if system.uname()?.sysname != "Linux" or unix.id()?.euid != 0 {
    test.skip("requires a root Linux test process")
    return
  }

  let fixture_root = test.temp_dir(ctx, name: "native-root-errors")?
  let workflow_context = fixtures.linux_context(fixture_root, "verification")?
  let host_uid = "10001"
  let host_gid = "10002"
  env ({HOST_UID: "", HOST_GID: ""}) {
    match test_workflows.native(workflow_context, test_workflows.Verification, []) {
      Ok(_) => test.fail("root native tests accepted a missing host identity")
      Err(_) => {}
    }
  }

  env ({HOST_UID: "0", HOST_GID: host_gid}) {
    match test_workflows.native(workflow_context, test_workflows.Verification, []) {
      Ok(_) => test.fail("root native tests accepted the root UID")
      Err(_) => {}
    }
  }

  env ({HOST_UID: "00", HOST_GID: host_gid}) {
    match test_workflows.native(workflow_context, test_workflows.Verification, []) {
      Ok(_) => test.fail("root native tests accepted a padded root UID")
      Err(_) => {}
    }
  }

  env ({HOST_UID: "root", HOST_GID: host_gid}) {
    match test_workflows.native(workflow_context, test_workflows.Verification, []) {
      Ok(_) => test.fail("root native tests accepted a nonnumeric UID")
      Err(_) => {}
    }
  }

  env ({HOST_UID: host_uid, HOST_GID: "group"}) {
    match test_workflows.native(workflow_context, test_workflows.Verification, []) {
      Ok(_) => test.fail("root native tests accepted a nonnumeric GID")
      Err(_) => {}
    }
  }

  env ({HOST_UID: "-1", HOST_GID: host_gid}) {
    match test_workflows.native(workflow_context, test_workflows.Verification, []) {
      Ok(_) => test.fail("root native tests accepted a negative UID")
      Err(_) => {}
    }
  }

  env ({HOST_UID: host_uid, HOST_GID: "-1"}) {
    match test_workflows.native(workflow_context, test_workflows.Verification, []) {
      Ok(_) => test.fail("root native tests accepted a negative GID")
      Err(_) => {}
    }
  }

  env ({HOST_UID: host_uid, HOST_GID: host_gid, PATH: ""}) {
    match test_workflows.native(workflow_context, test_workflows.Verification, []) {
      Ok(_) => test.fail("root native tests ignored an unavailable setpriv")
      Err(_) => {}
    }
  }
}

test test_linux_nonroot_native_tests_keep_the_callers_environment { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("requires Linux")
    return
  }

  let parent_root = test.temp_dir(ctx, name: "native-nonroot-identity")?
  let as_root = unix.id()?.euid == 0
  if as_root {
    ctx.temp_root.chmod(0o755)
    parent_root.chmod(0o777)
  }
  let fixture_root = fp"{parent_root}/fixture"
  let result = fp"{parent_root}/result"
  let repository = fs.cwd()?
  let script = fp"{parent_root}/scenario.xsh"
  script.write(f"""use fixtures
use test_workflows
use unix
let fixture_root = p"{fixture_root}"
let target_dir = fp"{{fixture_root}}/target"
let product_dir = fp"{{target_dir}}/x86_64-unknown-linux-musl/verification"
product_dir.mkdir(parents: true)?
let log = fp"{{fixture_root}}/observed"
fp"{{product_dir}}/xsht".write(f\"\"\"#!{ctx.xsh_bin}
use unix
let cache = env.get("XDG_CACHE_HOME")?
p"{{log}}".write(f"{{{{unix.id()?.euid}}}}|{{{{env.get("HOME")?}}}}|{{{{env.get("TMPDIR")?}}}}|{{{{cache}}}}|{{{{args.join("|")}}}}")?
\"\"\", mode: 0o755)?
let workflow_context = {{...fixtures.linux_context(fixture_root, "verification")?, target_dir: target_dir}}
let home = fp"{{fixture_root}}/home"
let temp = fp"{{fixture_root}}/temp"
let cache = fp"{{fixture_root}}/cache"
home.mkdir()?
temp.mkdir()?
let home_value = home.display()
let temp_value = temp.display()
let cache_value = cache.display()
env ({{HOST_UID: "", HOST_GID: "", HOME: home_value, TMPDIR: temp_value, XDG_CACHE_HOME: cache_value, PATH: ""}}) {{
  test_workflows.native(workflow_context, test_workflows.Verification, ["--exact", "native-workflow-contract"])
}}
let expected = f"{{unix.id()?.euid}}|{{home}}|{{temp}}|{{cache}}|test|--exact|native-workflow-contract"
p"{result}".write(if log.read_text()? == expected {{ "same" }} else {{ log.read_text()? }})?
""")
  let prefix = if as_root { ["setpriv", "--reuid=65534", "--regid=65534", "--clear-groups"] } else { [] }
  let module_path = f"{repository}/dev/tests:{repository}/dev"
  let scenario = run.capture --text env XSH_MODULE_PATH=$module_path @prefix ${ctx.xsh_bin} $script
  assert scenario.status.exited_with(0), scenario.stderr
  assert result.read_text()? == "same", result.read_text()?
}

test test_nonlinux_native_tests_keep_the_direct_command { |ctx|
  let fixture_root = test.temp_dir(ctx, name: "native-nonlinux-direct")?
  let target_dir = fp"{fixture_root}/target"
  target_dir.mkdir()
  let product_dir = fp"{target_dir}/aarch64-apple-darwin/verification"
  product_dir.parent().mkdir()
  product_dir.mkdir()
  let log = fp"{fixture_root}/observed"
  fp"{product_dir}/xsht".write(
    f"""#!{ctx.xsh_bin}
use unix
p"{log}".write(f"{{unix.id()?.euid}}|{{env.get("HOME")?}}|{{env.get("TMPDIR")?}}|{{args.join("|")}}")?
""",
    mode: 0o755,
  )
  let workflow_context = {
    ...fixtures.darwin_context(fixture_root, "verification")?,
    target_dir: target_dir,
  }
  let identity = unix.id()?
  let home = fp"{fixture_root}/home"
  let temp = fp"{fixture_root}/temp"
  let home_value = home.display()
  let temp_value = temp.display()
  home.mkdir()
  temp.mkdir()

  env ({HOST_UID: "", HOST_GID: "", HOME: home_value, TMPDIR: temp_value, PATH: ""}) {
    test_workflows.native(workflow_context, test_workflows.Verification,
      ["--exact", "native-workflow-contract"])
  }

  assert log.read_text()? == f"{identity.euid}|{home}|{temp}|test|--exact|native-workflow-contract"
}

test test_dist_native_tests_receive_the_verification_xsh { |ctx|
  guard system.uname()?.sysname == "Linux" and unix.id()?.euid != 0 else {
    test.skip("requires a non-root Linux native test runner")
    return
  }
  let fixture_root = test.temp_dir(ctx, name: "native-dist-xsh")?
  let target_dir = fp"{fixture_root}/target"
  let workflow = {...fixtures.linux_context(fixture_root, "dist")?, target_dir: target_dir}
  let product_dir = fp"{target_dir}/x86_64-unknown-linux-musl/dist"
  product_dir.mkdir()
  let log = fp"{fixture_root}/observed"
  fp"{product_dir}/xsht".write(
    f"""#!{ctx.xsh_bin}
p"{log}".write(env.get_or("XSH_TEST_XSH_BIN", "")? + "|" + args.join("|"))?
""",
    mode: 0o755,
  )
  let test_xsh = test_workflows.dist_test_xsh(workflow)
  test_xsh.parent().mkdir()
  test_xsh.write("#!/bin/sh\n", mode: 0o755)
  test_workflows.native(workflow, test_workflows.Dist, ["--exact", "child"])
  assert log.read_text()? == f"{test_xsh}|test|--exact|child", log.read_text()?
  test_xsh.remove()
  match test_workflows.native(workflow, test_workflows.Dist, []) {
    Ok(_) => test.fail("dist native tests accepted a missing verification xsh")
    Err(_) => {}
  }
}

test test_linux_root_caller_uses_a_private_unprivileged_test_home { |ctx|
  if system.uname()?.sysname != "Linux" or unix.id()?.euid != 0 {
    test.skip("requires a root Linux test process")
    return
  }
  let fixture_root = test.temp_dir(ctx, name: "native-root-caller")?
  fixture_root.chmod(0o777)
  let target_dir = fp"{fixture_root}/target"
  target_dir.mkdir()
  let product_dir = fp"{target_dir}/x86_64-unknown-linux-musl/verification"
  product_dir.parent().mkdir()
  product_dir.mkdir()
  let log = fp"{fixture_root}/observed"
  fp"{product_dir}/xsht".write(
    f"""#!{ctx.xsh_bin}
use unix
let home = env.get("HOME")?
fp"{{home}}/probe".write("writable")?
p"{log}".write(f"{{unix.id()?.euid}}|{{home}}")?
""",
    mode: 0o755,
  )
  let workflow_context = {...fixtures.linux_context(fixture_root, "verification")?, target_dir: target_dir}
  env ({HOST_UID: "1000", HOST_GID: "1000", XSH_ROOT_NATIVE_TESTS: "1"}) {
    test_workflows.native(workflow_context, test_workflows.Verification, [])
  }
  let observed = log.read_text()?
  assert observed.starts_with("1000|")
  assert fixture_root.display() not in observed
}

test test_gate_native_scratch_is_private_under_a_setgid_parent { |ctx|
  if system.uname()?.sysname != "Linux" or unix.id()?.euid != 0 {
    test.skip("requires a root Linux test process")
    return
  }

  let fixture_root = test.temp_dir(ctx, name: "gate-native-scratch")?
  fixture_root.chmod(0o777)
  let work_root = fp"{fixture_root}/.work"
  work_root.mkdir()
  work_root.chmod(0o2777)
  let host_uid = 10001
  let host_gid = 10002
  let scratch = fp"{work_root}/tmp/native-tests-{host_uid}-{host_gid}"

  env ({HOST_UID: f"{host_uid}", HOST_GID: f"{host_gid}"}) {
    let account = gates.native_user(fixtures.linux_context(fixture_root, "verification")?)?
    assert account != null
  }

  for directory in [scratch, fp"{scratch}/home", fp"{scratch}/tmp"] {
    let status = fs.stat(directory)?
    assert status.uid == host_uid, f"{directory}"
    assert status.mode.bit_and(0o7777) == 0o700, f"{directory}: {status.mode}"
  }
}

test test_ci_test_part_names_select_one_half_and_reject_unknown_names {
  assert test_workflows.test_part("all") == Ok(test_workflows.All)
  assert test_workflows.test_part("build-lib") == Ok(test_workflows.BuildLib)
  assert test_workflows.test_part("build-xsh") == Ok(test_workflows.BuildXsh)
  assert test_workflows.test_part("build-packages") is Err(_)
  assert test_workflows.test_part("build") is Err(_)
  assert test_workflows.test_part("rust") == Ok(test_workflows.Rust)
  assert test_workflows.test_part("native") == Ok(test_workflows.Native)
  assert test_workflows.test_part("native-prebuilt") == Ok(test_workflows.NativePrebuilt)
  assert test_workflows.test_part("Native") is Err(_)
  assert test_workflows.test_part("") is Err(_)
}

test test_ci_build_parts_compile_each_test_build_once {
  for privileged in [true, false] {
    let ctx = fixtures.linux_context(p"/repo")?
    let verification = test_workflows.Verification
    let parts = [
      @test_workflows.xsh_lib_prebuilds(ctx, verification)?,
      @test_workflows.test_executable_prebuilds(ctx, verification, privileged:)?,
    ]
    assert [spec.stage for spec in parts] == ["test-build-xsh-lib", "test-build-executables", "test-build-ssh", @[f"test-build-{library.package}" for library in test_workflows.library_crates]]
    assert parts == test_workflows.rust_prebuilds(ctx, verification, privileged:)?
  }
}

# The values that follow each occurrence of a Cargo flag.
pure flag_values(argv: List[Str], flag: Str) -> List[Str] {
  var expects_value = false
  collect {
    for word in argv {
      yield word when expects_value
      expects_value = word == flag
    }
  }
}

# One Cargo command builds the `xsh` tests and the other packages' tests, so
# `xsh` and `xsht` compile once for the products and every test executable.
test test_ci_test_executables_build_in_one_cargo_command {
  let ctx = fixtures.linux_context(p"/repo")?
  let builds = test_workflows.test_executable_prebuilds(ctx, test_workflows.Verification, privileged: true)?
  let executables = builds[0].argv
  assert executables[..3] == ["cargo", "test", "--no-run"]
  assert flag_values(executables, "-p") == ["xsh", "xsh-allocator", "xsh-fuzz", "xsht", "xshi"]
  assert ! ("--lib" in executables)
  let targets = flag_values(executables, "--test")
  for target in ["integration", "linux_priv", "soundness", "allocator", "fork", "global", "cli", "parity", "stdlib_preparation"] {
    assert target in targets, target
  }
}

test test_library_crates_name_every_harness {
  for library in test_workflows.library_crates {
    let harnesses = [entry.name for entry in fs.children(fp"crates/{library.package}/tests")? if entry.name.ends_with(".rs")] |> sort()
    assert harnesses == [f"{name}.rs" for name in library.tests], library.package
  }
}

test test_dist_prebuilt_native_runs_only_on_the_built_products {
  let ctx = fixtures.linux_context(p"/repo", "dist")?
  let plan = test_workflows.split_build_plan(ctx)?
  assert plan.len() == 1
  let spec = plan[0]
  assert spec.stage == "test-split-build"
  assert spec.argv == [
    "cargo", "test", "--no-run", "--locked", "--profile", "verification", "--target", "x86_64-unknown-linux-musl",
    "-p", "xsh", "--test", "core_compat_extra",
  ]
  let flags = test_workflows.cargo_environment(ctx)?
  assert spec.environment.get("CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS")?.require(Str)? == flags.get("CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS")?.require(Str)?
  assert "CARGO_TARGET_DIR" not in spec.environment.keys()
  match test_workflows.full(ctx, test_workflows.Dist, part: test_workflows.All) {
    Ok(_) => test.fail("full accepted a dist build")
    Err(_) => {}
  }
}

test test_dist_write_native_plan_binds_the_shipped_files_to_their_inventory { |ctx|
  let root = test.temp_dir(ctx, name: "dist-native-plan")?
  let workflow = {...fixtures.linux_context(root, "dist")?, target_dir: fp"{root}/target"}
  let directory = test_workflows.product_path(workflow, test_workflows.Dist, test_workflows.Xsh).parent()
  directory.mkdir()
  let repo = root.display()
  run git -C $repo init --quiet
  run git -C $repo -c user.name=fixture -c "user.email=fixture@example.invalid" commit --allow-empty --message=fixture --quiet
  fp"{directory}/xsht".write(
    "#!/bin/sh\necho '[\"tests/example.xsh::one\"]'\n",
    mode: 0o755,
  )
  for name in ["xsh", "xshi", "xsh-test-helper"] {
    fp"{directory}/{name}".write(f"fixture {name}", mode: 0o755)
  }
  test_workflows.write_native_plan(workflow, test_workflows.Dist)
  let ids: List[Str] = json.read(test_workflows.plan_directory(workflow) / "native-ids.json")?.require()?
  assert ids == ["tests/example.xsh::one"]
  test_workflows.check_native_products(workflow, test_workflows.Dist)
  fp"{directory}/xsh".write("changed bytes", mode: 0o755)
  assert test_workflows.check_native_products(workflow, test_workflows.Dist) is Err(_)
  fp"{directory}/xsh".write("fixture xsh", mode: 0o755)
  test_workflows.check_native_products(workflow, test_workflows.Dist)
  fp"{directory}/xsh-test-helper".remove()
  assert test_workflows.check_native_products(workflow, test_workflows.Dist) is Err(_)
}

test test_lean_corpus_writers_run_the_ignored_rust_writers_in_the_test_profile {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = [
    @test_workflows.lean_lexer_corpus_writer(ctx, test_workflows.Verification)?,
    @test_workflows.lean_grammar_corpus_writer(ctx, test_workflows.Verification)?,
  ]
  assert [spec.stage for spec in plan] == ["write-lean-lexer-corpus", "write-lean-grammar-corpus"]
  for spec in plan {
    assert spec.argv[..2] == ["cargo", "test"]
    assert "verification" in spec.argv and "--ignored" in spec.argv and "--exact" in spec.argv
  }
  assert "syntax::grammar::lean::tests::write_lean_lexer_corpus" in plan[0].argv
  assert "grammar::write_lean_grammar_corpus" in plan[1].argv
}
