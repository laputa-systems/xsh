use fixtures
use release
use tools.copied_product_smoke as smoke

# A USTAR header: only the fields the validator reads vary.
pure octal(value: Int, width: Int) -> Str {
  var digits = ""
  var rest = value
  while rest > 0 {
    digits = f"{rest % 8}{digits}"
    rest = rest / 8
  }

  while digits.count_chars() < width {
    digits = f"0{digits}"
  }

  digits
}

proc field(text: Str, width: Int) -> Result[Bytes, Error] {
  let data = bytes.from_text(text)
  Ok(bytes.concat([data, bytes.zero(width - data.len())?]))
}

proc header(name: Str, mode: Int, size: Int, kind: Str, link: Str) -> Result[Bytes, Error] {
  let before = [
    field(name, 100)?,
    field(octal(mode, 7), 8)?,
    field("0000000", 8)?,
    field("0000000", 8)?,
    field(octal(size, 11), 12)?,
    field(octal(0, 11), 12)?,
  ]
  let after = [field(kind, 1)?, field(link, 100)?, b"ustar\0", b"00", bytes.zero(32 + 32 + 8 + 8 + 155 + 12)?]
  let blank = bytes.concat([@before, b"        ", @after])
  var sum = 0
  for index in range(blank.len()) {
    sum += blank.byte_at(index) ?? 0
  }

  Ok(bytes.concat([@before, field(octal(sum, 6), 7)?, b" ", @after]))
}

type Member = {name: Str, mode: Int, kind: Str, link: Str, data: Bytes}

pure regular(name: Str, mode: Int, data: Bytes) -> Member {
  Member(name:, mode:, kind: "0", link: "", data:)
}

# `members` as a tar.xz at `dir/name`, written entry by entry with no
# filtering, so duplicates, links and odd modes reach the validator.
proc pack(dir: Path, name: Str, members: List[Member]) [fs, error] -> Result[Path, Error] {
  let blocks = collect {
    for member in members {
      yield header(member.name, member.mode, member.data.len(), member.kind, member.link)?
      if !member.data.is_empty() {
        yield member.data
        yield bytes.zero((512 - member.data.len() % 512) % 512)?
      }
    }
  }

  let plain = fp"{dir}/{name}.tar"
  plain.write(bytes.concat([@blocks, bytes.zero(1024)?]))
  let packed = fp"{dir}/{name}.tar.xz"
  archive.compress(plain, packed, .Xz)
  packed
}

proc expected_report(dir: Path, text: Str) [fs, error] -> Result[Map[smoke.Expected], Error] {
  let source = fp"{dir}/report.xsh"
  source.write(text)
  {"core/report": smoke.Expected(source, 0o755)}
}

test test_the_sidecar_names_the_archive_beside_it { |ctx|
  let root = test.temp_dir(ctx, name: "smoke-sidecar")?
  let dist = fp"{root}/dist"
  dist.mkdir()
  let packed = fp"{dist}/core-local.tar.xz"
  packed.write("archive")
  let sidecar = fp"{dist}/core-local.sha256"
  sidecar.write(release.checksum_line(packed)?)
  smoke.validate_core_sidecar(root, packed)

  let digest = hash.sha256(packed)?.hex()
  sidecar.write(f"{digest}  dist/core-local.tar.xz\n")
  assert smoke.validate_core_sidecar(root, packed) is Err(_)
  let first = if digest.starts_with("0") { "1" } else { "0" }
  sidecar.write(f"{first}{digest[1..]}  core-local.tar.xz\n")
  assert smoke.validate_core_sidecar(root, packed) is Err(_)
  sidecar.remove()
  assert smoke.validate_core_sidecar(root, packed) is Err(_)
}

test test_an_archive_outside_dist_or_the_repository_is_refused { |ctx|
  let root = test.temp_dir(ctx, name: "smoke-location")?
  let elsewhere = test.temp_dir(ctx, name: "smoke-elsewhere")?
  let outside = fp"{elsewhere}/core-local.tar.xz"
  outside.write("archive")
  fp"{elsewhere}/core-local.sha256".write(release.checksum_line(outside)?)
  match smoke.validate_core_sidecar(root, outside) {
    Ok(_) => assert false
    Err(problem) => assert "outside the repository" in problem.message
  }

  let loose = fp"{root}/core-local.tar.xz"
  loose.write("archive")
  fp"{root}/core-local.sha256".write(release.checksum_line(loose)?)
  match smoke.validate_core_sidecar(root, loose) {
    Ok(_) => assert false
    Err(problem) => assert "outside dist" in problem.message
  }
}

test test_expected_entries_follow_core_package_paths { |ctx|
  let root = test.temp_dir(ctx, name: "smoke-entries")?
  let core = fp"{root}/core"
  for name in ["bin/report.xsh-helper.xsh", "lib/tests/helper.xsh", "tests/ignored.xsh", "top.xsh"] {
    fp"{core}/{name}".parent().mkdir()
    fp"{core}/{name}".write("print \"ok\"\n")
  }

  fp"{core}/notes.txt".write("not a script")
  let expected = smoke.expected_core_entries(core)?
  assert expected.keys() == ["core/bin/report.xsh-helper", "core/lib/tests/helper.xsh", "core/top"]
  assert expected["core/bin/report.xsh-helper"].mode == 0o755
  assert expected["core/top"].mode == 0o755
  assert expected["core/lib/tests/helper.xsh"].mode == 0o644
  assert expected["core/top"].source == fp"{core}/top.xsh"
}

test test_an_exact_regular_member_is_accepted_with_or_without_the_file_type_bits { |ctx|
  let root = test.temp_dir(ctx, name: "smoke-exact")?
  let expected = expected_report(root, "print \"ok\"\n")?
  for mode in [0o755, 0o100755] {
    let packed = pack(root, f"valid-{mode}", [regular("core/report", mode, b"print \"ok\"\n")])?
    smoke.validate_core_archive(packed, expected, test.temp_dir(ctx, name: f"unpacked-{mode}")?)
  }
}

test test_duplicate_nonfile_special_mode_and_altered_members_are_refused { |ctx|
  let root = test.temp_dir(ctx, name: "smoke-refused")?
  let data = b"print \"ok\"\n"
  let expected = expected_report(root, "print \"ok\"\n")?
  let link = Member(name: "core/alias", mode: 0o777, kind: "2", link: "report", data: b"")
  let cases = [
    {label: "duplicate", members: [regular("core/report", 0o755, data), regular("core/report", 0o755, data)], message: "duplicate member"},
    {label: "symlink", members: [regular("core/report", 0o755, data), link], message: "non-file member"},
    {label: "setuid", members: [regular("core/report", 0o4755, data)], message: "executable mode differs: core/report"},
    {label: "not-executable", members: [regular("core/report", 0o644, data)], message: "executable mode differs: core/report"},
    {label: "altered", members: [regular("core/report", 0o755, b"print \"no\"\n")], message: "content or executable mode differs: core/report"},
    {label: "extra", members: [regular("core/report", 0o755, data), regular("core/other", 0o755, data)], message: "source mismatch: core/other"},
    {label: "missing", members: [regular("core/other", 0o755, data)], message: "source mismatch: core/other, core/report"},
  ]
  for case in cases {
    let packed = pack(root, case.label, case.members)?
    match smoke.validate_core_archive(packed, expected, test.temp_dir(ctx, name: f"unpacked-{case.label}")?) {
      Ok(_) => assert false, f"{case.label} was accepted"
      Err(problem) => assert case.message in problem.message, f"{case.label}: {problem.message}"
    }
  }
}

const FAKE_XSH = """#!/bin/sh
case "$1" in
  smoke.xsh) echo "'a b'" ;;
  core/ls) test "$2" = payload.txt && echo payload.txt ;;
  core/cat) cat "$2" ;;
  */core/system-report) test "$2 $3" = "-- --version" && echo "system-report schema v1" ;;
  *) exit 9 ;;
esac
"""

const FAKE_XSHT = """#!/bin/sh
case "$1" in
  check) echo "xsht check: 1 file in 0.00s" >&2 ;;
  api) echo '{"standard_modules":40}' ;;
  *) exit 9 ;;
esac
"""

const FAKE_XSHI = """#!/bin/sh
test "$1 $2" = "--no-config -c" || exit 3
echo "xshi: disabled — build with the laputa-asterinas feature to enable the interactive shell" >&2
exit 1
"""

type Entry = {status: Int, stdout_sha256: Str, stderr_sha256: Str}

type Report = {
  host: Str,
  linux: Bool,
  linux_platform: Str?,
  docker_image_id: Str?,
  product_sha256: Map[Str],
  core_archive_sha256: Str,
  core_entries: Int,
  checks: Map[Entry],
}

# A scratch repository with a few core scripts, the core archive that
# `release.xsh` packages from them, and stand-in products.
proc repository(ctx: TestContext, name: Str) [fs, error] -> Result[Path, Error] {
  let root = test.temp_dir(ctx, name:)?
  for marker in ["Cargo.toml", "rust-toolchain.toml", "xsht-config.ini"] {
    fp"{root}/{marker}".write("")
  }

  fp"{root}/core/lib".mkdir()
  for script in ["ls", "cat", "getty", "system-report", "lib/helper"] {
    fp"{root}/core/{script}.xsh".write(f"print \"{script}\"\n")
  }

  release.package_core(fixtures.linux_context(root, "dev")?, "fixture")
  let bins = fp"{root}/bins"
  bins.mkdir()
  fp"{bins}/xsh".write(FAKE_XSH, mode: 0o755)
  fp"{bins}/xsht".write(FAKE_XSHT, mode: 0o755)
  fp"{bins}/xshi".write(FAKE_XSHI, mode: 0o755)
  root
}

proc smoke_script(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  fp"{ctx.file.parent().parent().parent()}/tools/copied_product_smoke.xsh".resolve()?
}

test test_the_smoke_run_passes_and_writes_the_report_in_insertion_order { |ctx|
  let root = repository(ctx, "smoke-pass")?
  let script = smoke_script(ctx)?
  let out = cd (root) {
    run.capture --text $ctx.xsh_bin $script -- --bin-dir bins --core-archive dist/core-fixture.tar.xz --out results/report.json
  }?
  assert out.status.exited_with(0), out.stderr
  assert out.stdout == "passed 8 isolated checks; 5 packaged core scripts\n", out.stdout
  assert out.stderr == "", out.stderr

  let text = fp"{root}/results/report.json".read_text()?
  assert text.starts_with("{\n  \"host\": \"")
  assert """  "linux": false,
  "linux_platform": null,
  "docker_image_id": null,
  "product_sha256": {
    "xsh": \"""" in text
  assert text.ends_with("  }\n}\n")
  let report = json.decode(text)?.require(Report)?
  assert report.core_entries == 5
  assert report.core_archive_sha256 == hash.sha256(fp"{root}/dist/core-fixture.tar.xz")?.hex()
  assert report.product_sha256["xsht"] == hash.sha256(fp"{root}/bins/xsht")?.hex()
  assert report.checks.keys() == ["core_cat", "core_ls", "core_module_check", "system_report_version", "xsh", "xshi", "xsht_api", "xsht_check"]
  assert report.checks["xshi"].status == 1
  assert report.checks["xshi"].stdout_sha256 == bytes.from_text("").sha256().hex()
  assert report.checks["xshi"].stderr_sha256 == bytes.from_text("xshi: disabled — build with the laputa-asterinas feature to enable the interactive shell\n").sha256().hex()
  assert report.checks["xsh"].stderr_sha256 == bytes.from_text("").sha256().hex()
}

test test_a_failing_product_a_noisy_product_and_a_bad_sidecar_each_exit_1 { |ctx|
  let root = repository(ctx, "smoke-fail")?
  let script = smoke_script(ctx)?

  fp"{root}/bins/xshi".write("#!/bin/sh\necho gone >&2\nexit 3\n", mode: 0o755)
  let failing = cd (root) {
    run.capture --text $ctx.xsh_bin $script -- --bin-dir bins --core-archive dist/core-fixture.tar.xz --out report.json
  }?
  assert failing.status.exited_with(1), failing.stderr
  assert "xshi exited 3: gone" in failing.stderr, failing.stderr
  assert !fp"{root}/report.json".exists()?

  fp"{root}/bins/xshi".write("#!/bin/sh\necho noise >&2\nexit 1\n", mode: 0o755)
  let noisy = cd (root) {
    run.capture --text $ctx.xsh_bin $script -- --bin-dir bins --core-archive dist/core-fixture.tar.xz --out report.json
  }?
  assert noisy.status.exited_with(1), noisy.stderr
  assert "xshi wrote stderr: noise" in noisy.stderr, noisy.stderr

  fp"{root}/bins/xshi".write("#!/bin/sh\necho ok\n", mode: 0o755)
  let fake_success = cd (root) {
    run.capture --text $ctx.xsh_bin $script -- --bin-dir bins --core-archive dist/core-fixture.tar.xz --out report.json
  }?
  assert fake_success.status.exited_with(1), fake_success.stderr
  assert !fp"{root}/report.json".exists()?

  for contents in [
    "#!/bin/sh\nexit 1\n",
    "#!/bin/sh\necho ok\necho 'xshi: disabled — build with the laputa-asterinas feature to enable the interactive shell' >&2\nexit 1\n",
    "#!/bin/sh\necho 'xshi: disabled — build with the laputa-asterinas feature to enable the interactive shell' >&2\nexit 0\n",
  ] {
    fp"{root}/bins/xshi".write(contents, mode: 0o755)
    let rejected = cd (root) {
      run.capture --text $ctx.xsh_bin $script -- --bin-dir bins --core-archive dist/core-fixture.tar.xz --out report.json
    }?
    assert rejected.status.exited_with(1), rejected.stderr
    assert !fp"{root}/report.json".exists()?
  }

  fp"{root}/bins/xshi".write(FAKE_XSHI, mode: 0o755)
  fp"{root}/dist/core-fixture.sha256".write("0000  core-fixture.tar.xz\n")
  let sidecar = cd (root) {
    run.capture --text $ctx.xsh_bin $script -- --bin-dir bins --core-archive dist/core-fixture.tar.xz --out report.json
  }?
  assert sidecar.status.exited_with(1), sidecar.stderr
  assert "checksum sidecar disagrees with the artifact" in sidecar.stderr, sidecar.stderr
  assert !fp"{root}/report.json".exists()?
}

test test_missing_arguments_are_a_usage_error_and_a_foreign_directory_is_refused { |ctx|
  let root = repository(ctx, "smoke-usage")?
  let script = smoke_script(ctx)?
  let usage = cd (root) { run.capture --text $ctx.xsh_bin $script -- --bin-dir bins }?
  assert usage.status.exited_with(2), usage.stderr
  assert "--out" in usage.stderr, usage.stderr

  let foreign = test.temp_dir(ctx, name: "smoke-foreign")?
  let wrong = cd (foreign) {
    run.capture --text $ctx.xsh_bin $script -- --bin-dir bins --core-archive none.tar.xz --out report.json
  }?
  assert !wrong.status.exited_with(0)
  assert wrong.stdout == "", wrong.stdout
}
