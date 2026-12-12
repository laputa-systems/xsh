use fixtures
use release
use stage as stages
use targets

const tag = "release-fixture"

const report_script = "print \"ok\"\n"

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
    for product in targets.products {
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
      assert member.kind == .File, f"{member.path} kind"
      assert member.mode == 0o755, f"{member.path} mode"
      assert member.uid == 0 and member.gid == 0, f"{member.path} owner"
      assert member.modified == 0, f"{member.path} mtime"
    }

    let extracted = test.temp_dir(ctx, name: f"release-archive-{triple}")?
    archive.extract(archive_path, fp"{extracted}/out", .Tar, compression: .Xz)
    for member in members {
      let product = member.path.display()
      assert fp"{extracted}/out/{product}".read_text()? == f"{product}-{tag}-{suffix}", f"{triple} {product} content"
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
      for product in targets.products {
        fp"{dist}/{product}-{tag}-{suffix}".write(f"{product}-{suffix}")
      }
    }

    release.package_archives(dist, tag)
  }

  assert fp"{first}/SHA256SUMS".read_text()? == fp"{second}/SHA256SUMS".read_text()?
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

test test_linux_runner_relaxes_apparmor_only_when_the_kernel_has_it { |ctx|
  for present in [false, true] {
    let root = test.temp_dir(ctx, name: f"linux-runner-{present}")?
    let tools = runner_fixture(root)?
    let log = fp"{root}/calls"
    let flag = fp"{root}/apparmor_restrict_unprivileged_userns"
    flag.write("1\n") when present
    fake_tool(tools, "sudo", "echo \"sudo $*\" >> \"$LOG\"")
    fake_tool(tools, "cargo", "echo \"cargo $*\" >> \"$LOG\"")
    let lifecycle = fixtures.linux_aarch64_context(root)?

    env ({PATH: tools.display(), LOG: log.display()}) {
      release.test_runner_linux(lifecycle, apparmor_flag: flag)
    }

    let cargo = "cargo dev test linux --ci --target aarch64-unknown-linux-musl"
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

type TarMember = {name: Str, mode: Int, flag: Str, link: Str, content: Str}

pure octal(value: Int, width: Int) -> Str {
  var digits = ""
  var rest = value
  while rest > 0 {
    digits = f"{rest % 8}{digits}"
    rest = rest / 8
  }

  var padded = digits
  for _ in range(width - digits.byte_len()) {
    padded = "0" + padded
  }

  padded
}

pure tar_field(text: Str, width: Int) -> Result[Bytes, Error] {
  bytes.concat([bytes.from_text(text), bytes.zero(width - text.byte_len())?])
}

pure tar_header(member: TarMember, checksum: Str) -> Result[Bytes, Error] {
  bytes.concat([
    tar_field(member.name, 100)?,
    tar_field(octal(member.mode, 7), 8)?,
    tar_field("0000000", 8)?,
    tar_field("0000000", 8)?,
    tar_field(octal(member.content.byte_len(), 11), 12)?,
    tar_field(octal(0, 11), 12)?,
    bytes.from_text(checksum),
    bytes.from_text(member.flag),
    tar_field(member.link, 100)?,
    tar_field("ustar", 6)?,
    bytes.from_text("00"),
    bytes.zero(32 + 32 + 8 + 8 + 155 + 12)?,
  ])
}

# Writes a ustar archive byte by byte, because archive.create cannot write a
# duplicate, setuid or type-bit member and tar options differ between GNU and
# BusyBox.
proc write_core_tar(directory: Path, label: Str, members: List[TarMember]) [fs, error] -> Result[Path, Error] {
  let blocks = collect {
    for member in members {
      let blank = tar_header(member, "        ")?
      var sum = 0
      for index in range(blank.len()) {
        sum += blank.byte_at(index) ?? 0
      }

      yield tar_header(member, f"{octal(sum, 6)}\u{0} ")?
      yield bytes.from_text(member.content)
      let tail = member.content.byte_len() % 512
      yield bytes.zero(512 - tail)? when tail != 0
    }

    yield bytes.zero(1024)?
  }
  let tar = fp"{directory}/{label}.tar"
  tar.write(bytes.concat(blocks))
  let compressed = fp"{directory}/{label}.tar.xz"
  archive.compress(tar, compressed, .Xz)
  compressed
}

pure regular(mode: Int) -> TarMember {
  {name: "core/report", mode: mode, flag: "0", link: "", content: report_script}
}

pure report_entry() -> release.CoreEntry {
  release.CoreEntry("core/report", bytes.from_text(report_script), 0o755)
}

test test_copied_smoke_sidecar_is_the_release_checksum_line { |ctx|
  let dist = test.temp_dir(ctx, name: "copied-smoke-sidecar")?
  let core_archive = fp"{dist}/core-local.tar.xz"
  core_archive.write("archive")
  let sidecar = fp"{dist}/core-local.sha256"
  let digest = hash.sha256(core_archive)?.hex()

  sidecar.write(release.checksum_line(core_archive)?)
  release.validate_core_sidecar(core_archive)

  for stale in [f"{digest}  dist/core-local.tar.xz\n", f"{digest}  core-other.tar.xz\n", "0  core-local.tar.xz\n"] {
    sidecar.write(stale)
    match release.validate_core_sidecar(core_archive) {
      Ok(_) => test.fail(f"accepted sidecar {stale}")
      Err(release.CopiedProductError.Rejected {message, ..}) => assert "disagrees" in message, message
      Err(error) => test.fail(error.message)
    }
  }

  sidecar.remove()
  assert release.validate_core_sidecar(core_archive) is Err(release.CopiedProductError.Rejected {..})
}

test test_expected_core_entries_follow_core_package_paths_and_add_the_applet_manifest { |ctx|
  let root = test.temp_dir(ctx, name: "copied-smoke-entries")?
  for name in ["top.xsh", "bin/report.xsh-helper.xsh", "lib/tests/helper.xsh", "tests/ignored.xsh"] {
    let source = fp"{root}/core/{name}"
    source.parent().mkdir()
    source.write(f"print \"{name}\"\n")
  }

  let lifecycle = fixtures.linux_context(root)?
  let entries = release.expected_core_entries(lifecycle)?
  let observed = [f"{entry.name} {entry.mode}" for entry in entries]
  assert observed == [
    f"core/bin/report.xsh-helper {0o755}",
    f"core/lib/tests/helper.xsh {0o644}",
    f"core/top {0o755}",
    f"core/applets.json {0o644}",
  ], observed.join(", ")
  assert entries[0].content == bytes.from_text("print \"bin/report.xsh-helper.xsh\"\n")
  assert entries[3].content == bytes.from_text(release.applet_manifest(lifecycle)?)
}

test test_core_archive_accepts_an_exact_regular_member_with_or_without_type_bits { |ctx|
  let directory = test.temp_dir(ctx, name: "copied-smoke-regular")?
  for mode in [0o755, 0o100755] {
    let core_archive = write_core_tar(directory, f"valid-{mode}", [regular(mode)])?
    let listed = archive.list(core_archive, .Tar, compression: .Xz)? |> collect()
    assert listed.len() == 1 and listed[0].mode == mode, f"listed mode for {mode}"
    let dest = fp"{directory}/out-{mode}"
    release.validate_core_archive(core_archive, [report_entry()], dest)
    assert fp"{dest}/core/report".read_text()? == report_script, f"mode {mode}"
  }
}

test test_core_archive_rejects_duplicate_nonfile_special_mode_and_changed_members { |ctx|
  let directory = test.temp_dir(ctx, name: "copied-smoke-rejected")?
  let alias = TarMember(name: "core/alias", mode: 0o777, flag: "2", link: "report", content: "")
  let reasons: Map[Str] = {
    duplicate: "duplicate member",
    symlink: "non-file member",
    setuid: "mode differs",
    writable: "mode differs",
    changed: "content or executable mode differs",
    unexpected: "source mismatch: core/extra",
    missing: "source mismatch: core/other, core/report",
  }
  let cases: Map[List[TarMember]] = {
    duplicate: [regular(0o755), regular(0o755)],
    symlink: [regular(0o755), alias],
    setuid: [regular(0o4755)],
    writable: [regular(0o775)],
    changed: [{...regular(0o755), content: "print \"no\"\n"}],
    unexpected: [regular(0o755), {...regular(0o644), name: "core/extra"}],
    missing: [{...regular(0o755), name: "core/other"}],
  }
  for {key: label, value: members} in cases {
    let core_archive = write_core_tar(directory, label, members)?
    match release.validate_core_archive(core_archive, [report_entry()], fp"{directory}/out-{label}") {
      Ok(_) => test.fail(f"{label} archive was accepted")
      Err(release.CopiedProductError.Rejected {message, ..}) => {
        assert reasons[label] in message, f"{label}: {message}"
      }
      Err(error) => test.fail(f"{label}: {error.message}")
    }
  }
}
