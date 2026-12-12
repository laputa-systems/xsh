#!/usr/bin/env python3
from __future__ import annotations

import argparse
import contextlib
import contextvars
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import shutil
import shlex
import subprocess
import sys
import tempfile
import time
import uuid

sys.dont_write_bytecode = True

from leases import campaign_leases, ensure_lease_files, LEASE_NAMES, LeaseBusy, mark_cleanup_unresolved, original_root, require_native_lease, require_cargo_lease


ROOT = Path(__file__).resolve().parents[2]
IMAGE = json.loads((ROOT / "bench/consolidation/versions.lock.json").read_text(encoding="utf-8"))["base_images"]["amd64"]
if re.fullmatch(r"[^@\s]+@sha256:[0-9a-f]{64}", IMAGE) is None:
    raise ValueError("versions.lock.json must pin the amd64 base image by registry reference and digest")
COHORT = ("lslocks", "lsipc", "lsmem", "mountpoint", "namei")
PACKAGE_COMMIT = "087ea48145e24307010ba91f403c5ff8f402568c"
PRODUCT_SOURCE = ""
_BASELINE = None

RUST_INPUTS = ("src", "crates", "third_party", "Cargo.toml", "Cargo.lock", "build.rs", "tests/helpers", "rust-toolchain.toml", ".cargo")
RUNTIME_PRODUCTS = ("xsh", "xsht", "xsh-test-helper")


class Cancelled(Exception):
    def __init__(self, signum):
        super().__init__(f"cancelled by signal {signum}")
        self.signum = signum


@contextlib.contextmanager
def cancellation_scope():
    def cancel(signum, _frame):
        raise Cancelled(signum)
    previous = {number: signal.signal(number, cancel) for number in (signal.SIGINT, signal.SIGTERM)}
    try:
        yield
    finally:
        for number, handler in previous.items():
            signal.signal(number, handler)


def _container_vanished(name: str, attempts: int = 100) -> bool:
    for _ in range(attempts):
        inspect = subprocess.run(["docker", "container", "inspect", name], capture_output=True, timeout=10)
        if inspect.returncode and b"No such container" in inspect.stderr:
            return True
        time.sleep(0.1)
    return False


def _remove_late_container(name: str, attempts: int = 150) -> subprocess.CompletedProcess | None:
    for _ in range(attempts):
        inspect = subprocess.run(["docker", "container", "inspect", name], capture_output=True, timeout=10)
        if inspect.returncode == 0:
            return subprocess.run(["docker", "rm", "--force", name], capture_output=True, timeout=10)
        time.sleep(0.1)
    return None


@cancellation_scope()
def container(script: str, *, mounts: list[str] = (), capabilities: list[str] = (), timeout: int = 30, cpus: int = 1, memory_gib: int = 1) -> bytes:
    require_native_lease()
    from resources import FULL_SUITE_CPUS, FULL_SUITE_MEMORY_GIB, FULL_SUITE_PIDS_LIMIT
    full_suite = (cpus, memory_gib) == (FULL_SUITE_CPUS, FULL_SUITE_MEMORY_GIB)
    if (cpus, memory_gib) not in {(1, 1), (1, 4), (2, 8), (FULL_SUITE_CPUS, FULL_SUITE_MEMORY_GIB)}:
        raise ValueError("unsupported campaign container allocation")
    if full_suite or (cpus, memory_gib) == (2, 8):
        require_cargo_lease()
    pids_limit = FULL_SUITE_PIDS_LIMIT if full_suite else 128
    name = "xsh-util-linux-" + uuid.uuid4().hex
    argv = ["docker", "run", "--rm", "--name", name, "--network=none", f"--cpus={cpus}",
            f"--memory={memory_gib}g", f"--memory-swap={memory_gib}g", f"--pids-limit={pids_limit}", "--user=0:0",
            "-e", "LC_ALL=C", "-e", "TZ=UTC", "-e", "TMPDIR=/t"]
    for mount in mounts:
        argv.extend(["--mount", mount])
    for capability in capabilities:
        argv.append("--cap-add=" + capability)
    argv.extend([IMAGE, "sh", "-ec", script])
    primary = None
    scratch = tempfile.mkdtemp(dir=ROOT / ".work/tmp")
    os.chmod(scratch, 0o755)
    argv[3:3] = ["--mount", f"type=bind,source={scratch},target=/t"]
    try:
        result = subprocess.run(argv, capture_output=True, timeout=timeout)
        if result.returncode:
            raise RuntimeError(f"reference container exited {result.returncode}: stdout={result.stdout.decode(errors='backslashreplace')} stderr={result.stderr.decode(errors='backslashreplace')}")
        return result.stdout
    except BaseException as error:
        primary = error
        raise
    finally:
        removed = False
        try:
            cleanup = subprocess.run(["docker", "rm", "--force", name], capture_output=True, timeout=10)
            if cleanup.returncode and b"is already in progress" in cleanup.stderr and _container_vanished(name):
                cleanup = subprocess.CompletedProcess(cleanup.args, 0, b"", b"")
            if (cleanup.returncode and b"No such container" in cleanup.stderr
                    and isinstance(primary, (subprocess.TimeoutExpired, Cancelled))):
                cleanup = _remove_late_container(name) or cleanup
            if cleanup.returncode and b"No such container" not in cleanup.stderr:
                raise RuntimeError(f"container cleanup failed for {name}; retain {scratch}: {cleanup.stderr!r}")
            removed = True
            shutil.rmtree(scratch)
        except BaseException as error:
            if not removed:
                try:
                    mark_cleanup_unresolved(f"container={name} scratch={scratch} cause={error}")
                except BaseException as marker_error:
                    error.add_note(f"cannot retain unresolved cleanup: {marker_error}")
            if primary is None:
                raise
            primary.add_note(f"cleanup also failed for {name}: {error}")
            for note in getattr(error, "__notes__", ()):
                primary.add_note(note)


INVENTORY_SCRIPT = r'''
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
'''


def inventory() -> None:
    actual = container(INVENTORY_SCRIPT).decode("utf-8")
    installed = {}
    for line in actual.splitlines():
        command, path, package = line.split("\t")
        if command in installed:
            raise ValueError(f"duplicate installed command: {command}")
        installed[command] = (path, package)
    if not set(COHORT).issubset(installed):
        raise ValueError("missing cohort reference command")
    expected = {}
    path = ROOT / "dev/util-linux/inventory.tsv"
    for line in path.read_text().splitlines()[1:]:
        command, executable, package, scope, disposition = line.split("\t")
        if command in expected or scope not in {"cohort", "outside-cohort"}:
            raise ValueError(f"invalid inventory classification: {line}")
        if disposition not in {"partial", "absent", "complete"}:
            raise ValueError(f"invalid implementation disposition: {line}")
        if (scope == "cohort") != (command in COHORT):
            raise ValueError(f"incorrect cohort: {command}")
        expected[command] = (executable, package)
    if expected != installed:
        raise ValueError(f"installed inventory changed; added={sorted(installed.keys()-expected.keys())}, removed={sorted(expected.keys()-installed.keys())}")
    print(f"qualified util-linux 2.42.4-r3: {len(installed)} installed commands, five cohort references")



def source_identity():
    import acceptance
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    tree = subprocess.check_output(["git", "rev-parse", "HEAD^{tree}"], cwd=ROOT, text=True).strip()
    dirty = subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=normal"], cwd=ROOT)
    return acceptance.SourceIdentity(commit, tree, not dirty)


def regression_selectors(source):
    import acceptance
    if source_identity() != source:
        raise ValueError("source changed before regression selection")
    return acceptance.declared_regression_selectors(ROOT)

def verify_product_hashes(directory: Path, expected_hashes: dict[str, str]) -> Path:
    for name, expected in expected_hashes.items():
        executable = directory / name
        if executable.is_symlink() or not executable.is_file():
            raise ValueError(f"unsafe qualified executable: {executable}")
        with executable.open("rb") as stream:
            actual = hashlib.file_digest(stream, "sha256").hexdigest()
        if actual != expected:
            raise ValueError(f"qualified product changed: {name}")
    return directory


def runtime_source() -> str:
    source = subprocess.check_output(["git", "log", "-1", "--format=%H", "HEAD", "--", *RUST_INPUTS], cwd=ROOT, text=True).strip()
    if re.fullmatch(r"[0-9a-f]{40}", source) is None:
        raise ValueError("cannot identify the commit of the current Rust inputs")
    changed = subprocess.check_output(["git", "diff", "--name-only", source, "--", *RUST_INPUTS], cwd=ROOT)
    untracked = subprocess.check_output(["git", "ls-files", "--others", "--exclude-standard", "--", *RUST_INPUTS], cwd=ROOT)
    if changed or untracked:
        raise ValueError("qualified products cannot execute changed Rust inputs")
    return source


def runtime_directory(source: str) -> Path:
    return original_root(ROOT) / ".work/protected-products" / f"util-linux-runtime-{source}"


def runtime_receipt(directory: Path, source: str) -> dict[str, str]:
    path = directory / "receipt.json"
    if directory.is_symlink() or not directory.is_dir() or path.is_symlink() or not path.is_file():
        raise ValueError(f"no qualified runtime products for Rust source {source}; run check.py qualify-runtime --products DIR")
    receipt = json.loads(path.read_text(encoding="utf-8"))
    products = receipt.get("products") if isinstance(receipt, dict) else None
    if (not isinstance(receipt, dict) or set(receipt) != {"schema", "source", "products"}
            or type(receipt["schema"]) is not int or receipt["schema"] != 1 or receipt["source"] != source
            or not isinstance(products, dict) or set(products) != set(RUNTIME_PRODUCTS)
            or not all(isinstance(digest, str) and re.fullmatch(r"[0-9a-f]{64}", digest) for digest in products.values())):
        raise ValueError(f"runtime product receipt does not qualify Rust source {source}: {path}")
    return products


def protected_products() -> Path:
    source = runtime_source()
    directory = runtime_directory(source)
    return verify_product_hashes(directory, runtime_receipt(directory, source))


def _product_digest(path: Path) -> str:
    if path.is_symlink() or not path.is_file() or not os.access(path, os.X_OK):
        raise ValueError(f"runtime product must be a regular executable file: {path}")
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def _write_receipt(directory: Path, receipt: dict) -> None:
    staged = directory / ".receipt.json.tmp"
    staged.write_text(json.dumps(receipt, sort_keys=True) + "\n", encoding="utf-8")
    os.replace(staged, directory / "receipt.json")


def qualify_runtime(products: Path) -> Path:
    source = runtime_source()
    destination = runtime_directory(source)
    if products.is_symlink() or not products.is_dir():
        raise ValueError(f"runtime products must be a non-symlink directory: {products}")
    products = products.resolve(strict=True)
    hashes = {name: _product_digest(products / name) for name in RUNTIME_PRODUCTS}
    receipt = {"schema": 1, "source": source, "products": hashes}
    if destination.exists() or destination.is_symlink():
        if (destination / "receipt.json").exists() or (destination / "receipt.json").is_symlink():
            if runtime_receipt(destination, source) != hashes:
                raise ValueError(f"{destination} already qualifies other products; remove it to requalify")
            verify_product_hashes(destination, hashes)
        elif destination.is_symlink() or products != destination.resolve(strict=True):
            raise ValueError(f"{destination} exists without a receipt; remove it or qualify it in place")
        else:
            _write_receipt(destination, receipt)
        print(json.dumps(receipt, sort_keys=True))
        return destination
    destination.parent.mkdir(parents=True, exist_ok=True)
    staging = Path(tempfile.mkdtemp(prefix=".util-linux-runtime-", dir=destination.parent))
    try:
        os.chmod(staging, 0o755)
        for name in RUNTIME_PRODUCTS:
            shutil.copy2(products / name, staging / name)
        verify_product_hashes(staging, hashes)
        if {name: _product_digest(products / name) for name in RUNTIME_PRODUCTS} != hashes:
            raise ValueError(f"runtime products changed while they were copied: {products}")
        _write_receipt(staging, receipt)
        os.rename(staging, destination)
    except BaseException:
        shutil.rmtree(staging, ignore_errors=True)
        raise
    print(json.dumps(receipt, sort_keys=True))
    return destination


def candidate_products():
    import release
    active = release.active_products(sys.modules[__name__])
    if active is None:
        raise ValueError("resource products require an active release scope")
    return active


def prepare_baseline(directory: Path) -> None:
    import release
    import resources

    directory = directory.resolve()
    if directory.exists():
        raise ValueError("baseline output already exists")
    source = source_identity()

    def save():
        products, context = candidate_products()
        signature = resources._product_signature(products)
        directory.mkdir(parents=True)
        for name, *_ in signature:
            shutil.copy2(products / name, directory / name)
        receipt = {
            "schema": 1,
            "commit": source.commit,
            "tree": source.tree,
            "profile": {"name": "release", "opt_level": 3, "lto": "thin", "codegen_units": 16},
            "target": resources.TARGET,
            "image": context.image,
            "products": {row[0]: row[-1].hex() for row in signature},
        }
        return receipt

    receipt = release.with_release_products(sys.modules[__name__], source, save)
    (directory / "receipt.json").write_text(json.dumps(receipt, sort_keys=True) + "\n")
    print(json.dumps(receipt, sort_keys=True))


@contextlib.contextmanager
def baseline_scope(directory: Path):
    import acceptance
    import resources

    global _BASELINE, PRODUCT_SOURCE
    if _BASELINE is not None:
        raise ValueError("baseline scope already active")
    if not directory.is_absolute() or directory.is_symlink() or not directory.is_dir():
        raise ValueError("baseline products must be an absolute non-symlink directory")
    directory = directory.resolve(strict=True)
    receipt = json.loads((directory / "receipt.json").read_text(encoding="utf-8"))
    if not isinstance(receipt, dict) or type(receipt.get("schema")) is not int or receipt["schema"] != 1:
        raise ValueError("invalid baseline receipt schema")
    if receipt.get("profile") != {"name": "release", "opt_level": 3, "lto": "thin", "codegen_units": 16}:
        raise ValueError("baseline receipt does not identify the release opt3 profile")
    if receipt.get("target") != resources.TARGET:
        raise ValueError("baseline receipt does not identify the accepted target")
    commit = receipt.get("commit")
    if not isinstance(commit, str) or re.fullmatch(r"[0-9a-f]{40}", commit) is None:
        raise ValueError("baseline receipt has invalid commit")
    tree = subprocess.check_output(["git", "rev-parse", f"{commit}^{{tree}}"], cwd=ROOT, text=True).strip()
    if receipt.get("tree") != tree or receipt.get("image") != IMAGE:
        raise ValueError("baseline receipt source or image differs")
    signature = resources._product_signature(directory)
    hashes = {row[0]: row[-1].hex() for row in signature}
    if receipt.get("products") != hashes:
        raise ValueError("baseline product hashes differ from receipt")
    context = acceptance.BuildContext(commit, "release", resources.TARGET, IMAGE, "mimalloc", "1cpu/1GiB")
    PRODUCT_SOURCE = commit
    _BASELINE = (directory, context, signature)
    try:
        yield
    finally:
        _BASELINE = None
        PRODUCT_SOURCE = ""


def baseline_products():
    import resources
    if _BASELINE is None:
        raise ValueError("resource products require an explicit baseline scope")
    directory, context, signature = _BASELINE
    if resources._product_signature(directory) != signature:
        raise ValueError("baseline products changed during their scoped use")
    return directory, context


def measure_resources():
    import release
    import resources
    runtime = sys.modules[__name__]
    return release.with_release_products(runtime, source_identity(), lambda: resources.measure(runtime))


def measure_timing(source):
    import resources
    require_cargo_lease()
    import release
    runtime = sys.modules[__name__]
    return release.with_release_products(runtime, source, lambda: resources.measure_timing(runtime, source))


def run_full_native(source):
    import resources
    return resources.run_full_native(sys.modules[__name__], source)


def run_host_boundaries(source):
    import resources
    return resources.run_host_boundaries(sys.modules[__name__], source)


def run_repository_contract(source):
    import resources
    return resources.run_repository_contract(sys.modules[__name__], source)


def run_docs(source):
    import resources
    return resources.run_docs(sys.modules[__name__], source)


_review_result = contextvars.ContextVar("util_linux_independent_review", default=None)
_review_scope_active = contextvars.ContextVar("util_linux_review_scope_active", default=False)


@contextlib.contextmanager
def independent_review(result):
    import acceptance
    if _review_scope_active.get():
        raise ValueError("independent review scopes cannot be nested")
    if not isinstance(result, acceptance.GateResult) or result.name != "adversarial-review":
        raise ValueError("independent review requires an actual adversarial-review gate result")
    if (result.status != 0 or result.failed or result.skipped or result.accounted_skips
            or result.executed <= 0 or result.passed != result.executed or not result.selectors):
        raise ValueError("independent review did not pass every reviewed item")
    if not result.source.clean or source_identity() != result.source:
        raise ValueError("independent review does not match the current clean source")
    token = _review_result.set(result)
    scope_token = _review_scope_active.set(True)
    try:
        yield
    finally:
        _review_result.reset(token)
        _review_scope_active.reset(scope_token)


def adversarial_review(source):
    result = _review_result.get()
    if result is None:
        raise ValueError("close requires an independent review for this invocation")
    if result.source != source or source_identity() != source or not source.clean:
        raise ValueError("independent review does not match the current clean source")
    _review_result.set(None)
    return result


def owned_cleanup(source):
    import acceptance
    require_native_lease()
    if source_identity() != source or not source.clean:
        raise ValueError("cleanup requires the current clean source")
    containers = subprocess.check_output(["docker", "ps", "--all", "--format", "{{.Names}}"], timeout=10)
    owned_containers = tuple(name for name in containers.splitlines() if name.startswith(b"xsh-util-linux-"))
    if owned_containers:
        raise ValueError(f"owned containers remain: {owned_containers!r}")
    processes = subprocess.check_output(["ps", "-eo", "pid=,comm=,args="], text=True, errors="surrogateescape", timeout=10)
    if not processes.strip():
        raise ValueError("process inventory is empty during cleanup")
    for line in processes.splitlines():
        fields = line.split(None, 2)
        if len(fields) != 3:
            raise ValueError(f"cannot classify process during cleanup: {line}")
        pid, command, arguments = fields
        if int(pid) == os.getpid():
            continue
        executable = Path(command).name
        if executable in {"xsh", "xsht", "xsh-test-helper", "cargo", "rustc", "python3", "docker"} and (
            "/.work/wt/util-linux-" in arguments or "/core/tests/fixtures/util-linux/" in arguments
        ):
            raise ValueError(f"owned process remains: {line}")
    infra = ensure_lease_files(original_root(ROOT))
    for name in LEASE_NAMES:
        path = infra / name
        descriptor = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
        try:
            unresolved = os.pread(descriptor, 19, 0) == b"cleanup-unresolved:"
        finally:
            os.close(descriptor)
        marker = path.with_suffix(".cleanup-unresolved")
        if unresolved or marker.exists() or marker.is_symlink():
            raise ValueError(f"unresolved cleanup remains: {path}")
    listing = subprocess.check_output(["git", "worktree", "list", "--porcelain", "-z"], cwd=ROOT)
    worktrees = tuple(Path(os.fsdecode(field.removeprefix(b"worktree ")))
                      for field in listing.split(b"\0") if field.startswith(b"worktree "))
    if ROOT not in worktrees:
        raise ValueError("worktree inventory omitted the current source")
    for worktree in worktrees:
        if not worktree.name.startswith("util-linux-"):
            continue
        changes = subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=normal"], cwd=worktree)
        if changes:
            raise ValueError(f"uncommitted campaign work remains: {worktree}")
    if source_identity() != source:
        raise ValueError("source changed during cleanup inspection")
    observations = ("remaining-owned-processes:0", "unresolved-markers:0", "lost-work:false")
    return acceptance.GateResult("cleanup", source, 0, len(observations), len(observations), 0, (), (), observations, ())


def close_gates():
    import release
    import resources
    runtime = sys.modules[__name__]
    return release.with_release_products(runtime, source_identity(), lambda: resources.close(runtime))


PRIVATE_NAMESPACE = r'''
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
'''


def _execution_products():
    import release
    active = release.active_products(sys.modules[__name__])
    return active[0] if active is not None else protected_products()


@contextlib.contextmanager
def _qualified_products():
    products = _execution_products()
    failure = None
    try:
        yield products
    except BaseException as error:
        failure = error
        raise
    finally:
        try:
            if _execution_products() != products:
                raise ValueError("execution product provider changed during native dispatch")
        except BaseException as error:
            if failure is None:
                raise
            failure.add_note(f"product verification also failed: {error}")


def native_source(paths: list[str]) -> bytes:
    if not paths or len(paths) > 8:
        raise ValueError("source checks require one to eight explicit XSH files")
    for name in paths:
        if not re.fullmatch(r"(?:core|tests/xsh|dev)/[A-Za-z0-9_./-]+\.xsh", name) or ".." in Path(name).parts or not (ROOT / name).is_file():
            raise ValueError(f"invalid source check path: {name}")
    with _qualified_products() as products:
        output = container("cd /work; " + shlex.join(["/products/xsht", "check", *paths]), mounts=[
            f"type=bind,source={ROOT},target=/work,readonly",
            f"type=bind,source={products},target=/products,readonly",
        ], timeout=30)
    print(output.decode("utf-8"), end="")
    print("source check passed: " + " ".join(paths))
    return output


def native_case(selector: str, *, private: bool = False, timeout: float = 30) -> bytes:
    if not 0 < timeout <= 30:
        raise ValueError("exact native execution requires a positive timeout at most 30 seconds")
    if not re.fullmatch(r"(?:core/tests/test-[a-z0-9-]+|tests/xsh/(?:[a-z0-9_-]+/)*[a-z0-9_-]+)\.xsh::test_[a-zA-Z0-9_]+", selector):
        raise ValueError(f"invalid exact native selector: {selector}")
    with _qualified_products() as products:
        command = f"/products/xsht test --exact {selector}"
        script = "cd /work; " + ((PRIVATE_NAMESPACE.rstrip() + " " + command) if private else command)
        output = container(script, mounts=[
            f"type=bind,source={ROOT},target=/work,readonly",
            f"type=bind,source={products},target=/products,readonly",
        ], capabilities=["SYS_ADMIN"] if private else [], timeout=timeout)
    text = output.decode("utf-8")
    summaries = re.findall(r"^test result: ok\. ([0-9]+) passed; ([0-9]+) failed; ([0-9]+) skipped$", text, re.MULTILINE)
    cases = re.findall(r"^(\S+) \.\.\. ok \S+$", text, re.MULTILINE)
    if summaries != [("1", "0", "0")] or cases != [selector]:
        raise ValueError(f"native case did not execute exactly one passing behavior: {text}")
    print(text, end="")
    return output


def native_batch(selectors):
    from batches import run_exact_batch
    known = tuple(selector for selector in regression_selectors(source_identity())
                  if not selector.endswith("test_util_linux_lsns_selects_and_releases_a_live_user_namespace"))
    with _qualified_products() as products:
        summaries = run_exact_batch(selectors, known_selectors=known, root=ROOT,
                                    products=products, container=container)
    for summary in summaries:
        print(f"{summary.selector}: {summary.passed} passed; {summary.failed} failed; {summary.skipped} skipped")
    return summaries


@contextlib.contextmanager
def _frozen_source():
    source = source_identity()
    if not source.clean:
        raise ValueError("private batch requires a clean frozen source")
    failure = None
    try:
        yield source
    except BaseException as error:
        failure = error
        raise
    finally:
        try:
            if source_identity() != source:
                raise ValueError("source changed during private batch")
        except BaseException as error:
            if failure is None:
                raise
            failure.add_note(f"source verification also failed: {error}")


def native_private_batch(selectors):
    import acceptance
    from batches import run_private_exact_batch
    with _frozen_source(), _qualified_products() as products:
        known = tuple(acceptance._case_selector(command, name)
                      for command in COHORT for name in acceptance._case_names(ROOT, command))
        summaries = run_private_exact_batch(selectors, known_selectors=known, root=ROOT,
                                            products=products, private_namespace=PRIVATE_NAMESPACE,
                                            container=container)
    for summary in summaries:
        print(f"{summary.selector}: {summary.passed} passed; {summary.failed} failed; {summary.skipped} skipped")
    return summaries


def harness() -> None:
    from controls import term_during_container, writable_target_bind
    subprocess.run([sys.executable, "-m", "unittest", "discover", "-s", "dev/util-linux", "-p", "test_*.py"],
                   cwd=ROOT, check=True, timeout=30,
                   env={**os.environ, "TMPDIR": str(ROOT / ".work/tmp"), "PYTHONDONTWRITEBYTECODE": "1"})
    term_during_container(ROOT)
    writable_target_bind(ROOT)
    for name in ("comparison_rejects_observable_mutants", "reference_preserves_raw_path_arguments"):
        native_case("core/tests/test-util-linux-support.xsh::test_util_linux_" + name)
    native_case("core/tests/test-util-linux-support.xsh::test_util_linux_observation_distinguishes_signal_from_shell_exit")
    native_case("core/tests/test-util-linux-support.xsh::test_util_linux_private_namespace_and_unprivileged_identity", private=True)


BASELINE_SCRIPT = r'''
cd /work
python3 - <<'PY'
import subprocess
for command in ("lslocks", "lsipc", "lsmem", "mountpoint", "namei"):
    reference = subprocess.run([command, "--version"], capture_output=True, timeout=5)
    candidate = subprocess.run(["/usr/bin/time", "-f", "%M", "-o", "/t/rss", "/products/xsh", f"/work/core/{command}.xsh", "--", "--version"], capture_output=True, timeout=5)
    with open("/t/rss") as resource:
        rss = resource.read().splitlines()[-1]
    print("\t".join([command, str(reference.returncode), reference.stdout.hex(), reference.stderr.hex(), str(candidate.returncode), candidate.stdout.hex(), candidate.stderr.hex(), rss]))
PY
'''


def baseline() -> None:
    with _qualified_products() as products:
        output = container(BASELINE_SCRIPT, mounts=[
            f"type=bind,source={ROOT},target=/work,readonly",
            f"type=bind,source={products},target=/products,readonly",
        ])
    rows = output.decode("ascii").splitlines()
    if len(rows) != 5:
        raise ValueError("baseline did not execute five command pairs")
    for expected, line in zip(COHORT, rows):
        command, ref_status, ref_out, ref_err, status, stdout, stderr, rss = line.split("\t")
        if command != expected or ref_status != "0" or bytes.fromhex(ref_err) or bytes.fromhex(ref_out) != f"{command} from util-linux 2.42.4\n".encode():
            raise ValueError(f"unqualified baseline reference: {command}")
        if not rss.isdecimal() or int(rss) <= 0:
            raise ValueError(f"missing peak RSS sample: {command}")
        source = ROOT / f"core/{command}.xsh"
        if source.is_file():
            if status != "0" or bytes.fromhex(stderr) or bytes.fromhex(stdout) != f"{command} (XSH core) 0.0.1\n".encode():
                raise ValueError(f"candidate version baseline differs: {command}")
            disposition = "implemented; ordinary behaviors require parity selectors"
        else:
            diagnostic = bytes.fromhex(stderr)
            if status != "2" or bytes.fromhex(stdout) or f"core/{command}.xsh".encode() not in diagnostic:
                raise ValueError(f"unaccounted missing-command baseline: {command}: {status}: {diagnostic!r}")
            disposition = "absent; ordinary behaviors remain open"
        print(f"{command}: {disposition}; reference=0 candidate={status} peak_rss_kib={rss}")
    print("five command pairs executed within the 30-second selector bound; timing gates remain separate")


def parity(args) -> None:
    import acceptance
    acceptance.parity(args, sys.modules[__name__])


def main() -> int:
    parser = argparse.ArgumentParser()
    modes = parser.add_subparsers(dest="mode", required=True)
    modes.add_parser("inventory").add_argument("--check", action="store_true", required=True)
    modes.add_parser("harness").add_argument("--self-test", action="store_true", required=True)
    for mode in ("baseline", "resources", "close"):
        mode_parser = modes.add_parser(mode)
        mode_parser.add_argument("--check", action="store_true", required=True)
        if mode in {"resources", "close"}:
            mode_parser.add_argument("--laputa-corpus", type=Path, required=True)
            mode_parser.add_argument("--baseline-products", type=Path, required=True)
    modes.add_parser("qualify-runtime").add_argument("--products", type=Path, required=True)
    prepare = modes.add_parser("prepare-baseline")
    prepare.add_argument("--output", type=Path, required=True)
    prepare.add_argument("--laputa-corpus", type=Path, required=True)
    source_parser = modes.add_parser("source")
    source_parser.add_argument("--check", action="store_true", required=True)
    source_parser.add_argument("paths", nargs="+")
    parity_parser = modes.add_parser("parity")
    selectors = parity_parser.add_mutually_exclusive_group(required=True)
    selectors.add_argument("--command", choices=COHORT)
    selectors.add_argument("--commands")
    selectors.add_argument("--all", action="store_true")
    parity_parser.add_argument("--case")
    parity_parser.add_argument("--require-positive-boundaries", action="store_true")
    args = parser.parse_args()
    try:
        with cancellation_scope(), campaign_leases(ROOT, native=True, cargo=args.mode in {"resources", "close", "prepare-baseline"}):
            if args.mode == "inventory":
                inventory()
            elif args.mode == "harness":
                harness()
            elif args.mode == "baseline":
                baseline()
            elif args.mode == "qualify-runtime":
                qualify_runtime(args.products)
            elif args.mode == "prepare-baseline":
                import resources
                with resources._laputa_corpus_scope(args.laputa_corpus):
                    prepare_baseline(args.output)
            elif args.mode == "source":
                native_source(args.paths)
            elif args.mode == "parity":
                parity(args)
            else:
                import acceptance
                if args.mode in {"resources", "close"}:
                    import resources
                    with resources._laputa_corpus_scope(args.laputa_corpus), baseline_scope(args.baseline_products):
                        getattr(acceptance, args.mode)(sys.modules[__name__])
                else:
                    getattr(acceptance, args.mode)(sys.modules[__name__])
        return 0
    except Cancelled as error:
        print(str(error), file=sys.stderr)
        for note in getattr(error, "__notes__", ()):
            print(note, file=sys.stderr)
        return 128 + error.signum
    except LeaseBusy as error:
        print(str(error), file=sys.stderr)
        return 75
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        print(str(error), file=sys.stderr)
        for note in getattr(error, "__notes__", ()):
            print(note, file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
