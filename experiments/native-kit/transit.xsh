##! Revision-bound runtime kit archive transport. The admitted
##! archive digest and manifest digest are supplied by the independent caller.
use locks
use release_assets
use safe_extract

const revision = "1686b0f62c31e0207204fd186e3462ca664cea28"
const triple = "x86_64-unknown-linux-musl"
type Entry = {name: Str, size: Int, sha256: Str, mode: Int}
type Manifest = {source_revision: Str, target: Str, profile: Str, envelope: Str, members: List[Entry]}

proc external(path: Path, expected: Str, expected_revision: Str = revision) -> Result[Manifest, Error] {
  guard fs.stat(path, follow_symlinks: false)?.kind == "file" and hash.sha256(path)?.hex() == expected else {
    fail "external manifest digest mismatch"
  }
  let found = json.read(path)?.require(Manifest)?
  guard found.source_revision == expected_revision and found.target == triple and found.profile == "verification" else {
    fail "external manifest identity mismatch"
  }
  var names: List[Str] = []
  for row in found.members {
    guard row.name != "" and !row.name.starts_with("/") and row.name != "manifest.json" and
      "\n" not in row.name and "\r" not in row.name and "\t" not in row.name and "@" not in row.name and
      (row.name.split("/") |> all . != "." and . != ".." and . != "") and row.name not in names and
      rx"^[0-9a-f]{64}$".matches(row.sha256) and row.size >= 0 and row.mode in [0o644, 0o755] else {
      fail "invalid external member identity"
    }
    names += [row.name]
  }
  found
}

## The extractor's callback is evaluated before archive extraction. The
## caller scopes just the externally verified manifest path/digest.
proc accept(members: List[safe_extract.Member]) -> Result[Unit, Error] {
  let path = fp"{env.get("XSH_KIT_MANIFEST")?}"
  let digest = env.get("XSH_KIT_MANIFEST_DIGEST")?
  let manifest = external(path, digest)?
  let files = manifest.members + [Entry(name: "manifest.json", size: fs.stat(path)?.size, sha256: digest, mode: 0o644)]
  var seen: List[Str] = []
  var count = 0
  for row in members {
    guard row.name not in seen else { fail "duplicate archive member" }
    seen += [row.name]
    if row.kind == safe_extract.Directory {
      guard row.size == 0 and (files |> any { |file| file.name.starts_with(f"{row.name}/") }) else {
        fail "unexpected archive directory"
      }
    } else {
      guard row.kind == safe_extract.File else { fail "non-regular archive member" }
      let matches = [file for file in files if file.name == row.name and file.size == row.size and file.mode == row.mode]
      guard matches.len() == 1 else { fail "archive member does not match external allowlist" }
      count += 1
    }
  }
  guard count == files.len() else { fail "archive omitted a required member" }
  ()
}

proc verify_tree(root: Path, path: Path, digest: Str, expected_revision: Str = revision) -> Result[Unit, Error] {
  let manifest = external(path, digest, expected_revision)?
  let kit_manifest = fp"{root}/manifest.json"
  guard fs.stat(kit_manifest, follow_symlinks: false)?.kind == "file" and hash.sha256(kit_manifest)?.hex() == digest else {
    fail "embedded manifest differs from external lock"
  }
  var seen: List[Str] = []
  for item in fs.walk(root, gitignore: false, hidden: true)? {
    continue when item.kind == "dir" or item.path == kit_manifest
    let prefix = f"{root}/"
    let absolute = item.path.display()
    guard absolute.starts_with(prefix) and item.kind == "file" and item.path.resolve()? == item.path else {
      fail "noncanonical extracted member"
    }
    let name = absolute[prefix.byte_len()..]
    guard name not in seen else { fail "duplicate extracted member" }
    let stat = fs.stat(item.path, follow_symlinks: false)?
    let sha = hash.sha256(item.path)?.hex()
    guard manifest.members |> any { |row| row.name == name and row.size == stat.size and row.sha256 == sha and row.mode == stat.mode % 512 } else {
      fail f"extracted member mismatch: {name}"
    }
    seen += [name]
  }
  guard seen.len() == manifest.members.len() else { fail "missing extracted member" }
  ()
}

proc pack(args: List[Str]) -> Result[Unit, Error] {
  guard args.len() in [2, 3] else { fail "pack KIT OUTPUT_ARCHIVE [REVISION]" }
  let kit = fp"{args[0]}".resolve()?
  let archive = fp"{args[1]}"
  guard !archive.exists(follow_symlinks: false) else { fail "refusing existing archive" }
  let manifest = fp"{kit}/manifest.json"
  let digest = hash.sha256(manifest)?.hex()
  let expected_revision = if args.len() == 3 { args[2] } else { revision }
  guard rx"^[0-9a-f]{40}$".matches(expected_revision) else { fail "invalid archive source revision" }
  verify_tree(kit, manifest, digest, expected_revision)?
  let _ = release_assets.create_archive(kit, archive, 0)?
  print f"archive_sha256={hash.sha256(archive)?.hex()} archive_size={fs.stat(archive)?.size} manifest_sha256={digest}"
  ()
}

proc unpack(args: List[Str]) -> Result[Unit, Error] {
  guard args.len() == 7 else { fail "unpack SOURCES_LOCK INPUT_NAME ARCHIVE EXTERNAL_MANIFEST MANIFEST_SHA256 ENVELOPE_SHA256 OUT" }
  let lock = locks.load_sources(fp"{args[0]}")?
  let item = locks.find_input(lock, args[1])?
  guard item.version == revision and item.target == triple and (item.size ?? 0) > 0 else {
    fail "archive input lacks pinned revision, target or size"
  }
  let archive = fp"{args[2]}"
  let external_path = fp"{args[3]}"
  guard archive.resolve()? == archive and external_path.resolve()? == external_path else { fail "noncanonical locked archive or manifest" }
  let digest = args[4]
  let manifest = external(external_path, digest)?
  guard manifest.envelope == args[5] else { fail "wrong external toolchain envelope" }
  locks.verify_file(archive, item)?
  let out = fp"{args[6]}"
  guard !out.exists(follow_symlinks: false) and out.parent().resolve()? == out.parent() else {
    fail "output must be absent with canonical parent"
  }
  let handle = fs.tempdir_in(out.parent())?
  let stage = fp"{handle.host_path()?}/kit"
  env ({XSH_KIT_MANIFEST: external_path.display(), XSH_KIT_MANIFEST_DIGEST: digest}) {
    safe_extract.extract(archive, stage, accept: accept)?
  }
  verify_tree(stage, external_path, digest)?
  locks.verify_file(archive, item)?
  stage.rename(to: out, overwrite: false)
  ()
}

proc main(...args: List[Str]) {
  guard !args.is_empty() else { fail "expected pack or unpack" }
  match args[0] {
    "pack" => { pack(args[1..])? }
    "unpack" => { unpack(args[1..])? }
    else => { fail "expected pack or unpack" }
  }
}
