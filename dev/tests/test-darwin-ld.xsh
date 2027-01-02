const locked = "012dd6ffd8c2370ad9b91dfa4738f8e9910287582d2c9116637cd0be70b5f8c7"

type Install = {root: Path, cache: Path, tools: Path}

# A `rust-lld` on PATH that prints its name and arguments, and an empty buildlib cache.
proc install(ctx: TestContext, name: Str) -> Result[Install, Error] {
  let root = test.temp_dir(ctx, name:)?.resolve()?
  let tools = fp"{root}/tools"
  tools.mkdir()
  stand_in(tools / "rust-lld", "lld")
  Install(root:, cache: fp"{root}/cache", tools:)
}

proc stand_in(program: Path, name: Str) {
  program.parent().mkdir()
  program.write(f"#!/bin/sh\nprintf '%s\\n' {name} \"$@\"\n", mode: 0o755)
}

proc link(installed: Install, choice = "", flavor: List[Str] = []) -> Result[List[Str], Error] {
  let linker = fp"{fs.cwd()?}/dev/darwin-ld"
  env ({PATH: f"{installed.tools}:/usr/bin:/bin", XDG_CACHE_HOME: installed.cache.display(), XSH_DEV_LINKER: choice}) {
    (run.text $linker @flavor "-o" "a b")?.lines()
  }
}

test test_the_linker_is_lld_unless_the_locked_mold_is_installed { |ctx|
  let installed = install(ctx, "darwin-ld-cache")?
  assert link(installed)? == ["lld", "-flavor", "darwin", "-o", "a b"]

  stand_in(fp"{installed.cache}/laputa-tools/mold/{locked}/bin/ld64.mold", "mold")
  assert link(installed)? == ["mold", "--threads=4", "-w", "-o", "a b"]
  assert link(installed, "lld")? == ["lld", "-flavor", "darwin", "-o", "a b"]
  assert link(installed, "lld", ["-flavor", "darwin"])? == ["lld", "-flavor", "darwin", "-o", "a b"]
  assert link(installed, flavor: ["-flavor", "darwin"])? == ["mold", "--threads=4", "-w", "-o", "a b"]
  assert link(installed, "system") is Err(_)
}

test test_mold_on_path_serves_only_when_it_is_the_locked_one { |ctx|
  let installed = install(ctx, "darwin-ld-path")?
  let on_path = fp"{installed.tools}/ld64.mold"
  stand_in(fp"{installed.root}/other/bin/ld64.mold", "other")
  on_path.symlink(to: fp"{installed.root}/other/bin/ld64.mold")
  assert link(installed)?[0] == "lld"

  on_path.remove()
  stand_in(fp"{installed.root}/{locked}/bin/ld64.mold", "mold")
  on_path.symlink(to: fp"{installed.root}/{locked}/bin/ld64.mold")
  assert link(installed)?[0] == "mold"
}

test test_the_linker_names_the_mold_of_the_tool_lock {
  let lock = json.read(p".github/tools.lock.json")?
  let digest = json.get(lock, ["tools", "mold", "assets", "aarch64-apple-darwin", "sha256"])?.require(Str)?
  assert digest == locked
  assert digest in p"dev/darwin-ld".read_text()?
}
