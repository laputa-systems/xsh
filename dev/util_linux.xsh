##! The util-linux acceptance adapter behind `dev/util-linux/check.xsh`.
##!
##! It runs the qualified XSH products in the pinned x86-64 Linux image: the
##! inventory of the reference package, `xsht check` of chosen sources, the
##! private parity cases of the five cohort commands, and the self-test of its
##! own container cleanup. Every container run holds the native lease
##! (`dev/leases.xsh`); a container whose removal cannot be proven fences the
##! next run with a cleanup marker.

use leases

## The commands whose behaviour the campaign compares with util-linux.
export const COHORT = ["lslocks", "lsipc", "lsmem", "mountpoint", "namei"]

## The paths whose last commit names the Rust source of the runtime products.
export const RUST_INPUTS = [
  "src",
  "crates",
  "third_party",
  "Cargo.toml",
  "Cargo.lock",
  "build.rs",
  "tests/helpers",
  "rust-toolchain.toml",
  ".cargo",
]

## The products a qualified runtime directory holds.
export const RUNTIME_PRODUCTS = ["xsh", "xsht", "xsh-test-helper"]

## The case of each cohort command that `--require-positive-boundaries` runs.
export const POSITIVE_BOUNDARIES: Map[Str] = {
  lslocks: "test_lslocks_blocker_flock",
  lsipc: "test_lsipc_visibility_matches_for_owner_and_unprivileged_observer",
  lsmem: "test_lsmem_rooted_sparse_memory_attributes_and_output_modes",
  mountpoint: "test_mountpoint_private_same_device_bind_mount",
  namei: "test_namei_private_same_device_bind_mount_matches_reference",
}

## A group of private cases gets at least this many seconds in total.
export const GROUP_BUDGET_SECONDS = 120

## A group of private cases gets this many seconds for each case.
export const CASE_BUDGET_SECONDS = 5

## The longest time one exact native case may run.
export const CASE_LIMIT_MS = 30000

## The prefix of every container name this adapter owns.
export const CONTAINER_PREFIX = "xsh-util-linux-"

const IMAGE_PIN = rx"^[^@\s]+@sha256:[0-9a-f]{64}$"
const SOURCE_PATH = rx"^(?:core|tests/xsh|dev)/[A-Za-z0-9_./-]+\.xsh$"
const EXACT_SELECTOR = rx"^(?:core/tests/test-[a-z0-9-]+|tests/xsh/(?:[a-z0-9_-]+/)*[a-z0-9_-]+)\.xsh::test_[a-zA-Z0-9_]+$"
const CASE_DECLARATION = rx"(?m)^test (test_[A-Za-z0-9_]+)\s*\{"
const SINGLE_SUMMARY = rx"^test result: ok\. ([0-9]+) passed; ([0-9]+) failed; ([0-9]+) skipped$"
const SINGLE_CASE = rx"^(\S+) \.\.\. ok \S+$"
const RUNNING = rx"^running ([0-9]+) tests$"
const SUMMARY = rx"^test result: (ok|FAILED)\. ([0-9]+) passed; ([0-9]+) failed; ([0-9]+) skipped$"
const CASE_OUTCOME = rx"^(ok|FAILED|TIMEOUT|skipped: .+) ([0-9]+(?:\.[0-9]+)?ms|[0-9]+(?:\.[0-9]+)?s|[0-9]+m(?:[0-9]+s)?|[0-9]+h(?:[0-9]+m)?)$"
const HEX_DIGEST = rx"^[0-9a-f]{64}$"

## The entry script, relative to the checkout. The TERM control runs it in a
## child process.
export const ENTRY = "dev/util-linux/check.xsh"

## The internal mode of the entry script that the TERM control starts.
export const TERM_PROBE = "__term-probe"

const PRINTABLE = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~"
const HEX = "0123456789abcdef"
const COMMIT = rx"^[0-9a-f]{40}$"

const INVENTORY_SCRIPT = r"""
packages=$(awk -F: '$1=="P"{p=$2}$1=="V"{v=$2}$1=="o"{o=$2}$1=="c"{c=$2}NF==0{if(o=="util-linux"){if(v!="2.42.4-r3" || c!="087ea48145e24307010ba91f403c5ff8f402568c")exit 2;print p}p=v=o=c=""}' /lib/apk/db/installed)
test -n "$packages"
for package in $packages; do
  apk info -L "$package" | while IFS= read -r path; do
    case "$path" in bin/*|sbin/*|usr/bin/*|usr/sbin/*)
      case "${path#*/}" in */*) case "$path" in usr/bin/*|usr/sbin/*) ;; *) continue;; esac;; esac
      test -f "/$path" && test -x "/$path" || continue
      printf '%s\t/%s\t%s\n' "${path##*/}" "$path" "$package"
    esac
  done
done | sort
for command in lslocks lsipc lsmem mountpoint namei; do
  test "$("$command" --version)" = "$command from util-linux 2.42.4"
done
"""

## The shell prefix that runs a command in fresh IPC, mount and PID
## namespaces with a lock held outside them. The outer keeper is a
## `core/tests/fixtures` program, which slice P4 of the Python campaign owns.
export const PRIVATE_NAMESPACE = r"""
export XSH_UTIL_LINUX_PARENT_ipc=$(readlink /proc/self/ns/ipc)
export XSH_UTIL_LINUX_PARENT_mnt=$(readlink /proc/self/ns/mnt)
export XSH_UTIL_LINUX_PARENT_pid=$(readlink /proc/self/ns/pid)
for runner in /products/xsh /baseline/xsh /candidate/xsh; do test -x "$runner" && break; done
exec "$runner" /work/core/tests/fixtures/util-linux/contexts/identity_keeper.xsh outer -- unshare --mount --ipc --pid --fork --kill-child=KILL --mount-proc sh -ec '
  mount --make-rprivate /
  mount -t tmpfs -o size=32m tmpfs /dev/shm
  mount -t mqueue mqueue /dev/mqueue
  for ns in ipc mnt pid; do
    eval "parent=\$XSH_UTIL_LINUX_PARENT_$ns"
    test "$(readlink /proc/self/ns/$ns)" != "$parent"
  done
  export XSH_UTIL_LINUX_PRIVATE=1
  exec "$@"
' private
"""

# A finished Docker client run.
type Captured = {status: Status, stdout: Bytes, stderr: Bytes}

## A failure the command reports with exit status 1. The message holds the
## failure and any further failures, one per line.
export error CheckError = Failed(message: Str)

## What the adapter runs against: the checkout, the pinned image, the Docker
## client, the held native lease, and the pause between Docker polls.
export type Runtime = {root: Path, image: Str, docker: Str, lease: leases.NativeLease?, poll_ms: Int}

## The parsed command line. `mode` is the subcommand; the other fields hold
## the options it takes.
export type Request = {
  mode: Str,
  products: Path?,
  paths: List[Str],
  command: Str?,
  commands: Str?,
  all: Bool,
  case: Str?,
  require_positive_boundaries: Bool,
  probe: List[Str],
}

## The amd64 base image that `bench/consolidation/versions.lock.json` pins.
export proc pinned_image(root: Path) [fs, error] -> Result[Str, Error] {
  let lock = json.decode(fp"{root}/bench/consolidation/versions.lock.json".read_text()?)?.require(Map[Any])?
  let images = (lock.get("base_images") ?? null).require(Map[Any])?
  let image = (images.get("amd64") ?? null).require(Str)?
  guard IMAGE_PIN.matches(image) else {
    fail "versions.lock.json must pin the amd64 base image by registry reference and digest"
  }
  Ok(image)
}

## Bytes as text, with each byte that is not valid UTF-8 written as `\xNN`.
export pure escaped_text(data: Bytes) -> Str {
  if let Ok(text) = data.utf8() {
    return text
  }

  var out = ""
  for index in range(data.len()) {
    let code = data.byte_at(index) ?? 0
    out += if code == 10 { "\n" } else if code == 9 { "\t" } else { byte_text(code) }
  }

  out
}

## Bytes in the form Python's `repr` gives them: `b'...'`.
export pure bytes_repr(data: Bytes) -> Str {
  var out = "b'"
  for index in range(data.len()) {
    let code = data.byte_at(index) ?? 0
    out += if code == 92 {
      "\\\\"
    } else if code == 39 {
      "\\'"
    } else if code == 10 {
      "\\n"
    } else if code == 9 {
      "\\t"
    } else if code == 13 {
      "\\r"
    } else {
      byte_text(code)
    }
  }

  out + "'"
}

# A printable ASCII byte as itself, any other byte as `\xNN`.
pure byte_text(code: Int) -> Str {
  return PRINTABLE[code - 32..code - 31] when code >= 32 and code < 127

  "\\x" + HEX[code / 16..code / 16 + 1] + HEX[code % 16..code % 16 + 1]
}

## A list of names in the form Python's `repr` gives it: `['a', 'b']`.
export pure names_repr(names: List[Str]) -> Str {
  "[" + [f"'{name}'" for name in names].join(", ") + "]"
}

## The `docker run` argv for one container. The scratch directory is the
## container's `/t`.
export pure container_argv(
  rt: Runtime,
  name: Str,
  scratch: Path,
  script: Str,
  mounts: List[Str],
  capabilities: List[Str],
) -> NonEmpty[Str] {
  [
    rt.docker,
    "run",
    "--rm",
    "--mount",
    f"type=bind,source={scratch},target=/t",
    "--name",
    name,
    "--network=none",
    "--cpus=1",
    "--memory=1g",
    "--memory-swap=1g",
    "--pids-limit=128",
    "--user=0:0",
    "-e",
    "LC_ALL=C",
    "-e",
    "TZ=UTC",
    "-e",
    "TMPDIR=/t",
    @[
      word
      for mount in mounts
      for word in [
        "--mount",
        mount,
      ]
    ],
    @[f"--cap-add={capability}" for capability in capabilities],
    rt.image,
    "sh",
    "-ec",
    script,
  ]
}

## A new name for an owned container.
export proc container_name() [env, error] -> Result[Str, Error] {
  Ok(CONTAINER_PREFIX + random.bytes(16)?.sha256().hex()[0..32])
}

## Runs `script` in a fresh container of the pinned image and returns its
## stdout. A nonzero exit fails. The container and its scratch directory are
## removed afterwards; when the removal cannot be proven, the scratch stays and
## the native lease is fenced. Cancellation runs the same cleanup.
export proc container(
  rt: Runtime,
  script: Str,
  mounts: List[Str] = [],
  capabilities: List[Str] = [],
  timeout_ms = 30000,
  name: Str? = null,
) [fs, process, time, error, io] -> Result[Bytes, Error] {
  guard rt.lease != null else { fail "container execution requires the original native lease" }
  run_container(rt, script, mounts, capabilities, timeout_ms, name)
}

# The private TERM probe uses the same cleanup, but its parent owns the lease
# and performs authoritative cleanup and fencing when the probe returns.
proc run_container(
  rt: Runtime,
  script: Str,
  mounts: List[Str],
  capabilities: List[Str],
  timeout_ms: Int,
  name: Str?,
  scratch_path: Path? = null,
) [fs, process, time, error, io] -> Result[Bytes, Error] {
  let owned = name ?? container_name()?
  let scratch = scratch_path ?? fp"{rt.root}/.work/tmp/tmp{random.bytes(8)?.sha256().hex()[0..8]}"
  scratch.mkdir()
  scratch.chmod(0o755)
  let argv = container_argv(rt, owned, scratch, script, mounts, capabilities)
  var state = "running"
  defer {
    if state == "running" {
      # Only cancellation leaves the run unsettled: report the cleanup here,
      # after the signal hook's line, since no error can carry it.
      if let failure = cleanup(rt, owned, scratch, true) {
        let _ = io.write_stderr(failure + "\n")
      }
    }
  }
  let attempt = try run.capture --bytes --timeout=time.millis(timeout_ms) @argv
  var primary = null
  var output = b""
  match attempt {
    Ok(done) => {
      state = "done"
      let code = done.status.shell_code()?
      if code != 0 {
        primary = f"reference container exited {code}: stdout={escaped_text(done.stdout)} stderr={escaped_text(done.stderr)}"
      }

      output = done.stdout
    }
    Err(ProcessError.Timeout {..}) => {
      state = "timeout"
      primary = f"container {owned} timed out after {timeout_ms / 1000} seconds"
    }
    Err(failure) => {
      state = "failed"
      primary = failure.message
    }
  }

  let failure = cleanup(rt, owned, scratch, state == "timeout")
  if let reason = primary {
    let suffix = if let problem = failure { f"\ncleanup also failed for {owned}: {problem}" } else { "" }
    return Err(CheckError.Failed(reason + suffix))
  }

  if let problem = failure {
    return Err(CheckError.Failed(problem))
  }

  Ok(output)
}

# Removes the container and its scratch directory. Returns the failure text,
# with the marker failure on a second line, or null when both are gone. `late`
# allows for a container the daemon creates after the run was stopped.
proc cleanup(rt: Runtime, name: Str, scratch: Path, late: Bool) [fs, process, time, error] -> Str? {
  let removed = remove_container(rt, name, scratch, late)
  let problem = match removed {
    Ok(_) => {
      match scratch.remove() {
        Ok(_) => return null
        Err(failure) => return failure.message
      }
    },
    Err(failure) => failure.message,
  }
  guard let lease = rt.lease else {
    return f"{problem}\ncannot retain unresolved cleanup: cannot retain unresolved cleanup without the native lease"
  }
  match leases.mark_cleanup_unresolved(lease, f"container={name} scratch={scratch} cause={problem}") {
    Ok(_) => {}
    Err(failure) => return f"{problem}\ncannot retain unresolved cleanup: {failure.message}"
  }

  problem
}

# `docker rm --force` with the daemon's two races: a removal already in
# progress must finish, and after a timeout or cancellation the daemon can
# still create the container after the first removal reported it missing.
proc remove_container(rt: Runtime, name: Str, scratch: Path, late: Bool) [fs, process, time, error] {
  var result = run.capture --bytes --timeout=10s $rt.docker rm --force $name
  var failed = result.status.shell_code()? != 0
  if failed and b"is already in progress" in result.stderr and vanished(rt, name) {
    failed = false
  }

  if failed and b"No such container" in result.stderr and late {
    if let removal = remove_late(rt, name)? {
      result = removal
      failed = result.status.shell_code()? != 0
    }
  }

  if failed and ! (b"No such container" in result.stderr) {
    fail f"container cleanup failed for {name}; retain {scratch}: {bytes_repr(result.stderr)}"
  }

  Ok()
}

proc vanished(rt: Runtime, name: Str) [process, time, error] -> Result[Bool, Error] {
  for _ in range(100) {
    let inspect = run.capture --bytes --timeout=10s $rt.docker container inspect $name
    return Ok(true) when inspect.status.shell_code()? != 0 and b"No such container" in inspect.stderr
    time.sleep(time.millis(rt.poll_ms))
  }

  Ok(false)
}

proc remove_late(rt: Runtime, name: Str) [process, time, error] -> Result[Captured?, Error] {
  for _ in range(150) {
    let inspect = run.capture --bytes --timeout=10s $rt.docker container inspect $name
    if inspect.status.shell_code()? == 0 {
      let removal = run.capture --bytes --timeout=10s $rt.docker rm --force $name
      return Ok(Captured(...removal))
    }

    time.sleep(time.millis(rt.poll_ms))
  }

  Ok(null)
}

## Checks the util-linux package of the pinned image against
## `dev/util-linux/inventory.tsv`: the installed commands, their paths and
## packages, and the five cohort reference banners.
export proc inventory(rt: Runtime) [fs, process, env, time, error, io] {
  let actual = container(rt, INVENTORY_SCRIPT)?.utf8()?
  var installed: Map[Str] = {}
  for line in actual.lines() {
    let fields = line.split("\t")
    guard fields.len() == 3 else { fail f"malformed installed command row: {line}" }
    guard ! (fields[0] in installed) else { fail f"duplicate installed command: {fields[0]}" }
    installed[fields[0]] = f"{fields[1]}\t{fields[2]}"
  }

  guard [command for command in COHORT if ! (command in installed)].is_empty() else {
    fail "missing cohort reference command"
  }
  var expected: Map[Str] = {}
  for line in fp"{rt.root}/dev/util-linux/inventory.tsv".read_lines()?[1..] {
    let fields = line.split("\t")
    guard fields.len() == 5 else { fail f"invalid inventory row: {line}" }
    let command = fields[0]
    guard ! (command in expected) and fields[3] in ["cohort", "outside-cohort"] else {
      fail f"invalid inventory classification: {line}"
    }
    guard fields[4] in ["partial", "absent", "complete"] else { fail f"invalid implementation disposition: {line}" }
    let scoped = fields[3] == "cohort"
    let member = command in COHORT
    guard scoped == member else { fail f"incorrect cohort: {command}" }
    expected[command] = f"{fields[1]}\t{fields[2]}"
  }

  if expected != installed {
    let added = [command for command in installed.keys() if ! (command in expected)]
    let removed = [command for command in expected.keys() if ! (command in installed)]
    fail f"installed inventory changed; added={names_repr(added)}, removed={names_repr(removed)}"
  }

  print f"qualified util-linux 2.42.4-r3: {installed.len()} installed commands, five cohort references"
}

## The last commit that changed a Rust input. Fails when a Rust input differs
## from that commit or is untracked, since qualified products could not run it.
export proc runtime_source(root: Path) [process, error] -> Result[Str, Error] {
  let source = run.text git -C $root log -1 "--format=%H" HEAD -- @RUST_INPUTS
  guard COMMIT.matches(source.trim()) else { fail "cannot identify the commit of the current Rust inputs" }
  let changed = run.bytes git -C $root diff --name-only source.trim() -- @RUST_INPUTS
  let untracked = run.bytes git -C $root ls-files --others --exclude-standard -- @RUST_INPUTS
  guard changed.is_empty() and untracked.is_empty() else {
    fail "qualified products cannot execute changed Rust inputs"
  }
  Ok(source.trim())
}

## The directory of the products qualified for a Rust source commit.
export proc runtime_directory(root: Path, source: Str) [fs, error] -> Result[Path, Error] {
  Ok(fp"{leases.original_root(root)?}/.work/protected-products/util-linux-runtime-{source}")
}

## The product digests a qualified directory's receipt records for `source`.
export proc runtime_receipt(directory: Path, source: Str) [fs, error] -> Result[Map[Str], Error] {
  let receipt_path = fp"{directory}/receipt.json"
  guard leases.entry_kind(directory)? == "dir" and leases.entry_kind(receipt_path)? == "file" else {
    fail f"no qualified runtime products for Rust source {source}; run dev/util-linux/check.xsh qualify-runtime --products DIR"
  }
  let refused = f"runtime product receipt does not qualify Rust source {source}: {receipt_path}"
  let fields = json.decode(receipt_path.read_text()?)?.require(Map[Any]) ?? { |_|
    return Err(CheckError.Failed(refused))
  }
  guard fields.keys() == ["products", "schema", "source"] else { return Err(CheckError.Failed(refused)) }
  let schema = (fields.get("schema") ?? null).require(Int) ?? { |_| return Err(CheckError.Failed(refused)) }
  let named = (fields.get("source") ?? null).require(Str) ?? { |_| return Err(CheckError.Failed(refused)) }
  let products = (fields.get("products") ?? null).require(Map[Str]) ?? { |_| return Err(CheckError.Failed(refused)) }
  guard schema == 1 and named == source and products.keys() == (RUNTIME_PRODUCTS |> sort |> collect()) else {
    return Err(CheckError.Failed(refused))
  }
  guard [digest for digest in products.values() if ! HEX_DIGEST.matches(digest)].is_empty() else {
    return Err(CheckError.Failed(refused))
  }
  Ok(products)
}

## Fails unless each product in `directory` is a regular file with the
## expected SHA-256.
export proc verify_product_hashes(directory: Path, expected: Map[Str]) [fs, error] -> Result[Path, Error] {
  for name in expected.keys() {
    let executable = fp"{directory}/{name}"
    guard leases.entry_kind(executable)? == "file" else { fail f"unsafe qualified executable: {executable}" }
    guard hash.digest_file(executable, "sha256")?.hex() == (expected.get(name) ?? "") else {
      fail f"qualified product changed: {name}"
    }
  }

  Ok(directory)
}

## The qualified products for the current Rust source, after checking their
## receipt and digests.
export proc protected_products(root: Path) [fs, process, error] -> Result[Path, Error] {
  let source = runtime_source(root)?
  let directory = runtime_directory(root, source)?
  verify_product_hashes(directory, runtime_receipt(directory, source)?)
}

proc product_digest(product: Path) [fs, error] -> Result[Str, Error] {
  guard leases.entry_kind(product)? == "file" and fs.executable(fs.stat(product)?.mode) else {
    fail f"runtime product must be a regular executable file: {product}"
  }
  Ok(hash.digest_file(product, "sha256")?.hex())
}

## The receipt text, as Python's `json.dumps(receipt, sort_keys=True)` wrote it.
export pure receipt_text(source: Str, hashes: Map[Str]) -> Str {
  let products = [f"\"{name}\": \"{hashes.get(name) ?? ""}\"" for name in hashes.keys()].join(", ")
  f"{{\"products\": {{{products}}}, \"schema\": 1, \"source\": \"{source}\"}}"
}

proc write_receipt(directory: Path, text: Str) [fs, error] {
  let staged = fp"{directory}/.receipt.json.tmp"
  staged.write(text + "\n")
  staged.rename(to: fp"{directory}/receipt.json", overwrite: true)
}

## Copies the three runtime products into the directory for the current Rust
## source and writes their receipt. A directory that already qualifies the same
## products is kept; one that qualifies others is refused. A directory with the
## products and no receipt is qualified in place when it is `products` itself.
export proc qualify_runtime(root: Path, products: Path) [fs, process, env, error, io] -> Result[Path, Error] {
  let source = runtime_source(root)?
  let destination = runtime_directory(root, source)?
  guard leases.entry_kind(products)? == "dir" else {
    fail f"runtime products must be a non-symlink directory: {products}"
  }
  let resolved = products.resolve()?
  var hashes = {name: product_digest(fp"{resolved}/{name}")? for name in RUNTIME_PRODUCTS}
  let text = receipt_text(source, hashes)
  if leases.entry_kind(destination)? != null {
    let receipt_path = fp"{destination}/receipt.json"
    if leases.entry_kind(receipt_path)? != null {
      guard runtime_receipt(destination, source)? == hashes else {
        fail f"{destination} already qualifies other products; remove it to requalify"
      }
      let _ = verify_product_hashes(destination, hashes)?
    } else if leases.entry_kind(destination)? == "symlink" or resolved != destination.resolve()? {
      fail f"{destination} exists without a receipt; remove it or qualify it in place"
    } else {
      write_receipt(destination, text)
    }

    print $text
    return Ok(destination)
  }

  destination.parent().mkdir()
  let staging = fp"{destination.parent()}/.util-linux-runtime-{random.bytes(8)?.sha256().hex()[0..8]}"
  staging.mkdir()
  match stage_products(resolved, staging, hashes, text) {
    Ok(_) => {}
    Err(failure) => {
      let _ = staging.remove()
      return Err(failure)
    }
  }

  match staging.rename(to: destination) {
    Ok(_) => {}
    Err(failure) => {
      let _ = staging.remove()
      return Err(failure)
    }
  }

  print $text
  Ok(destination)
}

proc stage_products(products: Path, staging: Path, hashes: Map[Str], text: Str) [fs, error] {
  staging.chmod(0o755)
  for name in RUNTIME_PRODUCTS {
    let copied = fp"{staging}/{name}"
    let _ = fs.copy_file(fp"{products}/{name}", copied)?
    copied.chmod(fs.stat(fp"{products}/{name}")?.mode % 4096)
  }

  let _ = verify_product_hashes(staging, hashes)?
  for name in RUNTIME_PRODUCTS {
    guard product_digest(fp"{products}/{name}")? == (hashes.get(name) ?? "") else {
      fail f"runtime products changed while they were copied: {products}"
    }
  }

  write_receipt(staging, text)
}

## The read-only mounts of the checkout and the products.
export pure work_mounts(root: Path, products: Path) -> List[Str] {
  [f"type=bind,source={root},target=/work,readonly", f"type=bind,source={products},target=/products,readonly"]
}

# Fails unless the qualified products are the same after a run as before it.
# A failure of the run itself comes first, with the product failure after it.
proc recheck_products(
  rt: Runtime,
  products: Path,
  outcome: Result[Bytes, Error],
) [fs, process, error] -> Result[Bytes, Error] {
  let again = match protected_products(rt.root) {
    Ok(current) => if current == products { null } else { "execution product provider changed during native dispatch" },
    Err(failure) => failure.message,
  }
  match outcome {
    Ok(output) => {
      guard let problem = again else { return Ok(output) }
      fail problem
    }
    Err(failure) => {
      guard let problem = again else { return Err(failure) }
      fail f"{failure.message}\nproduct verification also failed: {problem}"
    }
  }
}

## Fails unless `paths` names one to eight XSH files of the checkout.
export proc check_source_paths(root: Path, paths: List[Str]) [fs, error] {
  guard paths.len() >= 1 and paths.len() <= 8 else { fail "source checks require one to eight explicit XSH files" }
  for name in paths {
    let parts = name.split("/")
    guard SOURCE_PATH.matches(name) and ! (".." in parts) and leases.entry_kind(fp"{root}/{name}", follow: true)? == "file" else {
      fail f"invalid source check path: {name}"
    }
  }
}

## Runs `xsht check` on the given sources with the qualified products.
export proc native_source(rt: Runtime, paths: List[Str]) [fs, process, env, time, error, io] -> Result[Bytes, Error] {
  check_source_paths(rt.root, paths)
  let products = protected_products(rt.root)?
  let script = "cd /work; " + shlex.join(["/products/xsht", "check", @paths])
  let output = recheck_products(rt, products, container(rt, script, mounts: work_mounts(rt.root, products)))?
  io.write_stdout_bytes(output)
  print f"source check passed: {paths.join(" ")}"
  Ok(output)
}

## Fails unless `selector` names one test of a core or language test file.
export pure valid_selector(selector: Str) -> Bool {
  EXACT_SELECTOR.matches(selector)
}

## Fails unless the output of `xsht test --exact selector` shows that one test
## ran, and that it was `selector` and passed.
export proc require_single_pass(selector: Str, output: Bytes) [error] -> Result[Str, Error] {
  let text = output as Str
  let lines = text.lines()
  let summaries = [SINGLE_SUMMARY.captures(line) for line in lines if SINGLE_SUMMARY.matches(line)]
  let cases = [SINGLE_CASE.captures(line)[1] for line in lines if SINGLE_CASE.matches(line)]
  let single = summaries.len() == 1 and summaries[0][1..] == ["1", "0", "0"]
  guard single and cases == [selector] else { fail f"native case did not execute exactly one passing behavior: {text}" }
  Ok(text)
}

## Runs one exact native test with the qualified products, in fresh private
## namespaces when `private`, and prints its output.
export proc native_case(
  rt: Runtime,
  selector: Str,
  private = false,
  timeout_ms = CASE_LIMIT_MS,
) [fs, process, env, time, error, io] -> Result[Bytes, Error] {
  guard timeout_ms > 0 and timeout_ms <= CASE_LIMIT_MS else {
    fail "exact native execution requires a positive timeout at most 30 seconds"
  }
  guard valid_selector(selector) else { fail f"invalid exact native selector: {selector}" }
  let products = protected_products(rt.root)?
  let command = f"/products/xsht test --exact {selector}"
  let script = "cd /work; " + (if private { PRIVATE_NAMESPACE.trim() + " " + command } else { command })
  let capabilities = if private { ["SYS_ADMIN"] } else { [] }
  let launched = container(rt, script, mounts: work_mounts(rt.root, products), capabilities:, timeout_ms:)
  let output = recheck_products(rt, products, launched)?
  let _ = require_single_pass(selector, output)?
  io.write_stdout_bytes(output)
  Ok(output)
}

## The tests a cohort command's native test file declares, in file order.
export proc case_names(root: Path, command: Str) [fs, error] -> Result[List[Str], Error] {
  let relative = f"core/tests/test-{command}.xsh"
  let source = fp"{root}/{relative}"
  guard leases.entry_kind(source, follow: true)? == "file" else { fail f"missing native behavior source: {relative}" }
  let names = declared_tests(source.read_text()?)
  guard ! names.is_empty() else { fail f"selector matched no behavior: {command}" }
  guard names.to_set().len() == names.len() else { fail f"native behavior selectors are duplicated: {command}" }
  Ok(names)
}

## The names of the `test NAME {` declarations in a test source.
export pure declared_tests(text: Str) -> List[Str] {
  [CASE_DECLARATION.captures(found.text)[1] for found in CASE_DECLARATION.find(text)]
}

## The exact selector of a cohort command's test.
export pure case_selector(command: Str, name: Str) -> Str {
  f"core/tests/test-{command}.xsh::{name}"
}

## The cohort commands a parity request selects.
export proc selected_commands(request: Request) [error] -> Result[List[Str], Error] {
  let commands = if request.all {
    COHORT
  } else if let command = request.command {
    [command]
  } else if let listed = request.commands {
    listed.split(",")
  } else {
    fail "parity requires a command selector"
  }
  guard ! commands.is_empty() and ! ("" in commands) else {
    fail "commands must name a nonempty subset of the cohort"
  }
  guard commands.to_set().len() == commands.len() else { fail "commands must be distinct" }
  let unknown = [command for command in commands if ! (command in COHORT)].to_set() |> sort |> collect()
  guard unknown.is_empty() else { fail f"commands are outside the cohort: {unknown.join(", ")}" }
  guard (request.case ?? "") == "" or commands.len() == 1 else { fail "a case selector requires one command" }
  Ok(commands)
}

## The test a parity request's `--case` names, without its file prefix.
export proc selected_case(request: Request, command: Str, names: List[Str]) [error] -> Result[Str?, Error] {
  guard let wanted = request.case else { return Ok(null) }
  let prefix = f"core/tests/test-{command}.xsh::"
  let name = if wanted.starts_with(prefix) { wanted[prefix.count_chars()..] } else { wanted }
  guard name in names else { fail f"selector matched no behavior: {command}::{wanted}" }
  Ok(name)
}

## The result of a native test run: the tests that passed and the skipped
## tests with their reasons.
export type SuiteResult = {passed: Int, skipped: List[Skip], selectors: List[Str]}

## A skipped test and the reason it gave.
export type Skip = {selector: Str, reason: Str}

## Reads `xsht test` output for exactly the `expected` selectors. Each must run
## once, the counts must agree, and nothing may fail.
export proc parse_native_suite(label: Str, expected: List[Str], output: Bytes) [error] -> Result[SuiteResult, Error] {
  guard ! expected.is_empty() else { fail f"selector matched no behavior: {label}" }
  guard expected.to_set().len() == expected.len() else { fail f"native behavior selectors are duplicated: {label}" }
  let text = output.utf8() ?? { |_| return Err(CheckError.Failed(f"native result was not UTF-8: {label}")) }
  let lines = text.lines()
  let running = [RUNNING.captures(line)[1] for line in lines if RUNNING.matches(line)]
  guard running.len() == 1 and running[0] == f"{expected.len()}" else {
    fail f"native runner selected an unexpected test count for {label}: {text}"
  }
  let summaries = [SUMMARY.captures(line) for line in lines if SUMMARY.matches(line)]
  guard summaries.len() == 1 and ! lines.is_empty() and SUMMARY.matches(lines[-1]) else {
    fail f"native runner omitted its final result summary for {label}: {text}"
  }
  var actual = []
  var skipped: List[Skip] = []
  var failed = 0
  for line in lines {
    guard let at = line.find(" ... ") else { continue }
    let selector = line[0..at]
    let raw = line[at + 5..]
    guard selector in expected else { fail f"native runner reported an unselected behavior: {line}" }
    guard CASE_OUTCOME.matches(raw) else { fail f"native runner reported a malformed behavior result: {line}" }
    actual += [selector]
    let outcome = CASE_OUTCOME.captures(raw)[1]
    continue when outcome == "ok"
    if outcome.starts_with("skipped: ") {
      let reason = outcome["skipped: ".count_chars()..].trim()
      guard reason != "" else { fail f"native skip omitted its reason: {line}" }
      skipped += [Skip(selector:, reason:)]
      continue
    }

    failed += 1
  }

  guard actual.to_set().len() == actual.len() and (actual |> sort |> collect()) == (expected |> sort |> collect()) else {
    fail f"native runner did not execute the selected behaviors exactly once: {text}"
  }
  let summary = summaries[0]
  let counts = [summary[2], summary[3], summary[4]]
  let wanted = [f"{expected.len() - skipped.len() - failed}", f"{failed}", f"{skipped.len()}"]
  guard summary[1] == "ok" and counts == wanted and failed == 0 else {
    fail f"native runner did not pass every non-skipped behavior: {text}"
  }
  Ok(SuiteResult(passed: expected.len() - skipped.len(), skipped:, selectors: actual))
}

## Reads the output of a cohort command's tests; a skip fails, since every
## parity behavior is mandatory. Returns the test names that passed.
export proc parse_native_group(command: Str, expected: List[Str], output: Bytes) [error] -> Result[List[Str], Error] {
  let selectors = [case_selector(command, name) for name in expected]
  let result = parse_native_suite(command, selectors, output)?
  if ! result.skipped.is_empty() {
    let shown = [f"('{entry.selector}', '{entry.reason}')" for entry in result.skipped].join(", ")
    let tuple = if result.skipped.len() == 1 { f"({shown},)" } else { f"({shown})" }
    fail f"native runner skipped a mandatory behavior for {command}: {tuple}"
  }

  Ok([selector.split("::")[1] for selector in result.selectors])
}

## The seconds a group of `count` private cases may take in total.
export pure group_budget_seconds(count: Int) -> Int {
  let scaled = CASE_BUDGET_SECONDS * count
  if scaled > GROUP_BUDGET_SECONDS { scaled } else { GROUP_BUDGET_SECONDS }
}

## Reads a monotonic clock in nanoseconds.
export type Clock = proc() [fs, env, time, error] -> Result[Int, Error]

## Runs one private case with at most `timeout_ms` and returns its output.
export type Dispatch = proc(rt: Runtime, selector: Str, timeout_ms: Int) [fs, process, env, time, error, io] -> Result[Bytes, Error]

proc monotonic() [fs, env, time, error] -> Result[Int, Error] {
  time.monotonic()
}

proc private_case(
  rt: Runtime,
  selector: Str,
  timeout_ms: Int,
) [fs, process, env, time, error, io] -> Result[Bytes, Error] {
  native_case(rt, selector, private: true, timeout_ms:)
}

## Runs each of a command's cases in a fresh private container, one at a time,
## within the group's budget. Returns the names that passed.
export proc run_group(
  rt: Runtime,
  command: Str,
  names: List[Str],
  clock: Clock = monotonic,
  dispatch: Dispatch = private_case,
) [fs, process, env, time, error, io] -> Result[List[Str], Error] {
  guard ! names.is_empty() else { fail f"selector matched no behavior: {command}" }
  guard names.to_set().len() == names.len() else { fail f"native behavior selectors are duplicated: {command}" }
  let budget = group_budget_seconds(names.len())
  let deadline = clock()? + budget * 1000000000
  let passed: List[Str] = collect {
    for name in names {
      let remaining = deadline - clock()?
      guard remaining > 0 else { fail f"private native acceptance exceeded {budget}s: {command}" }
      let limit = if remaining / 1000000 < CASE_LIMIT_MS { remaining / 1000000 } else { CASE_LIMIT_MS }
      guard limit > 0 else { fail f"private native acceptance exceeded {budget}s: {command}" }
      let output = case_selector(command, name) |> dispatch(rt, _, limit)?
      yield @parse_native_group(command, [name], output)?
    }
  }
  guard clock()? <= deadline else { fail f"private native acceptance exceeded {budget}s: {command}" }
  Ok(passed)
}

## Runs the private parity cases a request selects.
export proc parity(rt: Runtime, request: Request) [fs, process, env, time, error, io] {
  let commands = selected_commands(request)?
  var cases: Map[List[Str]] = {}
  var selected: Map[Str] = {}
  for command in commands {
    let names = case_names(rt.root, command)?
    cases[command] = names
    if let name = selected_case(request, command, names)? {
      selected[command] = name
    }
  }

  if request.require_positive_boundaries {
    for command in commands {
      let absent = f"required positive boundary is absent: {command}"
      let boundary = POSITIVE_BOUNDARIES.get(command) ?? { |_| return Err(CheckError.Failed(absent)) }
      guard boundary in (cases.get(command) ?? []) else { fail absent }
    }
  }

  for command in commands {
    if let Ok(name) = selected.get(command) {
      let _ = parse_native_group(command, [name], native_case(rt, case_selector(command, name), private: true)?)?
    } else {
      let passed = run_group(rt, command, cases.get(command) ?? [])?
      print f"{command}: {passed.len()} native behaviors passed"
    }
  }

  if request.require_positive_boundaries {
    for command in commands {
      # Every boundary was found above.
      let boundary = POSITIVE_BOUNDARIES.get(command)?
      if (selected.get(command) ?? "") != boundary {
        let _ = parse_native_group(
          command,
          [boundary],
          native_case(rt, case_selector(command, boundary), private: true)?,
        )?
      }
    }
  }
}

## The line the entry script writes when a signal stops it.
export pure cancelled_line(signal: Int) -> Str {
  f"cancelled by signal {signal}\n"
}

# The child half of the TERM control: runs a container that writes `ready`
# into `probe` and then waits for ever. The parent holds the native lease, so
# the child names the lease file without locking it.
proc term_probe(rt: Runtime, probe: Path, name: Str) [fs, process, env, time, error, io] {
  let _ = run_container(
    rt,
    "printf ready >/probe/ready; cat /probe/release",
    [f"type=bind,source={probe},target=/probe"],
    [],
    30000,
    name,
    scratch_path: fp"{probe.parent()}/container-scratch",
  )?
}

## Sends TERM to a child run of the entry script while its container runs,
## and fails unless the child removed the container before it exited 143.
export proc term_control(rt: Runtime) [fs, process, env, time, error, io] {
  guard let lease = rt.lease else { fail "TERM control requires the native lease" }
  let name = container_name()?
  let work = fp"{rt.root}/.work/tmp/term-control-{random.bytes(8)?.sha256().hex()[0..8]}"
  let probe = fp"{work}/probe"
  probe.mkdir()
  fs.mkfifo(fp"{probe}/release", 0o600)
  let stdout = fp"{work}/stdout"
  let stderr = fp"{work}/stderr"
  let exe = applet.current_exe()?
  let argv = [
    exe.display(),
    fp"{rt.root}/{ENTRY}".display(),
    "--",
    TERM_PROBE,
    probe.display(),
    name,
  ]
  let plan = process.command_argv(exe, argv, cwd: rt.root, stdout:, stderr:)
  let worker = spawn plan?
  let observed = observe_term(rt, worker, probe, name, stdout, stderr)
  let _ = worker.cancel(signal: "KILL", kill_after: 0ms)
  let removal = run.capture --bytes --timeout=10s $rt.docker rm --force $name
  if removal.status.shell_code()? != 0 and ! (b"No such container" in removal.stderr) {
    leases.mark_cleanup_unresolved(lease, f"TERM-control container={name} scratch={work} cause={bytes_repr(removal.stderr)}")
    fail f"TERM control cleanup unresolved: {name}"
  }
  match work.remove() {
    Ok(_) => {}
    Err(failure) => {
      leases.mark_cleanup_unresolved(lease, f"TERM-control container={name} scratch={work} cause={failure.message}")
      return Err(failure)
    }
  }

  observed?
  print "TERM control: owned container removed before guard release"
}

proc observe_term(
  rt: Runtime,
  worker: ProcessHandle,
  probe: Path,
  name: Str,
  stdout: Path,
  stderr: Path,
) [fs, process, time, error] {
  let ready = fp"{probe}/ready"
  let deadline = time.monotonic()? + 10000000000
  while ! (leases.entry_kind(ready)? == "file" and ready.read_bytes()? == b"ready") {
    let early = process.wait_timeout([worker], 20ms)?
    guard early == null and time.monotonic()? < deadline else {
      fail "TERM control container did not reach its readiness barrier"
    }
  }

  process.kill(worker.pid, signal: "TERM")
  guard let finished = process.wait_timeout([worker], 15s)? else { fail "TERM control failed: the child did not exit" }
  let code = finished.status.shell_code()?
  let errors = stderr.read_bytes()?
  guard code == 143 and errors == bytes.from_text(cancelled_line(15)) else {
    fail f"TERM control failed: status={code}, stdout={bytes_repr(stdout.read_bytes()?)}, stderr={bytes_repr(errors)}"
  }
  let inspect = run.capture --bytes --timeout=5s $rt.docker container inspect $name
  guard inspect.status.shell_code()? != 0 and b"No such container" in inspect.stderr else {
    fail f"TERM control left an owned container: {name}: {bytes_repr(inspect.stderr)}"
  }
  Ok()
}

## The harness self-test: the TERM control, then the support cases that check
## the comparator, raw arguments, signal observation and the private namespace.
export proc harness(rt: Runtime) [fs, process, env, time, error, io] {
  term_control(rt)
  for name in ["comparison_rejects_observable_mutants", "reference_preserves_raw_path_arguments"] {
    let _ = native_case(rt, f"core/tests/test-util-linux-support.xsh::test_util_linux_{name}")?
  }

  let _ = native_case(
    rt,
    "core/tests/test-util-linux-support.xsh::test_util_linux_observation_distinguishes_signal_from_shell_exit",
  )?
  let _ = native_case(
    rt,
    "core/tests/test-util-linux-support.xsh::test_util_linux_private_namespace_and_unprivileged_identity",
    private: true,
  )?
}

## The usage text of the entry script, or of one of its modes when `mode` is
## not empty, wrapped as the former Python adapter's `argparse` wrapped it.
export pure usage(mode: Str) -> Str {
  match mode {
    "" => "usage: check.xsh [-h] {inventory,harness,qualify-runtime,source,parity} ..."
    "inventory" => "usage: check.xsh inventory [-h] --check"
    "harness" => "usage: check.xsh harness [-h] --self-test"
    "qualify-runtime" => "usage: check.xsh qualify-runtime [-h] --products PRODUCTS"
    "source" => "usage: check.xsh source [-h] --check paths [paths ...]"
    else => [
      "usage: check.xsh parity [-h]",
      "                       (--command {lslocks,lsipc,lsmem,mountpoint,namei} |",
      "                       --commands COMMANDS | --all) [--case CASE]",
      "                       [--require-positive-boundaries]",
    ].join("\n")
  }
}

## A command line the entry script refuses, reported with exit status 2.
## `mode` names the mode whose options were refused, or is empty when the
## entry script refused the command line as a whole.
export error UsageError = Invalid(mode: Str, message: Str)

## The report of a refused command line, as `argparse` printed it.
export pure usage_report(refused: UsageError) -> Str {
  match refused {
    UsageError.Invalid {mode, message} => {
      let prog = if mode == "" { "check.xsh" } else { f"check.xsh {mode}" }
      f"{usage(mode)}\n{prog}: error: {message}\n"
    }
  }
}

# The request of the internal TERM probe mode, which carries only its
# arguments.
pure probe_request(mode: Str, probe: List[Str]) -> Request {
  Request(
    mode:,
    products: null,
    paths: [],
    command: null,
    commands: null,
    all: false,
    case: null,
    require_positive_boundaries: false,
    probe:,
  )
}

## Parses the entry script's arguments as the former Python adapter's `argparse`
## did: a mode, then its options as `--name value` or `--name=value`.
export pure parse_request(argv: List[Str]) -> Result[Request, UsageError] {
  guard ! argv.is_empty() else {
    fail .Invalid(mode: "", message: "the following arguments are required: mode")
  }
  let mode = argv[0]
  if mode == TERM_PROBE {
    guard argv.len() == 3 else {
      fail .Invalid(mode: "", message: "the TERM probe takes a probe directory and a name")
    }
    return Ok(probe_request(mode, argv[1..]))
  }

  let modes = ["inventory", "harness", "qualify-runtime", "source", "parity"]
  guard mode in modes else {
    let choices = [f"'{name}'" for name in modes].join(", ")
    fail .Invalid(mode: "", message: f"argument mode: invalid choice: '{mode}' (choose from {choices})")
  }
  var products = null
  var paths = []
  var command = null
  var commands = null
  var all = false
  var case = null
  var boundaries = false
  var flags = []
  var index = 1
  while index < argv.len() {
    let word = argv[index]
    index += 1
    let split = word.find("=")
    let name = if word.starts_with("--") and split != null { word[0..split] } else { word }
    let inline: Str? = if word.starts_with("--") and split != null { word[split + 1..] } else { null }
    let takes_value = name in ["--products", "--command", "--commands", "--case"]
    var value = ""
    if takes_value {
      if let given = inline {
        value = given
      } else {
        guard index < argv.len() else {
          fail .Invalid(mode:, message: f"argument {name}: expected one argument")
        }
        value = argv[index]
        index += 1
      }
    }

    let allowed = match mode {
      "inventory" => ["--check"],
      "harness" => ["--self-test"],
      "qualify-runtime" => ["--products"],
      "source" => ["--check"],
      else => ["--command", "--commands", "--all", "--case", "--require-positive-boundaries"],
    }
    if mode == "source" and ! word.starts_with("-") {
      paths += [word]
      continue
    }

    guard name in allowed else { fail .Invalid(mode: "", message: f"unrecognized arguments: {word}") }
    flags += [name]
    if name == "--products" {
      products = fp"{value}"
    } else if name == "--command" {
      guard value in COHORT else {
        let choices = [f"'{choice}'" for choice in COHORT].join(", ")
        fail .Invalid(mode:, message: f"argument --command: invalid choice: '{value}' (choose from {choices})")
      }
      command = value
    } else if name == "--commands" {
      commands = value
    } else if name == "--all" {
      all = true
    } else if name == "--case" {
      case = value
    } else if name == "--require-positive-boundaries" {
      boundaries = true
    }
  }

  let required = match mode {
    "inventory" => ["--check"],
    "harness" => ["--self-test"],
    "qualify-runtime" => ["--products"],
    "source" => ["--check"],
    else => [],
  }
  let missing = [flag for flag in required if ! (flag in flags)]
  if mode == "source" and paths.is_empty() {
    fail .Invalid(mode:, message: f"the following arguments are required: {[@missing, "paths"].join(", ")}")
  }

  guard missing.is_empty() else {
    fail .Invalid(mode:, message: f"the following arguments are required: {missing.join(", ")}")
  }
  if mode == "parity" {
    # `argparse` refuses the second selector it meets, naming the first.
    var chosen = []
    for flag in flags {
      if flag in ["--command", "--commands", "--all"] and ! (flag in chosen) {
        chosen += [flag]
      }
    }

    guard ! chosen.is_empty() else {
      fail .Invalid(mode:, message: "one of the arguments --command --commands --all is required")
    }
    guard chosen.len() == 1 else {
      fail .Invalid(mode:, message: f"argument {chosen[1]}: not allowed with argument {chosen[0]}")
    }
  }

  Ok(
    Request(mode:, products:, paths:, command:, commands:, all:, case:, require_positive_boundaries: boundaries, probe: []),
  )
}

## The exit status of a run of the entry script, after reporting any failure
## on stderr: 0, 1 for a failure, 2 for a refused command line and 75 when
## another run holds a lease.
export proc run_main(argv: List[Str]) [fs, process, env, time, error, io] -> Result[Int, Error] {
  let request = parse_request(argv) ?? { |refused|
    io.write_stderr(usage_report(refused))
    return Ok(2)
  }
  match dispatch(request) {
    Ok(_) => Ok(0)
    Err(leases.LeaseError.Busy {message}) => {
      io.write_stderr(message + "\n")
      Ok(75)
    }
    Err(failure) => {
      io.write_stderr(failure.message + "\n")
      Ok(1)
    }
  }
}

proc dispatch(request: Request) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  let top = run.text git rev-parse --show-toplevel
  let root = fp"{top.trim()}"
  let image = pinned_image(root)?
  if request.mode == TERM_PROBE {
    let rt = Runtime(root:, image:, docker: "docker", lease: null, poll_ms: 100)
    return term_probe(rt, fp"{request.probe[0]}", request.probe[1])
  }

  let lease = leases.native_lease(root)?
  let rt = Runtime(root:, image:, docker: "docker", lease:, poll_ms: 100)
  match request.mode {
    "inventory" => inventory(rt)
    "harness" => harness(rt)
    "qualify-runtime" => {
      let _ = qualify_runtime(root, request.products ?? p".")?
      Ok()
    }
    "source" => {
      let _ = native_source(rt, request.paths)?
      Ok()
    }
    else => parity(rt, request)
  }
}
