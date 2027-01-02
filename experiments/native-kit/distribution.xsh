##! Produce a revision-bound native runtime kit using the locked bootstrap and OCI envelope.
##! The historical host-proof.sh is retained only for replay of its frozen proof.

const TRIPLE = "x86_64-unknown-linux-musl"
const PROFILE = "verification"
const BUILDLIB = "c15befa75a744f5b6f6e3b48de2b0691a8894096"
const BOOT = "/opt/xsh/xsh"
type Paths = {host: Path, source: Path, proof_source: Path, buildlib: Path, inputs: Path, proof: Path, receipts: Path, handoff: Path}
## Exact archive lock row.
export type Locked = {url: Str, size: Int, sha256: Str, revision: Str}
type OciPlatform = {os: Str, architecture: Str}
type OciMember = {platform: OciPlatform?, digest: Str}
type OciIndex = {manifests: List[OciMember]}
type OciConfig = {digest: Str}
type OciManifest = {config: OciConfig}
type ToolAsset = {sha256: Str}
type LockedTool = {assets: Map[ToolAsset]}
type ToolsLock = {tools: Map[LockedTool]}
type KitMember = {name: Str, mode: Int, size: Int, sha256: Str}
type KitManifest = {source_revision: Str, target: Str, profile: Str, envelope: Str, crabc_archive_sha256: Str, members: List[KitMember]}

pure revision(s: Str) -> Bool { rx"^[a-f0-9]{40}$".matches(s) }
pure digest(s: Str) -> Bool { rx"^[a-f0-9]{64}$".matches(s) }
pure oci_digest(s: Str) -> Bool { rx"^sha256:[a-f0-9]{64}$".matches(s) }

proc checked_revision() -> Result[Str, Error] {
  let pin = e"KIT_REVISION"?
  guard revision(pin) else { fail "native-kit revision must be 40 lowercase hex digits" }
  pin
}

proc paths() -> Result[Paths, Error] {
  let host = fp"{e"KIT_HOST"?}"
  let source = fp"{e"KIT_SOURCE"?}"
  let proof_source = fp"{e"KIT_PROOF"?}"
  let buildlib = fp"{e"KIT_BUILDLIB"?}"
  guard host.starts_with(p"/") and source.starts_with(p"/") and proof_source == source / "experiments/native-kit" and buildlib.starts_with(p"/") else {
    fail "native-kit requires absolute checkout and host paths"
  }
  {host: host, source: source, proof_source: proof_source, buildlib: buildlib, inputs: host / "inputs", proof: host / "proof",
   receipts: host / "receipts", handoff: host / "handoff"}
}

proc checked(argv: List[Str]) {
  let command = argv.require(NonEmpty[Str])?
  let status = run.status @command ?
  guard status.ok else { fail f"native-kit {argv[0]} failed with status {status.shell_code()?}" }
  ()
}

proc capture(argv: List[Str]) -> Result[Str, Error] {
  let command = argv.require(NonEmpty[Str])?
  let done = run.capture --text @command
  guard done.status.ok else { fail f"native-kit {argv[0]} failed with status {done.status.shell_code()?}" }
  done.stdout
}

proc capture_file(argv: List[Str], file: Path) {
  let status = process.run(process.command_argv(argv[0], argv, stdout: file))?
  guard status.ok else { fail f"native-kit {argv[0]} failed with status {status.shell_code()?}" }
  ()
}

proc file_hash(file: Path) -> Result[Str, Error] { hash.sha256(file)?.hex() }

## Hash a canonical GNU tar of the tool tree, independent of its host path.
export proc tree_hash(root: Path, scratch: Path) -> Result[Str, Error] {
  let temporary = fs.tempdir_in(scratch)?
  defer { temporary.close() }
  let archive = temporary.host_path()? / "tree.tar"
  checked(["tar", "--sort=name", "--mtime=@0", "--owner=0", "--group=0", "--numeric-owner", "--format=gnu",
           "-cf", archive.display(), "-C", root.display(), "."])
  file_hash(archive)
}

proc output(text: Str) {
  let file = fp"{e"GITHUB_OUTPUT"?}"
  # GitHub creates the step-local output file before invoking the entrypoint.
  file.write(file.read_text()? + text)
}

## Parse the unique exact target row before touching any input.
export pure parse_lock(text: Str, kind: Str) -> Result[Locked, Error] {
  guard kind in ["bootstrap", "Crabc"] else { fail "native-kit unknown lock kind" }
  let rows = [fields for line in text.split("\n")
             for fields in [[word for word in line.replace("\t", with: " ").split(" ") if word != ""]]
             if !fields.is_empty() and fields[0] == TRIPLE]
  guard rows.len() == 1 and rows[0].len() == 5 else { fail f"native-kit {kind} lock lacks exactly one target row" }
  let row = rows[0]
  guard rx"^[1-9][0-9]*$".matches(row[2]) and digest(row[3]) and revision(row[4]) else {
    fail f"native-kit {kind} lock has invalid identity"
  }
  let url = if kind == "bootstrap" {
    f"https://github.com/laputa-systems/xsh/releases/download/release-{row[4]}/xsh-release-{row[4]}-x86_64-linux-musl"
  } else {
    f"https://github.com/joshuarli/crabc/releases/download/release-{row[4]}/crabc-static-{TRIPLE}.tar.xz"
  }
  guard row[1] == url else { fail f"native-kit {kind} URL is not the canonical release asset" }
  Locked(url:, size: row[2] as Int, sha256: row[3], revision: row[4])
}

proc lock_row(path: Path, kind: Str) -> Result[Locked, Error] {
  parse_lock(path.read_text()?, kind)
}

## Reject an altered or non-regular locked input without executing it.
export proc verify_asset(pin: Locked, path: Path) {
  let stat = fs.stat(path, follow_symlinks: false)?
  guard stat.kind == "file" and stat.size == pin.size and file_hash(path)? == pin.sha256 else {
    fail "native-kit locked asset size or SHA256 mismatch"
  }
  ()
}

proc fetch_asset(pin: Locked, path: Path) {
  guard !path.exists(follow_symlinks: false) else { fail "native-kit input destination already exists" }
  checked(["curl", "--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--proto-redir", "=https",
           "--max-filesize", f"{pin.size}", "--connect-timeout", "20", "--max-time", "300", "--retry", "2", "--output", path.display(), pin.url])
  verify_asset(pin, path)
}

## Accept exact OCI JSON bytes or one display newline, then verify them.
export proc verify_oci(file: Path, expected: Str) {
  guard digest(expected) else { fail "native-kit malformed OCI digest" }
  if file_hash(file)? != expected {
    let data = file.read_text()?
    guard data.ends_with("\n") else { fail "native-kit raw OCI JSON digest mismatch" }
    file.write(data.byte_slice(0, length: data.byte_len() - 1))
    guard file_hash(file)? == expected else { fail "native-kit raw OCI JSON digest mismatch" }
  }
  ()
}

proc prepare(p: Paths, pin: Str) {
  guard capture(["git", "-C", p.source.display(), "rev-parse", "HEAD"])?.trim() == pin and
    capture(["git", "-C", p.buildlib.display(), "rev-parse", "HEAD"])?.trim() == BUILDLIB else {
    fail "native-kit checkout identity mismatch"
  }
  let host = system.uname()?
  guard host.sysname == "Linux" and host.machine == "x86_64" else { fail "native-kit requires Linux x86_64" }
  guard capture(["git", "-C", p.source.display(), "status", "--porcelain", "--untracked-files=all"])?.trim() == "" and
    capture(["git", "-C", p.buildlib.display(), "status", "--porcelain", "--untracked-files=all"])?.trim() == "" else {
    fail "native-kit checkout must be pristine"
  }
  checked(["git", "-C", p.source.display(), "diff", "--exit-code", "HEAD", "--", "dev/images.lock", "dev/crabc.lock",
           "dev/bootstrap/xsh-runtime.lock", "Dockerfile.test", ".github/tools.lock.json", "experiments/native-kit"])
  p.host.mkdir()
  p.receipts.mkdir()
  p.handoff.mkdir()
  p.inputs.mkdir()
  p.proof.mkdir()
  let tracked = capture(["git", "-C", p.source.display(), "ls-files", "-z", "--", "experiments/native-kit"])?
  for name in tracked.split("\0") {
    continue unless name.ends_with(".xsh") or name.ends_with(".sh")
    let item = p.source / name
    guard item.parent() == p.proof_source and fs.stat(item, follow_symlinks: false)?.kind == "file" else {
      fail "native-kit tracked proof input is not a regular direct child"
    }
    checked(["cp", item.display(), p.proof.display()])
  }
  for name in ["dev/images.lock", "dev/crabc.lock", "dev/bootstrap/xsh-runtime.lock", "Dockerfile.test"] {
    checked(["cp", (p.source / name).display(), p.inputs.display()])
  }
  let images = (p.inputs / "images.lock").read_lines()?
  guard images.len() == 2 and file_hash(p.inputs / "Dockerfile.test")? == images[1] and
    rx"^oci\.17166969\.xyz/xsh/test@sha256:[a-f0-9]{64}$".matches(images[0]) else {
    fail "native-kit test image lock does not match Dockerfile"
  }
  let index = p.receipts / "image-index.json"
  capture_file(["docker", "buildx", "imagetools", "inspect", "--raw", images[0]], index)
  verify_oci(index, images[0].split("@sha256:")[1])
  let candidates: List[Str] = collect {
    for entry in json.read(index)?.require(OciIndex)?.manifests {
      if let platform = entry.platform {
        yield entry.digest when platform.os == "linux" and platform.architecture == "amd64"
      }
    }
  }
  guard candidates.len() == 1 and oci_digest(candidates[0]) else { fail "native-kit OCI image platform ambiguous or invalid" }
  let image = f"{images[0].split("@")[0]}@{candidates[0]}"
  let manifest = p.receipts / "image-manifest.json"
  capture_file(["docker", "buildx", "imagetools", "inspect", "--raw", image], manifest)
  verify_oci(manifest, candidates[0].split(":")[1])
  checked(["docker", "pull", "--platform", "linux/amd64", image])
  guard capture(["docker", "image", "inspect", "--format", "{{.Os}}/{{.Architecture}}", image])?.trim() == "linux/amd64" else {
    fail "native-kit resolved OCI platform differs"
  }
  let config = json.read(manifest)?.require(OciManifest)?.config.digest
  let image_id = capture(["docker", "image", "inspect", "--format", "{{.Id}}", image])?.trim()
  guard oci_digest(config) and oci_digest(image_id) and image_id in [config, candidates[0], images[0].split("@")[1]] else {
    fail "native-kit image ID differs from verified OCI envelope"
  }
  (p.inputs / "image").write(image + "\n")
  let bootstrap = lock_row(p.inputs / "xsh-runtime.lock", "bootstrap")?
  let runtime = applet.current_exe()?.resolve()?
  verify_asset(bootstrap, runtime)
  checked(["cp", runtime.display(), (p.inputs / "xsh").display()])
  verify_asset(bootstrap, p.inputs / "xsh")
  (p.inputs / "xsh").chmod(0o755)
  checked([(p.inputs / "xsh").display(), "--startup"])
  capture_file([(p.inputs / "xsh").display(), "--version"], p.receipts / "bootstrap-version.txt")
  let crabc = lock_row(p.inputs / "crabc.lock", "Crabc")?
  fetch_asset(crabc, p.inputs / "crabc.tar.xz")
  (p.inputs / "crabc.identity").write(f"{crabc.sha256}\n{crabc.size}\n{crabc.revision}\n")
  let modules = p.buildlib / "src/buildlib/xsh"
  checked(["env", "XSH_PREPARED_CACHE=off", f"XSH_MODULE_PATH={modules}", (p.inputs / "xsh").display(),
           (p.proof / "prep-crabc.xsh").display(), "--", (p.inputs / "crabc.tar.xz").display(), (p.inputs / "crabc-extract").display(),
           crabc.sha256, f"{crabc.size}", crabc.revision])
  (p.inputs / f"crabc-extract/crabc-static-{TRIPLE}").rename(to: p.inputs / "crabc", overwrite: false)
  guard let forge = process.which("forge") else { fail "native-kit locked Forge unavailable" }
  checked(["sudo", "cp", "-a", forge.resolve()?.parent().parent().display(), (p.inputs / "forge").display()])
  checked(["sudo", "chown", "-R", "root:root", (p.inputs / "forge").display()])
  checked(["sudo", "chmod", "-R", "go-w", (p.inputs / "forge").display()])
  guard (p.inputs / "forge/lib/librustc_codegen_forge.so").kind()? == "file" else { fail "native-kit Forge backend unavailable" }
  checked(["cp", fp"{e"RUNNER_TEMP"?}/laputa-tools/selected.json".display(), p.receipts.display()])
  let tools_lock = p.source / ".github/tools.lock.json"
  let forge_sha = json.read(tools_lock)?.require(ToolsLock)?.tools.get("forge")?.assets.get(TRIPLE)?.sha256
  guard digest(forge_sha) else { fail "native-kit Forge lock digest invalid" }
  let envelope = f"revision={pin}\nimage-index={images[0]}\nimage={image}\nimage-id={config}\nbuildlib={BUILDLIB}\n" +
    f"buildlib-tree={tree_hash(modules, p.host)?}\nbootstrap={bootstrap.sha256}\ncrabc={crabc.sha256}\n" +
    f"forge-tree={tree_hash(p.inputs / "forge", p.host)?}\ncrabc-tree={tree_hash(p.inputs / "crabc", p.host)?}\n" +
    f"tools-lock={file_hash(tools_lock)?}\nforge-archive={forge_sha}\ncrabc-lock={file_hash(p.inputs / "crabc.lock")?}\nbootstrap-lock={file_hash(p.inputs / "xsh-runtime.lock")?}\n"
  print $envelope
  (p.inputs / "envelope.txt").write(envelope)
  (p.inputs / "envelope.sha256").write(file_hash(p.inputs / "envelope.txt")? + "\n")
  let cargo = capture(["docker", "run", "--rm", "--network", "none", "--platform", "linux/amd64", image, "rustup", "which", "cargo"])?.trim()
  guard rx"^/root/\.rustup/toolchains/[^/]+/bin/cargo$".matches(cargo) else { fail "native-kit Cargo path differs from pinned OCI toolchain" }
  (p.inputs / "cargo-path").write(cargo + "\n")
  (p.inputs / "empty-cargo").mkdir()
  (p.inputs / "no-cargo").write("", mode: 0o000)
  let space = fs.statvfs(p.host)?
  guard space.blocks_available * space.fragment_size / 1024 >= 16777216 else { fail "native-kit scratch below 16GiB" }
  ()
}

proc container_produce(pin: Str, crabc_sha: Str, crabc_size: Str, crabc_revision: Str, envelope: Str) {
  guard revision(pin) and digest(crabc_sha) and rx"^[1-9][0-9]*$".matches(crabc_size) and revision(crabc_revision) and digest(envelope) else {
    fail "native-kit container identity invalid"
  }
  guard let lld = process.which("rust-lld") else { fail "native-kit rust-lld unavailable" }
  checked(["env", "XSH_MODULE_PATH=/kit-producer-source/dev", BOOT, "/proof/producer.xsh", "--", "/kit-producer-source",
           "/kit-producer/work", "/opt/crabc", "/input/crabc.tar.xz", "/proof", "/opt/forge/bin/forge",
           "/opt/forge/lib/librustc_codegen_forge.so", BOOT, envelope, lld.display(), pin, crabc_sha, crabc_size, crabc_revision])
  capture_file(["env", "XSH_MODULE_PATH=/buildlib", BOOT, "/proof/transit.xsh", "--", "pack", "/kit-producer/work/kit",
                "/handoff/runtime-kit.tar.xz", pin], p"/handoff/pack.txt")
  checked(["cp", "/kit-producer/work/kit/manifest.json", "/handoff/manifest.json"])
}

pure mount(src: Path, destination: Str, readonly: Bool) -> List[Str] {
  ["--mount", f"type=bind,src={src},dst={destination}{if readonly {",readonly"} else {""}}"]
}

proc produce(p: Paths, pin: Str) {
  let image = (p.inputs / "image").read_text()?.trim()
  let envelope = (p.inputs / "envelope.sha256").read_text()?.trim()
  guard digest(envelope) and file_hash(p.inputs / "envelope.txt")? == envelope else { fail "native-kit envelope changed before producer" }
  let crabc = lock_row(p.inputs / "crabc.lock", "Crabc")?
  guard (p.inputs / "crabc.identity").read_text()? == f"{crabc.sha256}\n{crabc.size}\n{crabc.revision}\n" else {
    fail "native-kit Crabc acquisition identity changed"
  }
  verify_asset(crabc, p.inputs / "crabc.tar.xz")
  verify_asset(lock_row(p.inputs / "xsh-runtime.lock", "bootstrap")?, p.inputs / "xsh")
  let producer = p.host / "producer"
  producer.mkdir()
  checked(["sudo", "chown", "-R", "root:root", producer.display(), p.source.display(), p.handoff.display()])
  let argv = ["docker", "run", "--rm", "--init", "--platform", "linux/amd64", "--cap-drop", "ALL", "--security-opt", "no-new-privileges",
    @mount(p.proof, "/proof", true), @mount(p.buildlib / "src/buildlib/xsh", "/buildlib", true),
    @mount(p.inputs / "forge", "/opt/forge", true), @mount(p.inputs / "crabc", "/opt/crabc", true),
    @mount(p.inputs / "crabc.tar.xz", "/input/crabc.tar.xz", true), @mount(p.inputs / "xsh", "/opt/xsh/xsh", true),
    @mount(p.source, "/kit-producer-source", false), @mount(producer, "/kit-producer", false), @mount(p.handoff, "/handoff", false),
    "-e", "XSH_PREPARED_CACHE=off", "-e", "LC_ALL=C", "-e", "XSH_MODULE_PATH=/buildlib", "-e", "FORGE_HOME=/tmp/forge-home",
    "-e", "GIT_CONFIG_COUNT=1", "-e", "GIT_CONFIG_KEY_0=safe.directory", "-e", "GIT_CONFIG_VALUE_0=/kit-producer-source",
    "-w", "/kit-producer-source", image, BOOT, "/proof/distribution.xsh", "--", "container-produce",
    pin, crabc.sha256, f"{crabc.size}", crabc.revision, envelope]
  let command = argv.require(NonEmpty[Str])?
  let run_result = run.capture --text @command
  (p.receipts / "producer.log").write(run_result.stdout + run_result.stderr)
  print $run_result.stdout
  eprint $run_result.stderr
  guard run_result.status.ok else { fail f"native-kit producer failed with status {run_result.status.shell_code()?}" }
  let uid = capture(["id", "-u"])?.trim()
  let gid = capture(["id", "-g"])?.trim()
  checked(["sudo", "chown", "-R", f"{uid}:{gid}", p.handoff.display()])
  checked(["cp", (p.inputs / "envelope.txt").display(), (p.inputs / "envelope.sha256").display(), p.handoff.display()])
  let archive = p.handoff / "runtime-kit.tar.xz"
  let manifest_path = p.handoff / "manifest.json"
  let sha = file_hash(archive)?
  let size = fs.stat(archive)?.size
  let manifest_sha = file_hash(manifest_path)?
  guard (p.handoff / "pack.txt").read_text()? == f"archive_sha256={sha} archive_size={size} manifest_sha256={manifest_sha}\n" else {
    fail "native-kit pack receipt mismatch"
  }
  let manifest = json.read(manifest_path)?.require(KitManifest)?
  guard manifest.source_revision == pin and manifest.target == TRIPLE and manifest.profile == PROFILE and
    manifest.envelope == envelope and manifest.crabc_archive_sha256 == crabc.sha256 else { fail "native-kit producer manifest identity mismatch" }
  let translator = [member for member in manifest.members if member.name == "bin/native-lex"]
  guard translator.len() == 1 and translator[0].size > 0 and translator[0].mode == 0o755 and digest(translator[0].sha256) else {
    fail "native-kit unique translator identity missing"
  }
  let descriptor = p.handoff / "descriptor.json"
  descriptor.write(json.encode({schema: 1, identity: {runtime_revision: pin, target: TRIPLE, profile: PROFILE,
    toolchain_envelope: envelope, translator_sha256: translator[0].sha256}, archive: {sha256: sha, size: size}, manifest_sha256: manifest_sha}, pretty: true)? + "\n")
  let files = fs.children(p.handoff)?
  guard ([item.name for item in files] |> sort |> collect()) ==
    ["descriptor.json", "envelope.sha256", "envelope.txt", "manifest.json", "pack.txt", "runtime-kit.tar.xz"] and
    [item.name for item in files if item.kind != "file"].is_empty() else { fail "native-kit handoff inventory differs" }
  let pins = f"runtime_revision={pin}\ntranslator_sha256={translator[0].sha256}\nproducer_descriptor_sha256={file_hash(descriptor)?}\n" +
         f"archive_sha256={sha}\narchive_size={size}\nmanifest_sha256={manifest_sha}\nenvelope_sha256={envelope}\n"
  # A workflow_dispatch run has no caller to receive the step outputs.
  (p.receipts / "producer-pins.txt").write(pins)
  output(pins)
}

# Compiles the structural ratchets with the kit, and accepts the program only when it agrees with the interpreter.
proc ratchets(p: Paths) {
  let image = (p.inputs / "image").read_text()?.trim()
  let descriptor = p.handoff / "descriptor.json"
  let programs = p.host / "programs"
  let proof = p.host / "ratchets-proof"
  programs.mkdir()
  proof.mkdir()
  proof.chmod(0o700)
  checked(["sudo", "chown", "root:root", programs.display()])
  checked(["docker", "run", "--rm", "--init", "--network", "none", "--platform", "linux/amd64", "--cap-drop", "ALL",
    "--security-opt", "no-new-privileges", @mount(p.host / "producer/work/kit", "/kit", true),
    @mount(descriptor, "/descriptor.json", true), @mount(p.source, "/checkout", true), @mount(programs, "/programs", false),
    @mount(p.inputs / "forge", "/opt/forge", true), @mount(p.inputs / "crabc", "/opt/crabc", true),
    @mount(p.inputs / "xsh", BOOT, true), "-e", "XSH_PREPARED_CACHE=off", "-e", "LC_ALL=C", "-w", "/checkout", image,
    BOOT, "dev/build_native_ratchets.xsh", "--", "/kit", "/descriptor.json", file_hash(descriptor)?, "/checkout", "/programs"])
  checked(["sudo", "chown", "-R", f"{capture(["id", "-u"])?.trim()}:{capture(["id", "-g"])?.trim()}", programs.display()])
  checked([(p.inputs / "xsh").display(), (p.source / "dev/ci_native_program.xsh").display(), "--", "built-ratchets",
    "--repo", p.source.display(), "--work", proof.display(), "--interpreter", (p.inputs / "xsh").display(),
    "--program", (programs / f"ratchets-{TRIPLE}").display()])
}

## Name the immutable attempt-specific transport.
export pure artifact_name(pin: Str, run_id: Str, attempt: Str) -> Result[Str, Error] {
  guard revision(pin) and rx"^[1-9][0-9]*$".matches(run_id) and rx"^[1-9][0-9]*$".matches(attempt) else {
    fail "native-kit artifact name has invalid identity"
  }
  f"xsh-native-kit-{pin}-{TRIPLE}-{PROFILE}-{run_id}-{attempt}"
}

proc receipts(p: Paths) {
  p.receipts.mkdir()
  let work = p.host / "producer/work"
  if work.exists() and work.kind()? == "dir" {
    checked(["sudo", "find", work.display(), "-maxdepth", "1", "-type", "f", "-exec", "cp", "{}", p.receipts.display(), ";"])
    let manifest = work / "kit/manifest.json"
    let exists = run.status sudo test -f $manifest ?
    if exists.ok {
      checked(["sudo", "cp", manifest.display(), (p.receipts / "kit-manifest.json").display()])
    } else {
      guard exists.exited_with(1) else { fail "native-kit could not inspect producer manifest receipt" }
    }
  }
  let uid = capture(["id", "-u"])?.trim()
  let gid = capture(["id", "-g"])?.trim()
  checked(["sudo", "chown", "-R", f"{uid}:{gid}", p.source.display(), p.receipts.display()])
}

proc main(...args: List[Str]) {
  match args {
    ["prepare"] => { prepare(paths()?, checked_revision()?)? }
    ["produce"] => { produce(paths()?, checked_revision()?)? }
    ["ratchets"] => { ratchets(paths()?)? }
    ["name"] => { output(f"name={artifact_name(checked_revision()?, e"GITHUB_RUN_ID"?, e"GITHUB_RUN_ATTEMPT"?)?}\n")? }
    ["receipts"] => { receipts(paths()?)? }
    ["container-produce", pin, crabc_sha, crabc_size, crabc_revision, envelope] => {
      container_produce(pin, crabc_sha, crabc_size, crabc_revision, envelope)?
    }
    else => fail "expected prepare, produce, ratchets, name, receipts or container-produce"
  }
}
