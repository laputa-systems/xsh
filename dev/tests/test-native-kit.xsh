use native_kit
use native_kit_timing as timing

pure pin() -> native_kit.Pin {
  {runtime_revision: "0123456789abcdef0123456789abcdef01234567", target: "x86_64-unknown-linux-musl", profile: "verification",
    manifest_sha256: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    toolchain_envelope: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
    translator_sha256: "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"}
}

test test_native_kit_pin_is_explicit_and_revision_bound {
  let wanted = pin()
  native_kit.validate_pin(wanted)
  assert native_kit.validate_pin({...wanted, target: "aarch64-unknown-linux-musl"}) is Err(_)
  assert native_kit.validate_pin({...wanted, profile: "release"}) is Err(_)
  assert native_kit.validate_pin({...wanted, runtime_revision: "master"}) is Err(_)
  assert native_kit.validate_pin({...wanted, toolchain_envelope: ""}) is Err(_)
  assert native_kit.validate_pin({...wanted, translator_sha256: ""}) is Err(_)
  assert native_kit.validate_pin({...wanted, manifest_sha256: ""}) is Err(_)
}

proc member(root: Path, name: Str) -> Result[native_kit.Member, Error] {
  let file = fp"{root}/{name}"
  let stat = fs.stat(file, follow_symlinks: false)?
  {name: name, size: stat.size, sha256: hash.sha256(file)?.hex(), mode: stat.mode % 512}
}

type Fixture = {kit: Path, expected: native_kit.Pin, manifest: native_kit.Recipe}

# Structure-only fixture: tools are deliberately not runnable.
proc fixture(root: Path) -> Result[Fixture, Error] {
  let kit = fp"{root}/kit"
  kit.mkdir()
  let names = ["source/experiments/native-lex/program.rs", "source/src/entrypoints/xsh.rs",
               "source/src/entrypoints/owned-help.txt", "source/Cargo.lock", "source/rust-toolchain.toml",
               "source/dev/crabc.lock", "source/.github/tools.lock.json", "source/dev/crabc-linker.sh",
               "bin/xsh", "bin/native-lex", "artifacts/libxsh.rlib"]
  for name in names {
    let file = fp"{kit}/{name}"
    file.parent().mkdir()
    let mode = if name.starts_with("bin/") or name.ends_with(".sh") { 0o755 } else { 0o644 }
    file.write(f"fixture {name}", mode:)
  }
  let wanted = pin()
  let row = native_kit.Tool(path: fp"{root}/absent-tool".display(), sha256: wanted.translator_sha256)
  let crabc_names = ["sysroot/share/crabc/manifest.json", "sysroot/usr/lib/rcrt1.o", "sysroot/usr/lib/crti.o",
                     "sysroot/usr/lib/crtn.o", "sysroot/usr/lib/libc.a", "sysroot/usr/lib/libcrabc-builtins.a",
                     "unwind/libcrabc-unwind.a"]
  let manifest = native_kit.Recipe(
    source_revision: wanted.runtime_revision, target: wanted.target, profile: wanted.profile,
    features: "allocator-bun,native-lex,net,ssh,tools", source_root: fp"{root}/absent-source".display(),
    target_root: fp"{root}/absent-target".display(), crabc_root: fp"{root}/absent-crabc".display(),
    crabc_archive_sha256: wanted.translator_sha256, compiler: row, backend: row, linker: row,
    compiler_version: "fixture", sysroot: fp"{root}/absent-sysroot".display(), envelope: wanted.toolchain_envelope,
    argv: ["--target", wanted.target, "--crate-name", "native_program", "--out-dir", "@OUT@",
           "@KIT@/source/experiments/native-lex/program.rs", f"-Zcodegen-backend={row.path}",
           "linker=@KIT@/source/dev/crabc-linker.sh", "opt-level=2", "codegen-units=64", "embed-bitcode=no", "--emit=link",
           @[f"feature=\"{name}\"" for name in ["allocator-bun", "native-lex", "net", "ssh", "tools"]]],
    output_name: "native_program", producer_output_sha256: wanted.translator_sha256,
    members: [member(kit, name)? for name in names] |> sort-by .name |> collect,
    crabc: [{name: name, size: 1, sha256: wanted.translator_sha256, mode: 0o644} for name in crabc_names],
  )
  let file = fp"{kit}/manifest.json"
  file.write(json.encode(manifest)? + "\n", mode: 0o644)
  let expected = {...wanted, manifest_sha256: hash.sha256(file)?.hex(), translator_sha256: hash.sha256(fp"{kit}/bin/native-lex")?.hex()}
  {kit: kit, expected: expected, manifest: manifest}
}

test test_native_kit_verifies_every_installed_member_before_tools_operate { |ctx|
  let root = test.temp_dir(ctx, name: "native-kit-members")?
  let staged = fixture(root)?
  let {kit, expected, ..} = staged
  assert native_kit.verify_members(kit, expected)? == staged.manifest
  assert native_kit.verify_members(kit, {...expected, runtime_revision: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}) is Err(_)
  assert native_kit.verify_members(kit, {...expected, translator_sha256: expected.toolchain_envelope}) is Err(_)
  assert native_kit.verify_members(kit, {...expected, manifest_sha256: expected.toolchain_envelope}) is Err(_)
  let artifact = fp"{kit}/artifacts/libxsh.rlib"
  let original = artifact.read_bytes()?
  artifact.write("tampered")
  assert native_kit.verify_members(kit, expected) is Err(_)
  artifact.write(original)
  assert native_kit.verify_members(kit, expected)? == staged.manifest
  artifact.chmod(0o755)
  assert native_kit.verify_members(kit, expected) is Err(_)
  artifact.chmod(0o644)
  let extra = fp"{kit}/extra"
  extra.write("unlisted")
  assert native_kit.verify_members(kit, expected) is Err(_)
  extra.remove()
  artifact.remove()
  assert native_kit.verify_members(kit, expected) is Err(_)
  let outside = fp"{root}/outside"
  outside.write(original)
  artifact.symlink(to: outside)
  assert native_kit.verify_members(kit, expected) is Err(_)
}

test test_native_kit_refuses_unavailable_toolchain_before_compile { |ctx|
  let root = test.temp_dir(ctx, name: "native-kit-missing-envelope")?
  let staged = fixture(root)?
  let work = fp"{root}/work"
  work.mkdir()
  let program = fp"{root}/program.xsh"
  let out = fp"{root}/output"
  program.write("print 42\n")
  assert native_kit.compile(staged.kit, staged.expected, program, work, out) is Err(_)
  assert !out.exists(follow_symlinks: false)?
  assert [item.name for item in fs.children(work)?].is_empty()
}

test test_native_cli_partial_kit_options_never_fall_back_to_cargo { |ctx|
  let root = test.temp_dir(ctx, name: "native-kit-cli-refusal")?
  let program = fp"{root}/program.xsh"
  let out = fp"{root}/out"
  program.write("print 42\n")
  let driver = fp"{fs.cwd()?}/dev/main.xsh"
  let result = run.capture --text ${ctx.xsh_bin} $driver -- native $program --out $out --kit-dir $root
  assert !result.status.ok and "native kit requires all five kit options" in result.stderr, result.stderr
  let empty = run.capture --text ${ctx.xsh_bin} $driver -- native $program --out $out --kit-dir ""
  assert !empty.status.ok and "native kit requires all five kit options" in empty.stderr, empty.stderr
  assert !out.exists(follow_symlinks: false)?
}


test test_native_kit_wall_phase_accounting {
  let phases = timing.BuildPhases(initial_verify_ns: 10, package_ns: 20, package_validation_ns: 5, rustc_link_ns: 30,
    final_validation_ns: 7, final_verify_ns: 8)
  assert timing.account(100, phases, 9)? == timing.Timing(total_wall_ns: 100, phases:, publish_ns: 9, residual_ns: 11)
  assert timing.account(89, phases, 9)?.residual_ns == 0
  assert timing.account(88, phases, 9) is Err(_)
  assert timing.account(-1, phases, 9) is Err(_)
  assert timing.account(100, phases, -1) is Err(_)
  assert timing.account(100, {...phases, package_ns: -1}, 9) is Err(_)
  assert timing.account(9223372036854775807, {...phases, rustc_link_ns: 9223372036854775807}, 9) is Err(_)
  assert timing.stamp(false)? == 0
  assert timing.elapsed(false, 987654321)? == 0
}
