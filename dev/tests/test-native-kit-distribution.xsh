use experiments.native-kit.distribution as kit

const REV = "0123456789abcdef0123456789abcdef01234567"
const SHA = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
const BOOT_URL = "https://github.com/laputa-systems/xsh/releases/download/release-0123456789abcdef0123456789abcdef01234567/xsh-release-0123456789abcdef0123456789abcdef01234567-x86_64-linux-musl"
const CRABC_URL = "https://github.com/joshuarli/crabc/releases/download/release-0123456789abcdef0123456789abcdef01234567/crabc-static-x86_64-unknown-linux-musl.tar.xz"

test test_native_kit_distribution_exact_transport_name { |_|
  assert kit.artifact_name(REV, "42", "1")? == f"xsh-native-kit-{REV}-x86_64-unknown-linux-musl-verification-42-1"
  assert kit.artifact_name(REV, "42", "2")? != kit.artifact_name(REV, "42", "1")?
  assert kit.artifact_name(REV, "43", "1")? != kit.artifact_name(REV, "42", "1")?
  for bad in ["", "0", "-1", "01", "1\n", "abc"] {
    assert kit.artifact_name(REV, bad, "1") is Err(_)
    assert kit.artifact_name(REV, "1", bad) is Err(_)
  }
  assert kit.artifact_name("short", "42", "1") is Err(_)
}

test test_native_kit_distribution_lock_canonical_identity { |_|
  let boot = f"x86_64-unknown-linux-musl {BOOT_URL} 17 {SHA} {REV}\n"
  let crabc = f"x86_64-unknown-linux-musl {CRABC_URL} 17 {SHA} {REV}\n"
  assert kit.parse_lock(boot, "bootstrap")? == kit.Locked(url: BOOT_URL, size: 17, sha256: SHA, revision: REV)
  assert kit.parse_lock(crabc, "Crabc")? == kit.Locked(url: CRABC_URL, size: 17, sha256: SHA, revision: REV)
  for bad in ["", boot + boot, boot.replace(BOOT_URL, with: CRABC_URL), boot.replace(" 17 ", with: " 017 "),
              boot.replace(" 17 ", with: " 0 "), boot.replace(SHA, with: "bad"),
              boot.trim() + " extra\n", boot.replace("x86_64-unknown-linux-musl ", with: "aarch64-unknown-linux-musl ")] {
    assert kit.parse_lock(bad, "bootstrap") is Err(_)
  }
  assert kit.parse_lock(crabc, "bootstrap") is Err(_)
  assert kit.parse_lock(boot, "unknown") is Err(_)
}

test test_native_kit_distribution_asset_and_oci_checks { |ctx|
  let root = test.temp_dir(ctx, name: "native-kit-input")?
  let file = root / "input"
  file.write("payload")
  let pin = kit.Locked(url: BOOT_URL, size: 7, sha256: hash.sha256(file)?.hex(), revision: REV)
  kit.verify_asset(pin, file)
  assert kit.verify_asset({...pin, size: 8}, file) is Err(_)
  assert kit.verify_asset({...pin, sha256: SHA}, file) is Err(_)
  file.write("changed")
  assert kit.verify_asset(pin, file) is Err(_)
  let oci = root / "oci"
  let document = "{\"schemaVersion\":2}"
  let expected_digest = hash.sha256(bytes.from_text(document)).hex()
  oci.write(document)
  kit.verify_oci(oci, expected_digest)
  oci.write(document + "\n")
  kit.verify_oci(oci, expected_digest)
  assert oci.read_text()? == document
  oci.write(document + "\n\n")
  assert kit.verify_oci(oci, expected_digest) is Err(_)
  oci.write("wrong")
  assert kit.verify_oci(oci, expected_digest) is Err(_)
}

test test_native_kit_distribution_tree_hash_is_path_independent { |ctx|
  if system.uname()?.sysname == "Darwin" {
    test.skip("requires GNU tar: macOS tar is bsdtar and rejects --sort=name")
    return
  }
  let root = test.temp_dir(ctx, name: "native-kit-tree")?
  let left = root / "a"
  let right = root / "b"
  for directory in [left, right] {
    directory.mkdir()
    (directory / "entry").write("exact", mode: 0o644)
  }
  let before = kit.tree_hash(left, root)?
  assert before == kit.tree_hash(right, root)?
  (right / "entry").write("changed", mode: 0o644)
  assert before != kit.tree_hash(right, root)?
  (right / "entry").write("exact", mode: 0o644)
  (right / "entry").chmod(0o755)
  assert before != kit.tree_hash(right, root)?
}
