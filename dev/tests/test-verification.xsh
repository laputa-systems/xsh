use context
use dist as distributions
use fixtures
use stage as stages
use verify

pure verification_context(root: Path, profile = "dist") -> Result[context.Context] {
  fixtures.linux_context(root, profile)
}

pure verification_context_source(root: Path) -> Str {
  f"""{{
  root: p"{root}",
  target_dir: p"{root}/target",
  coverage_dir: p"{root}/target/cov",
  artifact_dir: p"{root}/dist",
  host_os: target_policy.Linux,
  host_arch: target_policy.X86_64,
  target: target_policy.resolve("x86_64-unknown-linux-musl")?,
  profile: "dist",
  darwin_deployment_target: "26.0",
}}"""
}

proc write_fake_tool(tool_path: Path, xsh: Path, body: Str) [fs, error] {
  tool_path.write(
    f"""#!{xsh}
{body}
""",
    mode: 0o755,
  )
}

test test_binary_verification_rejects_missing_and_non_elf_products { |ctx|
  let root = test.temp_dir(ctx, name: "verify-binary")?
  let verify_ctx = verification_context(root)?

  match verify.binary(verify_ctx, "xsh", false) {
    Ok(_) => test.fail("missing product passed verification")
    Err(error) => assert "StageError.Failed" in error.message, error.message
  }

  let product = fp"{root}/target/x86_64-unknown-linux-musl/dist/xsh"
  product.parent().mkdir()
  let padding = (["x"]
    |> repeat(1024)
    |> collect()).join("")
  product.write(padding, mode: 0o755)

  match verify.binary(verify_ctx, "xsh", false) {
    Ok(_) => test.fail("non-ELF product passed verification")
    Err(error) => assert "StageError.Failed" in error.message, error.message
  }
}

test test_shipped_seams_accept_only_the_unresolved_test_module_diagnostic { |ctx|
  let root = test.temp_dir(ctx, name: "verify-seams-expected")?
  let verify_ctx = verification_context(root)?
  let product = fp"{root}/target/x86_64-unknown-linux-musl/dist/xsh"
  product.parent().mkdir()
  write_fake_tool(
    product,
    ctx.xsh_bin,
    """let script = Path(args[0]).read_text()?
if "native test host" in script {
  eprint "err[check.unresolved-name]: unresolved name `test`"
  exit 2
}
print "0"
""",
  )

  verify.verify_shipped_seams(verify_ctx)
}

test test_shipped_seams_write_past_a_probe_directory_another_owner_left { |ctx|
  let root = test.temp_dir(ctx, name: "verify-seams-stale")?
  let verify_ctx = verification_context(root)?
  let product = fp"{root}/target/x86_64-unknown-linux-musl/dist/xsh"
  product.parent().mkdir()
  write_fake_tool(
    product,
    ctx.xsh_bin,
    """let script = Path(args[0]).read_text()?
if "native test host" in script {
  eprint "err[check.unresolved-name]: unresolved name `test`"
  exit 2
}
print "0"
""",
  )
  let stale = fp"{root}/.work/tmp/dist-seams"
  stale.mkdir()
  stale.chmod(0o500)

  verify.verify_shipped_seams(verify_ctx)
  let left = [entry.name for entry in fs.children(fp"{root}/.work/tmp")?]
  assert left == ["dist-seams"], f"the seam probes left {left.join(", ")}"
}

test test_shipped_seams_reject_an_unrelated_diagnostic_mentioning_test { |ctx|
  let root = test.temp_dir(ctx, name: "verify-seams-unrelated")?
  let verify_ctx = verification_context(root)?
  let product = fp"{root}/target/x86_64-unknown-linux-musl/dist/xsh"
  product.parent().mkdir()
  write_fake_tool(
    product,
    ctx.xsh_bin,
    """let script = Path(args[0]).read_text()?
if "native test host" in script {
  eprint "err[check.unexpected]: the test fixture could not load"
  exit 2
}
print "0"
""",
  )

  match verify.verify_shipped_seams(verify_ctx) {
    Ok(_) => test.fail("an unrelated diagnostic mentioning test passed the shipped seam check")
    Err(stages.StageError.Failed {stage, ..}) => assert stage == "verify-shipped-test-module", stage
    Err(_) => test.fail("unexpected failure variant")
  }
}

test test_distribution_product_paths_are_stable {
  let target_dir = p"/repo/target"
  assert distributions.profile_product_path(target_dir, "x86_64-unknown-linux-musl", "release", "xsh") == "/repo/target/x86_64-unknown-linux-musl/release/xsh"
  assert distributions.distribution_product_path(target_dir, "aarch64-unknown-linux-musl", "xsht") == "/repo/target/aarch64-unknown-linux-musl/dist/xsht"
}

test test_linux_verification_rejects_wrong_machine_and_dynamic_binaries { |ctx|
  let root = test.temp_dir(ctx, name: "verify-linux")?
  let product = fp"{root}/target/x86_64-unknown-linux-musl/dist/xsh"
  product.parent().mkdir()
  let padding = (["x"]
    |> repeat(1020)
    |> collect()).join("")
  product.write("\u{7f}ELF" + padding, mode: 0o755)
  let tools = fp"{root}/tools"
  tools.mkdir()
  let repository = fs.cwd()?
  let xsh = ctx.xsh_bin
  let module_path = fp"{repository}/dev".display()

  write_fake_tool(
    fp"{tools}/readelf",
    xsh,
    """if "-h" in args {
  print "Machine: AArch64"
} else {
  print ""
}""",
  )
  test.expect(
    ctx,
    f"""
use context
use targets as target_policy
use verify

proc main() [fs, process, error, io] -> Result[Unit] {{
  let ctx: context.Context = {verification_context_source(root)}
  match verify.binary(ctx, "xsh", false) {{
    Ok(_) => exit 1
    Err(error) => print ${{error.message}}
  }}
}}

main()?
""",
    status: 0,
    stdout: ["StageError.Failed"],
    args: [],
    env: {PATH: tools, XSH_MODULE_PATH: module_path},
  )?

  write_fake_tool(
    fp"{tools}/readelf",
    xsh,
    """if "-h" in args {
  print "Machine: Advanced Micro Devices X86-64"
} else {
  print "NEEDED"
}""",
  )
  test.expect(
    ctx,
    f"""
use context
use targets as target_policy
use verify

proc main() [fs, process, error, io] -> Result[Unit] {{
  let ctx: context.Context = {verification_context_source(root)}
  match verify.binary(ctx, "xsh", false) {{
    Ok(_) => exit 1
    Err(error) => print ${{error.message}}
  }}
}}

main()?
""",
    status: 0,
    stdout: ["StageError.Failed"],
    args: [],
    env: {PATH: tools, XSH_MODULE_PATH: module_path},
  )?
}

test test_linux_verification_requires_an_elf_build_id { |ctx|
  let root = test.temp_dir(ctx, name: "verify-build-id")?
  let product = fp"{root}/target/x86_64-unknown-linux-musl/dist/xsh"
  product.parent().mkdir()
  let padding = (["x"]
    |> repeat(1020)
    |> collect()).join("")
  product.write("\u{7f}ELF" + padding, mode: 0o755)
  let tools = fp"{root}/tools"
  tools.mkdir()
  let repository = fs.cwd()?
  let module_path = fp"{repository}/dev".display()
  let script = f"""
use context
use stage as stages
use targets as target_policy
use verify

proc main() [fs, process, error, io] -> Result[Unit] {{
  let ctx: context.Context = {verification_context_source(root)}
  match verify.binary(ctx, "xsh", false) {{
    Ok(_) => print "verified"
    Err(stages.StageError.Failed {{stage, ..}}) => print $stage
    Err(error) => print ${{error.message}}
  }}
}}

main()?
"""
  let cases = [
    {notes: "", expected: "verify-build-id"},
    {notes: "  GNU  0x00000014  NT_GNU_ABI_TAG (ABI version tag)", expected: "verify-build-id"},
    {notes: "  GNU  0x00000014  NT_GNU_BUILD_ID (unique build ID bitstring)", expected: "verified"},
  ]
  for case in cases {
    write_fake_tool(
      fp"{tools}/readelf",
      ctx.xsh_bin,
      f"""if "-h" in args {{
  print "Machine: Advanced Micro Devices X86-64"
}} else if "-n" in args {{
  print "{case.notes}"
}} else {{
  print ""
}}""",
    )
    test.expect(ctx, script, status: 0, stdout: [case.expected], args: [], env: {PATH: tools, XSH_MODULE_PATH: module_path})?
  }
}

test test_release_packages_each_program_once { |ctx|
  let root = test.temp_dir(ctx, name: "package-link")?
  let directory = fp"{root}/target/x86_64-unknown-linux-musl/dist"
  directory.mkdir()
  let padding = (["x"]
    |> repeat(1020)
    |> collect()).join("")
  for program in ["xsh", "xsht"] {
    fp"{directory}/{program}".write("\u{7f}ELF" + padding + program, mode: 0o755)
  }
  fp"{directory}/xshi".symlink(to: p"xsh")
  let tools = fp"{root}/tools"
  tools.mkdir()
  write_fake_tool(
    fp"{tools}/readelf",
    ctx.xsh_bin,
    """if "-h" in args {
  print "Machine: Advanced Micro Devices X86-64"
} else if "-n" in args {
  print "NT_GNU_BUILD_ID"
} else {
  print ""
}""",
  )
  let repository = fs.cwd()?
  let module_path = fp"{repository}/dev".display()
  let script = f"""
use context
use release as releases
use targets as target_policy

proc main() [fs, process, env, error, io] -> Result[Unit] {{
  let ctx: context.Context = {verification_context_source(root)}
  match releases.package_binaries(ctx, "tag") {{
    Ok(_) => print "packaged"
    Err(error) => print ${{error.message}}
  }}
}}

main()?
"""
  test.expect(ctx, script, status: 0, stdout: ["packaged"], args: [], env: {PATH: tools, XSH_MODULE_PATH: module_path})?
  assert ([entry.name for entry in fs.files(fp"{root}/dist")?] |> sort |> collect()) == [
    "xsh-tag-x86_64-linux-musl",
    "xsh-tag-x86_64-linux-musl.sha256",
    "xsht-tag-x86_64-linux-musl",
    "xsht-tag-x86_64-linux-musl.sha256",
  ]
  assert fp"{root}/dist/xsh-tag-x86_64-linux-musl".read_bytes()? == fp"{directory}/xsh".read_bytes()?
  fp"{directory}/xsh".remove()
  test.expect(ctx, script, status: 0, stdout: ["StageError.Failed"], args: [], env: {PATH: tools, XSH_MODULE_PATH: module_path})?
}
