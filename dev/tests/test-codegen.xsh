use codegen
use stage_contract

pure cargo_spec(stage: Str, argv: List[Str]) -> stage_contract.CommandSpec {
  {stage, target: "x86_64-unknown-linux-musl", executable: "cargo", argv, cwd: p".", environment: {}}
}

test test_forge_compiles_cargo_builds_but_not_other_commands {
  assert codegen.compiles(cargo_spec("build", ["cargo", "build", "--release"]))
  assert codegen.compiles(cargo_spec("lint-clippy", ["cargo", "clippy", "--all-targets"]))
  assert codegen.compiles(cargo_spec("test", ["cargo", "test", "--lib"]))
  assert ! codegen.compiles(cargo_spec("lint-rustfmt", ["cargo", "fmt", "--all"]))
  assert ! codegen.compiles(cargo_spec("coverage-native", ["cargo", "test", "--lib"]))
  assert codegen.compiles(cargo_spec("dist-build", ["cargo", "build", "-Z", "build-std=std"]))
  assert ! codegen.compiles(cargo_spec("build", ["cargo"]))
  assert ! codegen.compiles({...cargo_spec("build", ["/usr/bin/cargo", "build"]), executable: "/usr/bin/cargo"})
}

test test_forge_step_keeps_the_cargo_arguments {
  let spec = codegen.forge_spec(cargo_spec("build", ["cargo", "build", "-p", "xsh"]), "/opt/forge/bin/forge")
  assert spec.executable == "/opt/forge/bin/forge"
  assert spec.argv == ["forge", "build", "-p", "xsh"]
  assert spec.stage == "build"
}

# A stand-in buildlib install: bin/forge logs its arguments and FORGE_BACKEND,
# and lib/ holds the backend it finds beside itself.
proc fake_forge(ctx, root: Path) [fs, error] -> Result[Path, Error] {
  let bin = fp"{root}/forge/bin"
  bin.mkdir()
  fp"{root}/forge/lib".mkdir()
  fp"{root}/forge/lib/librustc_codegen_forge.so".write("")
  fp"{bin}/forge".write(
    f"""#!{ctx.xsh_bin}
p"{root}/forge.log".write(args.join(" ") + " backend=" + env.get_or("FORGE_BACKEND", "")?)?
""",
    mode: 0o755,
  )
  bin
}

test test_stage_runs_cargo_builds_with_the_forge_beside_its_backend { |ctx|
  let root = test.temp_dir(ctx, name: "codegen-forge")?
  let bin = fake_forge(ctx, root)?
  let repository = fs.cwd()?
  let script = """
use stage
stage.execute(stage.command("build", "x86_64-unknown-linux-musl", "cargo", ["cargo", "build", "--release"], p".", {}))?
"""
  test.expect(
    ctx,
    script,
    status: 0,
    stdout: [f"[build target=x86_64-unknown-linux-musl] forge build --release"],
    args: [],
    env: {PATH: bin, XSH_CODEGEN: "", XSH_FORGE: "", FORGE_BACKEND: "", XSH_MODULE_PATH: fp"{repository}/dev"},
  )?
  assert fp"{root}/forge.log".read_text()? == f"build --release backend={root}/forge/lib/librustc_codegen_forge.so"

  test.expect(
    ctx,
    script,
    status: 0,
    stdout: [f"[build target=x86_64-unknown-linux-musl] forge build --release"],
    args: [],
    env: {
      PATH: "",
      XSH_CODEGEN: "forge",
      XSH_FORGE: fp"{bin}/forge",
      FORGE_BACKEND: "/configured/backend.so",
      XSH_MODULE_PATH: fp"{repository}/dev",
    },
  )?
  assert fp"{root}/forge.log".read_text()? == "build --release backend=/configured/backend.so"
}

test test_llvm_selection_and_missing_forge_keep_cargo { |ctx|
  let root = test.temp_dir(ctx, name: "codegen-llvm")?
  let bin = fake_forge(ctx, root)?
  let repository = fs.cwd()?
  let script = """
use codegen
use stage
let spec = stage.command("build", "x86_64-unknown-linux-musl", "cargo", ["cargo", "build"], p".", {})
let selected = codegen.select(spec)?
print selected.spec.argv.join(" ")
"""
  for case in [
    {codegen: "llvm", path: bin.display()},
    {codegen: "", path: ""},
  ] {
    test.expect(
      ctx,
      script,
      status: 0,
      stdout: ["cargo build"],
      args: [],
      env: {
        PATH: case.path,
        XSH_CODEGEN: case.codegen,
        XSH_FORGE: "",
        FORGE_BACKEND: "",
        XSH_MODULE_PATH: fp"{repository}/dev",
      },
    )?
  }

  for codegen_value in ["forge", "gcc"] {
    let result = test.expect(
      ctx,
      script,
      status: 3,
      args: [],
      env: {PATH: "", XSH_CODEGEN: codegen_value, XSH_FORGE: "", FORGE_BACKEND: "", XSH_MODULE_PATH: fp"{repository}/dev"},
    )?
    let expected = if codegen_value == "forge" { "MissingForge" } else { "UnknownBackend" }
    assert expected in result.stderr
  }
}

test test_dist_selects_forge_only_when_explicit_on_linux { |ctx|
  let root = test.temp_dir(ctx, name: "codegen-dist")?
  let bin = fake_forge(ctx, root)?
  let bare = fp"{root}/bare/bin"
  bare.mkdir()
  fp"{bare}/forge".write("#!/bin/sh\n", mode: 0o755)
  let repository = fs.cwd()?
  let script = """
use codegen
use stage
let target = env.get_or("TRIAL_TARGET", "")?
let stage_name = env.get_or("TRIAL_STAGE", "")?
let spec = stage.command(stage_name, target, "cargo", ["cargo", "build", "-Z", "build-std=std"], p".", {})
let selected = codegen.select(spec)?
let line = [selected.spec.executable, selected.spec.argv.join(" "), selected.backend ?? ""].join("|")
print $line
"""
  let common = {
    PATH: bin.display(),
    XSH_FORGE: "",
    FORGE_BACKEND: "",
    XSH_MODULE_PATH: fp"{repository}/dev",
    TRIAL_TARGET: "x86_64-unknown-linux-musl",
    TRIAL_STAGE: "dist-build",
  }
  for codegen_value in ["", "llvm"] {
    test.expect(
      ctx,
      script,
      status: 0,
      stdout: ["cargo|cargo build -Z build-std=std|"],
      args: [],
      env: {...common, XSH_CODEGEN: codegen_value},
    )?
  }

  let forge = fp"{bin}/forge"
  let backend = fp"{root}/forge/lib/librustc_codegen_forge.so"
  test.expect(
    ctx,
    script,
    status: 0,
    stdout: [f"{forge}|forge build -Z build-std=std --no-store --no-llvm-fallback|{backend}"],
    args: [],
    env: {...common, XSH_CODEGEN: "forge"},
  )?
  test.expect(
    ctx,
    script,
    status: 0,
    stdout: [f"{forge}|forge build -Z build-std=std --no-store --no-llvm-fallback|{backend}"],
    args: [],
    env: {...common, XSH_CODEGEN: "forge", TRIAL_STAGE: "dist-test-tool-build"},
  )?

  for codegen_value in ["", "llvm"] {
    test.expect(
      ctx,
      script,
      status: 0,
      stdout: ["cargo|cargo build -Z build-std=std|"],
      args: [],
      env: {...common, XSH_CODEGEN: codegen_value, TRIAL_TARGET: "aarch64-apple-darwin"},
    )?
  }

  test.expect(
    ctx,
    script,
    status: 0,
    stdout: ["cargo|cargo build -Z build-std=std|"],
    args: [],
    env: {...common, XSH_CODEGEN: "forge", TRIAL_STAGE: "coverage-native"},
  )?

  let unsupported = test.expect(
    ctx,
    script,
    status: 3,
    args: [],
    env: {...common, XSH_CODEGEN: "forge", TRIAL_TARGET: "aarch64-apple-darwin"},
  )?
  assert "UnsupportedTarget" in unsupported.stderr

  let missing = test.expect(
    ctx,
    script,
    status: 3,
    args: [],
    env: {...common, XSH_CODEGEN: "forge", PATH: "", XSH_FORGE: ""},
  )?
  assert "MissingForge" in missing.stderr

  let bare_plugin = test.expect(
    ctx,
    script,
    status: 3,
    args: [],
    env: {...common, XSH_CODEGEN: "forge", PATH: "", XSH_FORGE: fp"{bare}/forge"},
  )?
  assert "MissingForge" in bare_plugin.stderr

  let unknown = test.expect(
    ctx,
    script,
    status: 3,
    args: [],
    env: {...common, XSH_CODEGEN: "gcc"},
  )?
  assert "UnknownBackend" in unknown.stderr
}
