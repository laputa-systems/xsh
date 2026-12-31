##! Append verified native-kit staging assets to the existing release publisher.
use native_kit_release as kits

## Verify a transported stage before adding exactly five assets to an existing
## ordinary release inventory. Existing files are never overwritten. A failed
## operation must prevent the release publisher from running.
export proc append_verified(stage_root: Path, artifact_dir: Path, expected: kits.Expected, tag: Str, receipt: kits.Staged) {
  guard fs.stat(artifact_dir, follow_symlinks: false)?.kind == "dir" and artifact_dir.resolve()? == artifact_dir and
    stage_root != artifact_dir and !stage_root.starts_with(artifact_dir) and !artifact_dir.starts_with(stage_root) else {
    fail "release artifact directory must be canonical and independent"
  }
  kits.verify_staged(stage_root, expected, tag, receipt)
  let names = kits.asset_names(expected, tag)?
  let all_names = [names.archive, names.manifest, names.envelope, names.descriptor, names.checksums]
  # Preflight every name before writing any; do not overwrite an ordinary asset.
  for name in all_names {
    guard !(artifact_dir / name).exists(follow_symlinks: false) else { fail f"release asset already exists: {name}" }
  }
  for name in all_names {
    let input = stage_root / name
    let output = artifact_dir / name
    fs.install(input, output, 0o644, overwrite: false)
    guard output.resolve()? == output and fs.stat(output, follow_symlinks: false)?.kind == "file" and
      fs.stat(output, follow_symlinks: false)?.mode.bit_and(0o7777) == 0o644 and
      fs.stat(output)?.size == fs.stat(input)?.size and hash.sha256(output)? == hash.sha256(input)? else {
      fail f"release asset copy mismatch: {name}"
    }
  }
  kits.verify_staged(stage_root, expected, tag, receipt)
}
