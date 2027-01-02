use native_kit_release as kits
use native_kit_release_publish as publish
use release

type Fixture = {handoff: Path, destination: Path, expected: kits.Expected, installed: kits.Installed}

const REVISION = "0123456789abcdef0123456789abcdef01234567"
const TAG = "release-0123456789abcdef0123456789abcdef01234567"
const STEM = "xsh-native-kit-release-0123456789abcdef0123456789abcdef01234567-x86_64-unknown-linux-musl-verification"

proc fixture(root: Path, fault = "") -> Result[Fixture, Error] {
  let handoff = root / "handoff"
  handoff.mkdir()
  let installed_path = root / "installed"
  installed_path.mkdir()
  # Small transport bytes are deliberately not executed or extracted. The real
  # installed-tree qualification belongs to Buildlib and the independent caller.
  let archive = bytes.from_text("archive transport fixture")
  let envelope = bytes.from_text("toolchain identity fixture\n")
  let translator = hash.sha256(bytes.from_text("translator fixture")).hex()
  let envelope_sha = hash.sha256(envelope).hex()
  let archive_sha = hash.sha256(archive).hex()
  let identity = kits.Identity(runtime_revision: REVISION, target: "x86_64-unknown-linux-musl",
                              profile: "verification", toolchain_envelope: envelope_sha, translator_sha256: translator)
  let manifest = json.encode({
    source_revision: if fault == "manifest-identity" { "another-revision" } else { REVISION },
    target: identity.target, profile: "verification", envelope: envelope_sha,
    members: [{name: "bin/native-lex", size: 18, mode: 0o755,
               sha256: if fault == "translator" { envelope_sha } else { translator }}],
  })? + "\n"
  let manifest_sha = hash.sha256(bytes.from_text(manifest)).hex()
  let wrong_identity: kits.Identity = {...identity, profile: "release"}
  let descriptor = {
    schema: 1, identity: if fault == "descriptor-identity" { wrong_identity } else { identity },
    archive: {sha256: archive_sha, size: archive.len()}, manifest_sha256: manifest_sha,
  }
  let descriptor_text = if fault == "descriptor-extra" {
    json.encode({...descriptor, unexpected: true})?
  } else {
    json.encode(descriptor)?
  }
  let expected = kits.Expected(identity:, archive_sha256: archive_sha, archive_size: archive.len(),
                              manifest_sha256: manifest_sha, producer_descriptor_sha256: hash.sha256(bytes.from_text(descriptor_text)).hex())
  (handoff / "runtime-kit.tar.xz").write(archive)
  (handoff / "manifest.json").write(manifest)
  (handoff / "envelope.txt").write(envelope)
  (handoff / "descriptor.json").write(descriptor_text)
  (handoff / "envelope.sha256").write(envelope_sha + "\n")
  (handoff / "pack.txt").write(f"archive_sha256={archive_sha} archive_size={archive.len()} manifest_sha256={manifest_sha}\n")
  let installed = kits.Installed(path: installed_path, identity:, archive_sha256: archive_sha,
                                manifest_sha256: manifest_sha, acquisition: "hit", installation: "publish")
  Ok(Fixture(handoff:, destination: root / "assets", expected:, installed:))
}

proc prepare(f: Fixture) -> Result[kits.Staged, Error] {
  kits.stage(f.handoff, f.destination, f.expected, TAG, f.installed)
}

proc rejected(f: Fixture, detail: Str) {
  if let Err(failure) = prepare(f) {
    assert detail in failure.message
  } else {
    fail "invalid native-kit release assets were staged"
  }
  assert !f.destination.exists(follow_symlinks: false)?
}

test test_stage_exact_revision_bound_names_and_independent_inventory { |ctx|
  let root = test.temp_dir(ctx, name: "kit-release")?
  let ordinary = root / "ordinary"
  ordinary.mkdir()
  (ordinary / "SHA256SUMS").write("ordinary platform inventory\n")
  let f = fixture(root)?
  let names = kits.asset_names(f.expected, TAG)?
  assert names.archive == f"{STEM}.tar.xz"
  assert names.manifest == f"{STEM}.manifest.json"
  assert names.envelope == f"{STEM}.envelope.txt"
  assert names.descriptor == f"{STEM}.descriptor.json"
  assert names.checksums == f"{STEM}.SHA256SUMS"
  let receipt = prepare(f)?
  kits.verify_staged(f.destination, f.expected, TAG, receipt)
  let found = [item.name for item in fs.children(f.destination)?] |> sort |> collect()
  assert found == ([names.archive, names.manifest, names.envelope, names.descriptor, names.checksums] |> sort |> collect())
  let descriptor = json.read(f.destination / names.descriptor)?.require(Map[Any])?
  let archive = descriptor.get("archive")?.require(Map[Any])?
  assert descriptor.get("schema")?.require(Int)? == 1
  assert descriptor.get("manifest_sha256")?.require(Str)? == f.expected.manifest_sha256
  assert archive.get("name")?.require(Str)? == names.archive
  assert archive.get("version")?.require(Str)? == REVISION
  assert archive.get("role")?.require(Str)? == "native-kit"
  assert archive.get("target")?.require(Str)? == f.expected.identity.target
  assert archive.get("size")?.require(Int)? == f.expected.archive_size
  assert archive.get("sha256")?.require(Str)? == f.expected.archive_sha256
  assert archive.get("urls")?.require(List[Str])? ==
    [f"https://github.com/laputa-systems/xsh/releases/download/{TAG}/{names.archive}"]
  var sums = ""
  for name in [names.archive, names.manifest, names.envelope, names.descriptor] |> sort {
    sums += release.checksum_line(f.destination / name)?
  }
  assert (f.destination / names.checksums).read_text()? == sums
  assert !names.archive.ends_with("-linux-musl") and !names.descriptor.ends_with("-linux-musl.sha256")
  assert (ordinary / "SHA256SUMS").read_text()? == "ordinary platform inventory\n"
  assert (f.handoff / "runtime-kit.tar.xz").read_bytes()? == (f.destination / names.archive).read_bytes()?
}

test test_stage_rejects_identity_schema_and_member_pin_disagreement { |ctx|
  for trial in [
    {fault: "descriptor-extra", detail: "descriptor schema mismatch"},
    {fault: "descriptor-identity", detail: "descriptor does not match"},
    {fault: "manifest-identity", detail: "manifest identity mismatch"},
    {fault: "translator", detail: "translator identity mismatch"},
  ] {
    let f = fixture(test.temp_dir(ctx, name: trial.fault)?, trial.fault)?
    rejected(f, trial.detail)
  }
  let f = fixture(test.temp_dir(ctx, name: "kit-identity")?)?
  let bad_target: kits.Expected = {...f.expected, identity: {...f.expected.identity, target: "aarch64-unknown-linux-musl"}}
  let bad_profile: kits.Expected = {...f.expected, identity: {...f.expected.identity, profile: "release"}}
  let bad_digest: kits.Expected = {...f.expected, archive_sha256: "wrong"}
  for bad in [bad_target, bad_profile, bad_digest] {
    assert kits.stage(f.handoff, f.destination, bad, TAG, f.installed) is Err(_)
    assert !f.destination.exists()?
  }
  assert kits.stage(f.handoff, f.destination, f.expected, "release-other", f.installed) is Err(_)
  let wrong_installed: kits.Installed = {...f.installed, archive_sha256: f.expected.manifest_sha256}
  assert kits.stage(f.handoff, f.destination, f.expected, TAG, wrong_installed) is Err(_)
  assert !f.destination.exists()?
}

test test_stage_rejects_corrupt_missing_and_extra_handoff_files { |ctx|
  for trial in [
    {name: "runtime-kit.tar.xz", detail: "archive digest or size mismatch"},
    {name: "manifest.json", detail: "manifest digest mismatch"},
    {name: "envelope.txt", detail: "envelope digest mismatch"},
    {name: "descriptor.json", detail: "producer descriptor digest mismatch"},
    {name: "pack.txt", detail: "producer digest receipts mismatch"},
    {name: "envelope.sha256", detail: "producer digest receipts mismatch"},
  ] {
    let f = fixture(test.temp_dir(ctx, name: trial.name)?)?
    (f.handoff / trial.name).write("changed")
    rejected(f, trial.detail)
  }
  let f = fixture(test.temp_dir(ctx, name: "extra-handoff")?)?
  (f.handoff / ".extra").write("unexpected")
  rejected(f, "asset inventory differs")
  (f.handoff / ".extra").unlink()
  (f.handoff / "manifest.json").rename(to: f.handoff / "wrong-name")
  rejected(f, "asset inventory differs")
}

test test_stage_refuses_existing_destination_without_replacing_it { |ctx|
  let f = fixture(test.temp_dir(ctx, name: "kit-existing")?)?
  f.destination.mkdir()
  (f.destination / "sentinel").write("leave this alone")
  assert prepare(f) is Err(_)
  assert (f.destination / "sentinel").read_text()? == "leave this alone"
  assert ([item.name for item in fs.children(f.destination)?] |> collect()) == ["sentinel"]
}

test test_staged_verification_detects_transport_changes { |ctx|
  for changed in ["archive", "manifest", "envelope", "descriptor", "checksums", "wrong-name", "extra", "mode", "receipt"] {
    let f = fixture(test.temp_dir(ctx, name: changed)?)?
    let names = kits.asset_names(f.expected, TAG)?
    let receipt = prepare(f)?
    match changed {
      "archive" => { (f.destination / names.archive).write("changed") }
      "manifest" => { (f.destination / names.manifest).write("changed") }
      "envelope" => { (f.destination / names.envelope).write("changed") }
      "descriptor" => { (f.destination / names.descriptor).write("changed") }
      "checksums" => { (f.destination / names.checksums).write("changed") }
      "wrong-name" => { (f.destination / names.archive).rename(to: f.destination / "unexpected") }
      "extra" => { (f.destination / ".extra").mkdir() }
      "mode" => { (f.destination / names.descriptor).chmod(0o755) }
      else => {}
    }
    let pin: kits.Staged = if changed == "receipt" { {...receipt, descriptor_sha256: receipt.manifest_sha256} } else { receipt }
    assert kits.verify_staged(f.destination, f.expected, TAG, pin) is Err(_)
  }
}

test test_identical_handoffs_produce_the_same_portable_receipt { |ctx|
  let first = fixture(test.temp_dir(ctx, name: "first")?)?
  let second = fixture(test.temp_dir(ctx, name: "second")?)?
  let left = prepare(first)?
  let right = prepare(second)?
  assert left == right
  let names = kits.asset_names(first.expected, TAG)?
  assert (first.destination / names.descriptor).read_text()? == (second.destination / names.descriptor).read_text()?
  assert (first.destination / names.checksums).read_text()? == (second.destination / names.checksums).read_text()?
}


test test_verified_stage_appends_only_kit_assets_and_refuses_existing_or_wrong_pins { |ctx|
  let root = test.temp_dir(ctx, name: "kit-release-publisher")?
  let f = fixture(root)?
  let staged = prepare(f)?
  let names = kits.asset_names(f.expected, TAG)?
  let dist = root / "dist"
  dist.mkdir()
  (dist / "SHA256SUMS").write("ordinary checksums\n")
  let wrong_expected: kits.Expected = {...f.expected, archive_sha256: f.expected.manifest_sha256}
  assert publish.append_verified(f.destination, dist, wrong_expected, TAG, staged) is Err(_)
  assert [item.name for item in fs.children(dist)?] == ["SHA256SUMS"]
  let wrong_receipt: kits.Staged = {...staged, checksums_sha256: staged.descriptor_sha256}
  assert publish.append_verified(f.destination, dist, f.expected, TAG, wrong_receipt) is Err(_)
  assert [item.name for item in fs.children(dist)?] == ["SHA256SUMS"]
  (dist / names.manifest).write("preserve conflicting asset")
  assert publish.append_verified(f.destination, dist, f.expected, TAG, staged) is Err(_)
  assert (dist / names.manifest).read_text()? == "preserve conflicting asset"
  assert ([item.name for item in fs.children(dist)?] |> sort |> collect()) == ([names.manifest, "SHA256SUMS"] |> sort |> collect())
  (dist / names.manifest).unlink()
  publish.append_verified(f.destination, dist, f.expected, TAG, staged)
  let kit_files = [names.archive, names.manifest, names.envelope, names.descriptor, names.checksums]
  assert (dist / "SHA256SUMS").read_text()? == "ordinary checksums\n"
  assert ([item.name for item in fs.children(dist)?] |> sort |> collect()) == (["SHA256SUMS", @kit_files] |> sort |> collect())
  for name in kit_files {
    assert hash.sha256(dist / name)? == hash.sha256(f.destination / name)?
  }
  assert publish.append_verified(f.destination, dist, f.expected, TAG, staged) is Err(_)
}


test test_release_cli_binds_transport_and_appends_exact_assets { |ctx|
  for fault in ["revision", "tag", "producer", "receipt", "collision", "none"] {
    let root = test.temp_dir(ctx, name: f"kit-release-cli-{fault}")?
    let f = fixture(root)?
    let staged = prepare(f)?
    let names = kits.asset_names(f.expected, TAG)?
    let receipt_file = root / "staging-receipt.json"
    receipt_file.write(json.encode(staged, pretty: true)? + "\n")
    let dist = root / "dist"
    dist.mkdir()
    (dist / "SHA256SUMS").write("ordinary checksums\n")
    if fault == "collision" {
      (dist / names.manifest).write("preserve conflicting asset")
    }
    let driver = fp"{fs.cwd()?}/dev/release_native_kit.xsh"
    let original_sha = hash.sha256(receipt_file)?.hex()
    env ({RELEASE_SHA: if fault == "revision" { "bad" } else { REVISION },
                       RELEASE_TAG: if fault == "tag" { "release-wrong" } else { TAG },
                       KIT_PRODUCER_REVISION: if fault == "producer" { "bad" } else { REVISION },
                       KIT_TRANSLATOR_SHA: f.expected.identity.translator_sha256,
                       KIT_DESCRIPTOR_SHA: f.expected.producer_descriptor_sha256,
                       KIT_SHA: f.expected.archive_sha256, KIT_SIZE: f"{f.expected.archive_size}",
                       KIT_MANIFEST_SHA: f.expected.manifest_sha256, KIT_ENVELOPE: f.expected.identity.toolchain_envelope,
                       KIT_STAGE_RECEIPT_SHA: if fault == "receipt" { f.expected.archive_sha256 } else { original_sha }}) {
      let attempt = run.capture --text ${ctx.xsh_bin} $driver -- ${f.destination} $receipt_file $dist
      assert (dist / "SHA256SUMS").read_text()? == "ordinary checksums\n"
      if fault == "none" {
        assert attempt.status.ok, attempt.stderr
        assert "verified and appended exactly five release native-kit assets" in attempt.stdout
        let kit_files = [names.archive, names.manifest, names.envelope, names.descriptor, names.checksums]
        assert ([item.name for item in fs.children(dist)?] |> sort |> collect()) == (["SHA256SUMS", @kit_files] |> sort |> collect())
        for name in kit_files {
          assert hash.sha256(dist / name)? == hash.sha256(f.destination / name)?
          assert fs.stat(dist / name, follow_symlinks: false)?.mode.bit_and(0o7777) == 0o644
        }
      } else {
        assert !attempt.status.ok, attempt.stdout
        if fault == "collision" {
          assert "release asset already exists" in attempt.stderr, attempt.stderr
          assert (dist / names.manifest).read_text()? == "preserve conflicting asset"
          assert ([item.name for item in fs.children(dist)?] |> sort |> collect()) == ([names.manifest, "SHA256SUMS"] |> sort |> collect())
        } else {
          let detail = if fault == "receipt" { "transported staging receipt digest mismatch" } else { "native-kit release revision mismatch" }
          assert detail in attempt.stderr, attempt.stderr
          assert [item.name for item in fs.children(dist)?] == ["SHA256SUMS"]
        }
      }
    }
  }
}
