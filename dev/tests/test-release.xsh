use fixtures
use release
use stage as stages
use targets

const tag = "release-fixture"

const receipt_revision = "0123456789abcdef0123456789abcdef01234567"
const receipt_tag = "release-0123456789abcdef0123456789abcdef01234567"
const receipt_arm_commit = "1111111111111111111111111111111111111111"
const receipt_x86_commit = "2222222222222222222222222222222222222222"
const receipt_arm_sha256 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
const receipt_x86_sha256 = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"

const darwin_cargo = """set -eu
test "$*" = "dev test macos --ci --target aarch64-apple-darwin"
test "$(cd "$TMPDIR" && pwd -P)" = "$TMPDIR"
timeout
printf '%s\\n' "$(command -v timeout)" > "$RESULT"
"""

type Asset = {name: Str, payload: Str}

proc fake_tool(directory: Path, name: Str, body: Str) [fs, error] {
  fp"{directory}/{name}".write(f"#!/bin/sh\n{body}\n", mode: 0o755)
}

proc runner_fixture(root: Path) [fs, error] -> Result[Path, Error] {
  let tools = fp"{root}/fixture-bin"
  tools.mkdir()
  tools
}

test test_platform_archives_are_deterministic_executable_and_listed_for_sha256sum { |ctx|
  let dist = test.temp_dir(ctx, name: "release-archive")?
  var originals: List[Asset] = [
    {name: f"core-{tag}.tar.xz", payload: "core"},
    {name: f"core-{tag}.sha256", payload: "sidecar"},
  ]
  for triple in targets.release_triples {
    let suffix = targets.release_suffix(triple)?
    for product in targets.programs {
      let name = f"{product}-{tag}-{suffix}"
      originals += [{name: name, payload: name}, {name: f"{name}.sha256", payload: "sidecar"}]
    }
  }

  for asset in originals {
    fp"{dist}/{asset.name}".write(asset.payload)
  }

  release.package_archives(dist, tag)

  var expected_sums = ""
  for triple in targets.release_triples {
    let suffix = targets.release_suffix(triple)?
    let archive_path = fp"{dist}/xsh-{tag}-{triple}.tar.xz"
    let members = archive.list(archive_path, .Tar, compression: .Xz)? |> collect()
    assert [member.path.display() for member in members] == ["xsh", "xshi", "xsht"], f"{triple} members"
    for member in members {
      if member.path == p"xshi" {
        assert member.kind == .Symlink and member.mode == 0o777, f"{member.path} kind and mode"
      } else {
        assert member.kind == .File and member.mode == 0o755, f"{member.path} kind and mode"
      }
      assert member.uid == 0 and member.gid == 0, f"{member.path} owner"
      assert member.modified == 0, f"{member.path} mtime"
    }

    let extracted = test.temp_dir(ctx, name: f"release-archive-{triple}")?
    archive.extract(archive_path, fp"{extracted}/out", .Tar, compression: .Xz)
    for member in members {
      let product = member.path.display()
      let program = if product == "xshi" { "xsh" } else { product }
      assert fp"{extracted}/out/{product}".read_text()? == f"{program}-{tag}-{suffix}", f"{triple} {product} content"
    }

    expected_sums += f"{hash.sha256(archive_path)?.hex()}  xsh-{tag}-{triple}.tar.xz\n"
  }

  assert fp"{dist}/SHA256SUMS".read_text()? == expected_sums
  if process.which("sha256sum") is Ok(_) {
    cd (dist) {
      run sha256sum -c SHA256SUMS
    }
  }

  for asset in originals {
    assert fp"{dist}/{asset.name}".read_text()? == asset.payload, f"{asset.name} changed"
  }
}

test test_archives_are_byte_identical_for_the_same_inputs { |ctx|
  let first = test.temp_dir(ctx, name: "release-archive-first")?
  let second = test.temp_dir(ctx, name: "release-archive-second")?
  for dist in [first, second] {
    for triple in targets.release_triples {
      let suffix = targets.release_suffix(triple)?
      for product in targets.programs {
        fp"{dist}/{product}-{tag}-{suffix}".write(f"{product}-{suffix}")
      }
    }

    release.package_archives(dist, tag)
  }

  assert fp"{first}/SHA256SUMS".read_text()? == fp"{second}/SHA256SUMS".read_text()?
}

test test_linux_subset_and_full_release_list_the_same_linux_archives { |ctx|
  let subset = test.temp_dir(ctx, name: "linux-published")?
  let full = test.temp_dir(ctx, name: "release-full")?
  # The early publish workflow passes x86-64 first.
  let linux = ["x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"]
  for triple in targets.release_triples {
    let suffix = targets.release_suffix(triple)?
    for product in targets.programs {
      let name = f"{product}-{tag}-{suffix}"
      fp"{full}/{name}".write(name)
      if triple in linux { fp"{subset}/{name}".write(name) }
    }
  }

  release.package_archives(subset, tag, linux)
  release.package_archives(full, tag)
  for triple in linux {
    let name = f"xsh-{tag}-{triple}.tar.xz"
    assert fp"{subset}/{name}".read_bytes()? == fp"{full}/{name}".read_bytes()?
  }

  let full_sums = fp"{full}/SHA256SUMS".read_lines()?
  let linux_sums = [line for line in full_sums if ! line.ends_with("-aarch64-apple-darwin.tar.xz")]
  assert linux_sums.len() == linux.len()
  assert fp"{subset}/SHA256SUMS".read_text()? == linux_sums.join("\n") + "\n"
}

test test_archives_need_a_release_tag_and_every_product { |ctx|
  let dist = test.temp_dir(ctx, name: "release-archive-incomplete")?
  match release.package_archives(dist, " ") {
    Ok(_) => test.fail("an empty tag was accepted")
    Err(stages.StageError.Failed {detail, ..}) => assert detail == "missing release tag"
    Err(error) => test.fail(error.message)
  }

  match release.package_archives(dist, tag) {
    Ok(_) => test.fail("archives were built without products")
    Err(_) => {}
  }

  assert ! fp"{dist}/SHA256SUMS".exists()?
}

test test_a_target_subset_validates_and_archives_only_those_targets { |ctx|
  let dist = test.temp_dir(ctx, name: "release-subset")?
  let linux = ["aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"]
  for triple in linux {
    let suffix = targets.release_suffix(triple)?
    for product in targets.programs {
      let artifact = fp"{dist}/{product}-{tag}-{suffix}"
      artifact.write(f"{product}-{suffix}", mode: 0o755)
      fp"{artifact}.sha256".write(release.checksum_line(artifact)?)
    }
  }

  release.package_archives(dist, tag, linux)
  let sums = fp"{dist}/SHA256SUMS".read_text()?
  assert [line.split("  ")[1] for line in sums.lines()] == [f"xsh-{tag}-{triple}.tar.xz" for triple in linux]
  assert ! fp"{dist}/xsh-{tag}-aarch64-apple-darwin.tar.xz".exists()?

  match release.package_archives(dist, tag) {
    Ok(_) => test.fail("the full archive set was built without Darwin products")
    Err(_) => {}
  }
}

test test_darwin_assets_join_a_release_only_if_its_linux_archives_stay_the_same { |ctx|
  let root = test.temp_dir(ctx, name: "release-darwin")?
  let tools = runner_fixture(root)?
  let store = fp"{root}/published"
  let log = fp"{root}/calls"
  store.mkdir()
  let lifecycle = {...fixtures.linux_aarch64_context(root)?, artifact_dir: fp"{root}/dist"}
  lifecycle.artifact_dir.mkdir()
  let darwin = "aarch64-apple-darwin"
  let linux = [triple for triple in targets.release_triples if triple != darwin]
  for triple in targets.release_triples {
    let suffix = targets.release_suffix(triple)?
    for product in targets.programs {
      let artifact = fp"{if triple == darwin { lifecycle.artifact_dir } else { store }}/{product}-{tag}-{suffix}"
      artifact.write(f"{product}-{suffix}", mode: 0o755)
      fp"{artifact}.sha256".write(release.checksum_line(artifact)?)
    }
  }
  release.package_archives(store, tag, linux)
  fake_tool(tools, "gh", r"""case "$*" in
  *"--output -"*) cat "$STORE/SHA256SUMS" ;;
  "release download"*) cp "$STORE"/*-linux-musl "$STORE"/*-linux-musl.sha256 "$DIST" ;;
  *) printf '%s\n' "$*" >> "$LOG" ;;
esac""")
  let path = f"{tools}:{env.get("PATH")?}"

  env ({PATH: path, STORE: store.display(), DIST: lifecycle.artifact_dir.display(), LOG: log.display()}) {
    release.add_darwin(lifecycle, tag, "owner/repository")
    let calls = log.read_lines()?.collect()
    assert calls.len() == 2
    assert calls[0].starts_with(f"release upload {tag} --repo owner/repository --clobber ")
    let uploaded = [fp"{word}".name for word in calls[0].split(" ") |> drop(6)]
    let suffix = targets.release_suffix(darwin)?
    let programs = collect {
      for product in targets.programs {
        yield @[f"{product}-{tag}-{suffix}", f"{product}-{tag}-{suffix}.sha256"]
      }
    }
    assert uploaded == [@programs, f"xsh-{tag}-{darwin}.tar.xz", "SHA256SUMS"], f"{calls[0]}"
    assert calls[1].starts_with(f"release edit {tag} ")

    log.write("")
    let sums = fp"{store}/SHA256SUMS"
    sums.write(rx"^[0-9a-f]{64}".replace(sums.read_text()?, with: "0".repeat(64)?))
    for name in [f"xsh-{tag}-{triple}.tar.xz" for triple in targets.release_triples] {
      fp"{lifecycle.artifact_dir}/{name}".remove()
    }
    fp"{lifecycle.artifact_dir}/SHA256SUMS".remove()
    match release.add_darwin(lifecycle, tag, "owner/repository") {
      Ok(_) => test.fail("a changed Linux archive was accepted")
      Err(stages.StageError.Failed {detail: detail}) => assert "Linux archives" in detail, detail
      Err(cause) => test.fail(cause.message)
    }
    assert log.read_text()? == ""
  }
}

test test_linux_runner_relaxes_apparmor_only_when_the_kernel_has_it { |ctx|
  for present in [false, true] {
    let root = test.temp_dir(ctx, name: f"linux-runner-{present}")?
    let tools = runner_fixture(root)?
    let log = fp"{root}/calls"
    let flag = fp"{root}/apparmor_restrict_unprivileged_userns"
    flag.write("1\n") when present
    fake_tool(tools, "sudo", "echo \"sudo $*\" >> \"$LOG\"")
    fake_tool(tools, "cargo", r"""echo "cargo $* DIST_PROFILE=${DIST_PROFILE-}" >> "$LOG" """)
    let lifecycle = fixtures.linux_aarch64_context(root)?

    env ({PATH: tools.display(), LOG: log.display()}) {
      release.test_runner_linux(lifecycle, apparmor_flag: flag)
    }

    let cargo = "cargo dev test linux --ci --target aarch64-unknown-linux-musl DIST_PROFILE=dist"
    let sudo = "sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0"
    let expected = if present { [sudo, cargo] } else { [cargo] }
    assert log.read_text()?.trim().split("\n") == expected, f"apparmor present: {present}"
  }
}

test test_linux_runner_stops_before_the_suite_when_sysctl_fails { |ctx|
  let root = test.temp_dir(ctx, name: "linux-runner-sysctl-failure")?
  let tools = runner_fixture(root)?
  let flag = fp"{root}/apparmor_restrict_unprivileged_userns"
  flag.write("1\n")
  fake_tool(tools, "sudo", "exit 1")
  fake_tool(tools, "cargo", "echo ran >> \"$LOG\"")
  let lifecycle = fixtures.linux_aarch64_context(root)?

  let outcome = env ({PATH: tools.display(), LOG: fp"{root}/calls".display()}) {
    release.test_runner_linux(lifecycle, apparmor_flag: flag)
  }?
  assert outcome is Err(_)
  assert ! fp"{root}/calls".exists()?
}

test test_darwin_runner_links_gtimeout_as_timeout_below_the_resolved_scratch { |ctx|
  let root = test.temp_dir(ctx, name: "darwin-runner-gtimeout")?
  let tools = runner_fixture(root)?
  let result = fp"{root}/observed-timeout"
  fake_tool(tools, "gtimeout", "echo gtimeout >> \"$RESULT.gtimeout\"")
  fake_tool(tools, "cargo", darwin_cargo)
  let lifecycle = fixtures.darwin_context(root)?

  env ({PATH: tools.display(), RESULT: result.display()}) {
    release.test_runner_darwin(lifecycle)
  }

  let scratch = fp"{root}/.work/tmp".resolve()?
  let shim = fp"{result.read_text()?.trim()}"
  assert shim.name() == "timeout"
  assert shim.parent().parent() == scratch, f"{shim} is not below {scratch}"
  assert fp"{result}.gtimeout".read_text()?.trim() == "gtimeout"
}

test test_darwin_runner_keeps_a_timeout_the_host_already_has { |ctx|
  let root = test.temp_dir(ctx, name: "darwin-runner-native-timeout")?
  let tools = runner_fixture(root)?
  let result = fp"{root}/observed-timeout"
  fake_tool(tools, "timeout", "exit 0")
  fake_tool(tools, "brew", "echo unexpected >> \"$RESULT.brew\"")
  fake_tool(tools, "cargo", darwin_cargo)
  let lifecycle = fixtures.darwin_context(root)?

  env ({PATH: tools.display(), RESULT: result.display()}) {
    release.test_runner_darwin(lifecycle)
  }

  assert result.read_text()?.trim() == fp"{tools}/timeout".display()
  assert ! fp"{result}.brew".exists()?
}

test test_darwin_runner_installs_coreutils_when_gtimeout_is_missing { |ctx|
  let root = test.temp_dir(ctx, name: "darwin-runner-brew")?
  let tools = runner_fixture(root)?
  let result = fp"{root}/observed-timeout"
  fake_tool(
    tools,
    "brew",
    """test "$*" = "install coreutils"
printf '#!/bin/sh\\nexit 0\\n' > "$TOOLS/gtimeout"
/bin/chmod 755 "$TOOLS/gtimeout"
""",
  )
  fake_tool(tools, "cargo", darwin_cargo)
  let lifecycle = fixtures.darwin_context(root)?

  env ({PATH: tools.display(), RESULT: result.display(), TOOLS: tools.display()}) {
    release.test_runner_darwin(lifecycle)
  }

  assert fp"{tools}/gtimeout".exists()?
  assert fp"{result.read_text()?.trim()}".name() == "timeout"
}

test test_darwin_runner_fails_when_coreutils_still_lack_gtimeout { |ctx|
  let root = test.temp_dir(ctx, name: "darwin-runner-brew-without-gtimeout")?
  let tools = runner_fixture(root)?
  fake_tool(tools, "brew", "exit 0")
  fake_tool(tools, "cargo", "echo ran >> \"$RESULT\"")
  let lifecycle = fixtures.darwin_context(root)?

  let outcome = env ({PATH: tools.display(), RESULT: fp"{root}/ran".display()}) {
    release.test_runner_darwin(lifecycle)
  }?
  match outcome {
    Ok(_) => test.fail("the suite ran without GNU timeout")
    Err(stages.StageError.Failed {detail, ..}) => assert "GNU timeout is missing" in detail, detail
    Err(error) => test.fail(error.message)
  }

  assert ! fp"{root}/ran".exists()?
}

type ReceiptMember = {member: Str, size: Int, sha256: Str}

type ReceiptTarget = {
  target: Str,
  crabc_release: Str,
  crabc_commit: Str,
  archive_url: Str,
  archive_size: Int,
  archive_sha256: Str,
  libc_member_count: Int,
  libc_members: List[ReceiptMember],
  xsh_source_revision: Str,
  xsh_binary_sha256: Str,
  xsht_binary_sha256: Str,
}

type ReceiptDocument = {schema_version: Int, targets: List[ReceiptTarget]}

type ReceiptFixture = {repo: Path, dist: Path, cache: Path}

# Writes a minimal extracted Crabc product for `sha256` whose `libc.a` holds `members`.
proc fake_crabc_product(cache: Path, sha256: Str, members: List[fixtures.ArMember]) [fs, error] {
  let product = fp"{cache}/laputa-tools/crabc/{sha256}"
  fp"{product}/sysroot/usr/lib/libc.a".parent().mkdir()
  fp"{product}/sysroot/usr/lib/libc.a".write(fixtures.ar_archive(members))
  for relative in ["sysroot/share/crabc/manifest.json", "sysroot/usr/include/stdio.h", "sysroot/usr/lib/rcrt1.o",
                   "sysroot/usr/lib/crti.o", "sysroot/usr/lib/crtn.o", "sysroot/usr/lib/libcrabc-builtins.a",
                   "unwind/libcrabc-unwind.a"] {
    fp"{product}/{relative}".parent().mkdir()
    fp"{product}/{relative}".write("{}\n")
  }
}

proc receipt_fixture(ctx: TestContext, name: Str) [fs, error] -> Result[ReceiptFixture, Error] {
  let root = test.temp_dir(ctx, name:)?
  let repo = fp"{root}/repo"
  let dist = fp"{repo}/dist"
  let cache = fp"{root}/cache"
  dist.mkdir()
  fp"{repo}/dev".mkdir()
  fp"{repo}/dev/crabc.lock".write(
    f"aarch64-unknown-linux-musl https://github.com/joshuarli/crabc/releases/download/release-{receipt_arm_commit}/crabc-static-aarch64-unknown-linux-musl.tar.xz 11 {receipt_arm_sha256} {receipt_arm_commit}\n" +
    f"x86_64-unknown-linux-musl https://github.com/joshuarli/crabc/releases/download/release-{receipt_x86_commit}/crabc-static-x86_64-unknown-linux-musl.tar.xz 12 {receipt_x86_sha256} {receipt_x86_commit}\n",
  )
  {repo: repo, dist: dist, cache: cache}
}

test test_release_receipts_record_both_linux_crabc_sysroots_deterministically { |ctx|
  let fixture = receipt_fixture(ctx, "release-receipts")?
  fake_crabc_product(fixture.cache, receipt_arm_sha256, [
    {name: "z-arm.o", body: "arm-last"},
    {name: "a-very-long-arm-member.o", body: "arm-first"},
    {name: "a-arm.o", body: "arm-mid"},
  ])
  fake_crabc_product(fixture.cache, receipt_x86_sha256, [
    {name: "z-x86.o", body: "x86-last"},
    {name: "a-very-long-x86-member.o", body: "x86-first"},
  ])
  for entry in [
    {suffix: "aarch64-linux-musl", commit: receipt_arm_commit, sha256: receipt_arm_sha256},
    {suffix: "x86_64-linux-musl", commit: receipt_x86_commit, sha256: receipt_x86_sha256},
  ] {
    let marker = f"{receipt_revision} crabc {entry.commit} sysroot {entry.sha256}"
    fp"{fixture.dist}/xsh-{receipt_tag}-{entry.suffix}".write(f"xsh {marker}\n")
    fp"{fixture.dist}/xsht-{receipt_tag}-{entry.suffix}".write(f"xsht {marker}\n")
  }

  let release_ctx = fixtures.linux_context(fixture.repo)?
  env ({XDG_CACHE_HOME: fixture.cache.display(), XSH_CRABC: "", XSH_CRABC_COMMIT: "", XSH_CRABC_SYSROOT_SHA256: ""}) {
    release.write_crabc_receipts(release_ctx, receipt_tag)
  }

  let receipt_path = fp"{fixture.dist}/{release.receipts_artifact}"
  let text = receipt_path.read_text()?
  let document = json.decode(text)?.require(ReceiptDocument)?
  assert document.schema_version == 1
  assert [target.target for target in document.targets] == ["aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"]

  let arm = document.targets[0]
  assert arm.crabc_release == f"release-{receipt_arm_commit}"
  assert arm.crabc_commit == receipt_arm_commit
  assert arm.archive_url == f"https://github.com/joshuarli/crabc/releases/download/release-{receipt_arm_commit}/crabc-static-aarch64-unknown-linux-musl.tar.xz"
  assert arm.archive_size == 11 and arm.archive_sha256 == receipt_arm_sha256
  assert arm.libc_member_count == 3
  assert [member.member for member in arm.libc_members] == ["a-arm.o", "a-very-long-arm-member.o", "z-arm.o"]
  assert [member.size for member in arm.libc_members] == [7, 9, 8]
  assert arm.libc_members[1].sha256 == hash.sha256(bytes.from_text("arm-first")).hex()
  assert arm.xsh_source_revision == receipt_revision
  assert arm.xsh_binary_sha256 == hash.sha256(fp"{fixture.dist}/xsh-{receipt_tag}-aarch64-linux-musl").hex()
  assert arm.xsht_binary_sha256 == hash.sha256(fp"{fixture.dist}/xsht-{receipt_tag}-aarch64-linux-musl").hex()

  let x86 = document.targets[1]
  assert x86.crabc_commit == receipt_x86_commit
  assert x86.archive_size == 12 and x86.archive_sha256 == receipt_x86_sha256
  assert x86.libc_member_count == 2
  assert [member.member for member in x86.libc_members] == ["a-very-long-x86-member.o", "z-x86.o"]
  assert [member.size for member in x86.libc_members] == [9, 8]
  assert x86.libc_members[0].sha256 == hash.sha256(bytes.from_text("x86-first")).hex()
  assert x86.xsh_binary_sha256 == hash.sha256(fp"{fixture.dist}/xsh-{receipt_tag}-x86_64-linux-musl").hex()
  assert x86.xsht_binary_sha256 == hash.sha256(fp"{fixture.dist}/xsht-{receipt_tag}-x86_64-linux-musl").hex()

  # The target argument order does not change the document.
  env ({XDG_CACHE_HOME: fixture.cache.display(), XSH_CRABC: "", XSH_CRABC_COMMIT: "", XSH_CRABC_SYSROOT_SHA256: ""}) {
    release.write_crabc_receipts(release_ctx, receipt_tag, ["x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"])
  }
  assert receipt_path.read_text()? == text
}

test test_release_receipts_refuse_a_product_without_the_build_info_marker { |ctx|
  let fixture = receipt_fixture(ctx, "release-receipts-marker")?
  fake_crabc_product(fixture.cache, receipt_arm_sha256, [{name: "a-arm.o", body: "arm-first"}])
  let marker = f"{receipt_revision} crabc {receipt_arm_commit} sysroot {receipt_arm_sha256}"
  fp"{fixture.dist}/xsh-{receipt_tag}-aarch64-linux-musl".write(f"xsh {marker}\n")
  fp"{fixture.dist}/xsht-{receipt_tag}-aarch64-linux-musl".write("xsht without the marker\n")
  let release_ctx = fixtures.linux_context(fixture.repo)?

  let outcome = env ({XDG_CACHE_HOME: fixture.cache.display(), XSH_CRABC: "", XSH_CRABC_COMMIT: "", XSH_CRABC_SYSROOT_SHA256: ""}) {
    release.write_crabc_receipts(release_ctx, receipt_tag, ["aarch64-unknown-linux-musl"])
  }?
  match outcome {
    Ok(_) => test.fail("a product without the build-info marker produced a receipt")
    Err(stages.StageError.Failed {detail, ..}) => {
      assert "xsht-release-0123456789abcdef0123456789abcdef01234567-aarch64-linux-musl" in detail, detail
      assert f"does not carry build-info marker {receipt_revision}" in detail, detail
    }
    Err(error) => test.fail(error.message)
  }
  assert ! fp"{fixture.dist}/{release.receipts_artifact}".exists()?

  for invalid in ["release-fixture", "release-0123456789abcdef0123456789abcdef0123456"] {
    match release.write_crabc_receipts(release_ctx, invalid, ["aarch64-unknown-linux-musl"]) {
      Ok(_) => test.fail(f"{invalid} produced a receipt")
      Err(stages.StageError.Failed {detail, ..}) => assert "names no source revision" in detail or "does not name 40 lowercase hex digits" in detail, detail
      Err(error) => test.fail(error.message)
    }
  }
  match release.write_crabc_receipts(release_ctx, receipt_tag, ["aarch64-apple-darwin"]) {
    Ok(_) => test.fail("a Darwin target produced a Crabc receipt")
    Err(stages.StageError.Failed {detail, ..}) => assert detail == "only Linux musl targets link a Crabc sysroot", detail
    Err(error) => test.fail(error.message)
  }
}
