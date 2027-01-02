use ci_container as ci

pure inputs() -> ci.HostInputs {
  {
    root: p"/checkout",
    store: p"/runner/forge-store",
    kache: null,
    forge: p"/runner/forge",
    settings: ["FORGE_NO_LLVM_FALLBACK=1"],
    python: p"/runner/python",
    xsh: p"/runner/xsh-cache/digest",
    image: "pinned-image",
    test_part: "native",
    test_shard: "2/3",
  }
}

pure has_pair(argv: List[Str], flag: Str, value: Str) -> Bool {
  ! [index for index in range(argv.len() - 1) |> where argv[.] == flag and argv[. + 1] == value].is_empty()
}

test test_native_profile_separate_pinned_unprivileged_scope {
  let target = ci.native_target("x86_64-unknown-linux-musl")?
  let argv = ci.host_argv(ci.NativeProfile, inputs(), target)
  assert "--privileged" not in argv
  assert has_pair(argv, "--platform", "linux/amd64")
  assert has_pair(argv, "-e", "XSH_SOURCE_REVISION")
  assert has_pair(argv, "-e", "FORGE_NO_LLVM_FALLBACK=1")
  assert has_pair(argv, "-e", "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS=-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol")
  assert has_pair(argv, "-e", "GIT_CONFIG_COUNT=1")
  assert has_pair(argv, "-e", "GIT_CONFIG_KEY_0=safe.directory")
  assert has_pair(argv, "-e", f"GIT_CONFIG_VALUE_0={ci.CONTAINER_ROOT}")
  assert !has_pair(argv, "-e", "GIT_CONFIG_COUNT=2")
  assert !has_pair(argv, "-e", "GIT_CONFIG_KEY_1=safe.directory")
  assert ci.host_suite(["native-profile"])? == .NativeProfile
  assert ci.container_suite(["--native-profile-container"])? == .NativeProfile
  assert argv[-5..] == ["pinned-image", "/opt/xsh/xsh", "dev/ci_container.xsh", "--", "--native-profile-container"]
  assert ci.container_commands(ci.NativeProfile, target) == [
    ["cp", "-RP", "/opt/forge-install", "/opt/forge"],
    ["/opt/xsh/xsh", "dev/ci_native_profile_container.xsh", "--", "x86_64-unknown-linux-musl"],
  ]
  for suite in [ci.NativeProgram, ci.NativeRatchets] {
    let unchanged = ci.host_argv(suite, inputs(), target)
    assert !has_pair(unchanged, "-e", "GIT_CONFIG_COUNT=1")
    assert has_pair(unchanged, "-e", "GIT_CONFIG_COUNT=2")
    let scope = if suite == .NativeProgram { "correctness" } else { "ratchets" }
    assert ci.container_commands(suite, target) == [
      ["cp", "-RP", "/opt/forge-install", "/opt/forge"],
      ["/opt/xsh/xsh", "dev/ci_native_program_container.xsh", "--", scope, "x86_64-unknown-linux-musl"],
    ]
  }
}
