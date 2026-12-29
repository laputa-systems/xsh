use libc
use targets

const lock_line = "x86_64-unknown-linux-musl https://example.invalid/a.tar.xz 10 aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"

test test_crabc_is_the_dist_default_and_musl_the_named_fallback {
  assert libc.parse_provider("")? == .Crabc
  assert libc.parse_provider("crabc")? == .Crabc
  assert libc.parse_provider("musl")? == .Musl
  match libc.parse_provider("glibc") {
    Ok(_) => test.fail("an unknown provider was accepted")
    Err(error) => assert error.message == "LibcError.UnknownProvider"
  }
}

test test_darwin_dist_has_no_libc_provider {
  env ({XSH_LIBC: "crabc"}) {
    assert libc.dist_provider(targets.resolve("aarch64-apple-darwin")?)? == null
    assert libc.dist_provider(targets.resolve("aarch64-unknown-linux-musl")?)? == libc.Crabc
  }
  env ({XSH_LIBC: "musl"}) {
    assert libc.dist_provider(targets.resolve("x86_64-unknown-linux-musl")?)? == libc.Musl
  }?
}

test test_repository_lock_pins_one_https_archive_per_linux_target {
  let pins = libc.parse_lock(fp"{fs.cwd()?}/dev/crabc.lock".read_text()?)?
  assert (pins |> map .target |> sort) == ["aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"]
  for pin in pins {
    assert pin.url.starts_with("https://github.com/joshuarli/crabc/releases/download/release-")
    assert pin.url.ends_with(f"/crabc-static-{pin.target}.tar.xz")
    assert pin.size > 0
  }
}

test test_lock_rejects_duplicates_plain_http_and_malformed_digests {
  assert libc.parse_lock(lock_line)?.len() == 1
  for bad in [
    f"{lock_line}\n{lock_line}",
    lock_line.replace("https://", with: "http://"),
    lock_line.replace("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", with: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
    lock_line.replace(" 10 ", with: " 010 "),
    lock_line.replace("x86_64-unknown-linux-musl", with: "x86_64-unknown-linux-gnu"),
    f"{lock_line} extra",
  ] {
    match libc.parse_lock(bad) {
      Ok(_) => test.fail(f"accepted {bad}")
      Err(error) => assert error.message == "LibcError.InvalidLock"
    }
  }
}

test test_crabc_environment_moves_the_target_link_and_c_headers_to_the_product {
  let x86 = targets.resolve("x86_64-unknown-linux-musl")?
  let base = targets.distribution_env(x86, "", "--target=x86_64-unknown-linux-musl -I/usr/include", "27.0")?
  let selected = libc.crabc_environment(x86, base, "/opt/crabc", "/work", "rust-lld")?.require(Map[Str])?
  assert selected["CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER"] == "/work/dev/crabc-linker.sh"
  assert selected["CC_x86_64_unknown_linux_musl"] == "/work/dev/crabc-cc.sh"
  assert selected["CFLAGS_x86_64_unknown_linux_musl"] == "-march=x86-64-v3"
  assert selected["XSH_CRABC"] == "/opt/crabc"
  assert selected["CARGO_HOST_LINKER"] == "rust-lld"
  assert selected["CARGO_TARGET_APPLIES_TO_HOST"] == "false"
  let rustflags = selected["CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"]
  assert rustflags.starts_with(base.require(Map[Str])?["CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"])
  assert rustflags.ends_with("--cfg=rustix_use_libc -C link-self-contained=no")

  let portable = targets.portable(x86)?
  let portable_base = targets.distribution_env(portable, "", "", "27.0")?
  let portable_selected = libc.crabc_environment(portable, portable_base, "/opt/crabc", "/work", "rust-lld")?.require(Map[Str])?
  assert portable_selected["CFLAGS_x86_64_unknown_linux_musl"] == "-march=x86-64"

  let arm = targets.resolve("aarch64-unknown-linux-musl")?
  let arm_base = targets.distribution_env(arm, "", "", "27.0")?
  let arm_selected = libc.crabc_environment(arm, arm_base, "/opt/crabc", "/work", "rust-lld")?.require(Map[Str])?
  assert arm_selected["CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"].ends_with("-C link-self-contained=no -C link-arg=-static-pie")
  assert arm_selected["CFLAGS_aarch64_unknown_linux_musl"] == "-march=armv8-a+crypto"
}

test test_trace_admits_only_cargo_outputs_and_the_crabc_product {
  let lib = "/opt/crabc/sysroot/usr/lib"
  let linked = [
    f"trace: {lib}/rcrt1.o",
    f"trace: {lib}/crti.o",
    "trace: /work/target/x86_64-unknown-linux-musl/dist/build/xsh/0/out/xsh.cgu.0.rcgu.o",
    f"trace: {lib}/libc.a(fopen.o)",
    "trace: /opt/crabc/unwind/libcrabc-unwind.a(crabc-unwind.o)",
    f"trace: {lib}/crtn.o",
  ].join("\n")
  assert libc.trace_problems(linked, "/opt/crabc", "/work/target") == []

  let musl = linked.replace(f"{lib}/libc.a(fopen.o)", with: "/usr/lib/libc.a(fopen.o)")
  assert libc.trace_problems(musl, "/opt/crabc", "/work/target") == [
    "input outside the Crabc product and Cargo target: /usr/lib/libc.a(fopen.o)",
    "no input from /opt/crabc/sysroot/usr/lib/libc.a",
  ]
  let self_contained = linked.replace(f"{lib}/rcrt1.o", with: "/root/.rustup/toolchains/n/lib/rustlib/x86_64-unknown-linux-musl/lib/self-contained/rcrt1.o")
  assert libc.trace_problems(self_contained, "/opt/crabc", "/work/target").len() == 2
}
