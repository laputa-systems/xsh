use macos_linker
use stage as stages

const darwin_triple = "aarch64-apple-darwin"
const locked = "012dd6ffd8c2370ad9b91dfa4738f8e9910287582d2c9116637cd0be70b5f8c7"

type SelectedEnvironment = {PATH: Str, XDG_CACHE_HOME: Str, XSH_DEV_LINKER: Str}

type Install = {root: Path, cache: Path, tools: Path, mold: Path}

pure step(root: Path, stage: Str, argv: List[Str], target = darwin_triple) {
  stages.command(stage, target, "cargo", argv, root, {})
}

# A checkout with a lock, the mold that lock names in a buildlib cache, and a
# system `cc` that prints its arguments.
proc install(ctx: TestContext, name: Str) -> Result[Install, Error] {
  let root = test.temp_dir(ctx, name:)?.resolve()?
  let cache = fp"{root}/cache"
  let entry = fp"{cache}/laputa-tools/mold/{locked}"
  let tools = fp"{root}/tools"
  let mold = fp"{entry}/bin/mold"
  mold.parent().mkdir()
  tools.mkdir()
  fp"{root}/dev".mkdir()
  mold.write("pinned mold", mode: 0o755)
  fp"{entry}/bin/ld64.mold".symlink(to: p"mold")
  fp"{entry}/.buildlib-manifest".write(
    f"buildlib-manifest 1\nl - - mold bin/ld64.mold\nf 0755 11 {hash.sha256(mold)?.hex()} bin/mold\nend 2\n",
  )
  fp"{root}/dev/tools.lock.json".write(
    json.encode({tools: {mold: {assets: {[darwin_triple]: {sha256: locked}}}}})?,
  )
  fp"{tools}/cc".write("#!/bin/sh\nprintf '%s\\n' \"$@\"\n", mode: 0o755)
  Install(root:, cache:, tools:, mold:)
}

pure selected_environment(installed: Install, choice = "") -> SelectedEnvironment {
  {PATH: f"{installed.tools}:/usr/bin:/bin", XDG_CACHE_HOME: installed.cache.display(), XSH_DEV_LINKER: choice}
}

proc selected(installed: Install, choice = "") -> Result[Str?, Error] {
  env (selected_environment(installed, choice)) {
    macos_linker.search_path(step(installed.root, "build", ["cargo", "build"]))?
  }
}

proc reported(ctx: TestContext, installed: Install) -> Result[Str, Error] {
  let result = test.expect(
    ctx,
    f"""
use macos_linker
use stage
let spec = stage.command("build", "{darwin_triple}", "cargo", ["cargo", "build"], p"{installed.root}", {{}})
assert macos_linker.search_path(spec)? == null
""",
    status: 0,
    stdout: [],
    args: [],
    env: {...selected_environment(installed), XSH_MODULE_PATH: fp"{fs.cwd()?}/dev"},
  )?
  result.stderr
}

test test_only_macos_debug_and_verification_steps_link_with_mold {
  let root = p"/repo"
  for argv in [
    ["cargo", "build", "-p", "xsh", "-p", "xsht"],
    ["cargo", "build", "--locked", "--profile", "verification", "--target", darwin_triple],
    ["cargo", "test", "--locked", "--profile", "verification", "--lib", "--", "--release"],
  ] {
    assert macos_linker.links_with_mold(step(root, "build", argv)), argv.join(" ")
  }
  for argv in [
    ["cargo", "build", "--release"],
    ["cargo", "build", "-r"],
    ["cargo", "build", "--profile", "release"],
    ["cargo", "build", "--profile", "dist"],
    ["cargo", "build", "--profile", "profiling"],
  ] {
    assert ! macos_linker.links_with_mold(step(root, "build", argv)), argv.join(" ")
  }
  for stage in ["dist-build", "dist-test-tool-build", "coverage-native"] {
    assert ! macos_linker.links_with_mold(step(root, stage, ["cargo", "build"])), stage
  }
  assert ! macos_linker.links_with_mold(step(root, "build", ["cargo", "build"], target: "aarch64-unknown-linux-musl"))
  assert ! macos_linker.links_with_mold({...step(root, "build", ["cargo", "build"]), executable: "xsht"})
}

test test_the_driver_selects_mold_for_rustc_links_only { |ctx|
  let installed = install(ctx, "macos-linker-driver")?
  let search_path = selected(installed)? ?? ""
  let directory = fp"{search_path.split(":")[0]}"
  assert directory.starts_with(installed.root / ".work")
  assert search_path == f"{directory}:{installed.tools}:/usr/bin:/bin"

  let driver = directory / "cc"
  let linked = env ({CARGO_CRATE_NAME: "xsh"}) { run.text $driver -o out "a b.o" }?
  assert linked.lines() == [f"--ld-path={installed.mold.parent()}/ld64.mold", "-Wl,--threads=4,-w", "-o", "out", "a b.o"]
  let compiled = env ({CARGO_CRATE_NAME: ""}) { run.text $driver -c a.c }?
  assert compiled.lines() == ["-c", "a.c"]

  assert selected(installed)? == search_path
}

test test_mold_on_path_serves_only_when_it_is_the_locked_one { |ctx|
  let installed = install(ctx, "macos-linker-path")?
  let elsewhere = fp"{installed.root}/sync/{locked}"
  elsewhere.parent().mkdir()
  fp"{installed.cache}/laputa-tools/mold/{locked}".rename(to: elsewhere)
  fp"{installed.tools}/ld64.mold".symlink(to: fp"{elsewhere}/bin/ld64.mold")
  assert selected(installed)? != null

  elsewhere.rename(to: fp"{installed.root}/sync/other")
  fp"{installed.tools}/ld64.mold".remove()
  fp"{installed.tools}/ld64.mold".symlink(to: fp"{installed.root}/sync/other/bin/ld64.mold")
  assert reported(ctx, installed)? == f"[build target={darwin_triple}] linking with Apple's ld: the locked mold {locked} is not installed\n"
}

test test_an_altered_mold_is_reported_and_not_used { |ctx|
  let installed = install(ctx, "macos-linker-altered")?
  let recorded = hash.sha256(installed.mold)?.hex()
  assert selected(installed)? != null
  installed.mold.write("altered mold")
  let actual = hash.sha256(installed.mold)?.hex()
  assert reported(ctx, installed)? == f"[build target={darwin_triple}] linking with Apple's ld: {installed.mold} has SHA-256 {actual}, not {recorded}\n"
}

test test_the_linker_variable_selects_the_system_linker_or_fails { |ctx|
  let installed = install(ctx, "macos-linker-choice")?
  assert selected(installed, "system")? == null
  assert selected(installed, "lld") is Err(macos_linker.LinkerError.UnknownLinker {..})
}
