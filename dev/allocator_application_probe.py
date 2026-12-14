"""Pinned, offline application rows for the disposable allocator comparison."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from urllib.request import urlopen
from zipfile import ZipFile

from allocator_shipping_probe import sample

PINS = {
    "laputa": ("laputa-systems/laputa", "3ef1e24f6dc31c8bf0e8158de114d5557dc36c55"),
    "stuff": ("laputa-systems/stuff", "3b6825cadd45cd9fcf54ba8d61898f6d1020ccc2"),
    "usr": ("joshuarli/usr", "52ae93bc9e18eea444fb7bd0fe7b2d41ed140384"),
}
WHEEL = ("https://pypi.17166969.xyz/current/wheels/laputa_buildlib-0.13.0-py3-none-any.whl",
         66838, "5114239a80ddd3fced624d21704659d2b7bb6e4ca3079cc5601c4fce92fd1c60")


def git(root, *args):
    return subprocess.check_output(["git", "-C", str(root), *args], timeout=60)


def stage(root):
    root.mkdir()
    for name, (repo, commit) in PINS.items():
        checkout = root / name
        checkout.mkdir()
        git(checkout, "init", "-q")
        git(checkout, "fetch", "--quiet", "--no-tags", "--depth=1",
            f"https://github.com/{repo}.git", commit)
        git(checkout, "checkout", "--quiet", "--detach", "FETCH_HEAD")
        if git(checkout, "rev-parse", "HEAD").decode().strip() != commit:
            raise RuntimeError(f"{name} did not match its pin")
    url, size, digest = WHEEL
    wheel = root / "buildlib.whl"
    with urlopen(url, timeout=20) as source:
        data = source.read(size + 1)
    if len(data) != size or hashlib.sha256(data).hexdigest() != digest:
        raise RuntimeError("buildlib wheel does not match the pinned size and digest")
    wheel.write_bytes(data)
    modules = root / "buildlib"
    modules.mkdir()
    with ZipFile(wheel) as package:
        lock = root / "usr/bootstrap/xsh-library.lock"
        if lock.read_text().splitlines()[0].split() != ["wheel", url, str(size), digest]:
            raise RuntimeError("buildlib pin disagrees with usr's lock")
        for line in lock.read_text().splitlines()[1:]:
            record, name, expected = line.split()
            if record != "module" or Path(name).name != name or not name.endswith(".xsh"):
                raise RuntimeError("invalid module record")
            contents = package.read(f"buildlib/xsh/{name}")
            if hashlib.sha256(contents).hexdigest() != expected:
                raise RuntimeError(f"buildlib module {name} disagrees with usr's lock")
            (modules / name).write_bytes(contents)
    print(json.dumps({"application_pins": {key: pin[1] for key, pin in PINS.items()},
                      "buildlib_wheel_sha256": digest}), flush=True)



def make_fleet_workspace(root):
    repo = root / "laputa-systems/stuff"
    repo.mkdir(parents=True)
    git(repo, "init", "-q", "-b", "main")
    (repo / "TODO.md").write_text("# TODO\n\n- one open item\n")
    git(repo, "add", "TODO.md")
    subprocess.run(["git", "-C", str(repo), "-c", "user.name=qualify",
                    "-c", "user.email=qualify@example.invalid", "commit", "-qm", "fixture"],
                   env={**os.environ, "GIT_AUTHOR_DATE": "2026-01-01T00:00:00Z",
                        "GIT_COMMITTER_DATE": "2026-01-01T00:00:00Z"},
                   timeout=20, check=True)
    git(repo, "remote", "add", "origin", "https://github.com/laputa-systems/stuff.git")
    (repo / "dirty.txt").write_text("uncommitted\n")
    return repo


def run_fleet(root, binaries):
    stuff = root / "stuff"
    if git(stuff, "rev-parse", "HEAD").decode().strip() != PINS["stuff"][1]:
        raise RuntimeError("Stuff pin changed")
    if git(stuff, "status", "--porcelain"):
        raise RuntimeError("Stuff input is dirty")
    with tempfile.TemporaryDirectory() as work:
        work = Path(work)
        checkout = make_fleet_workspace(work / "workspace")
        for limit in (None, 1536 * 1024 * 1024):
            outcomes = []
            normalized = None
            for iteration in range(3):
                pair = {}
                for arm in ([0, 1] if iteration % 2 == 0 else [1, 0]):
                    binary = str(binaries[arm])
                    with tempfile.TemporaryDirectory(dir=work) as scratch:
                        scratch = Path(scratch)
                        env = {**os.environ, "HOME": str(scratch), "XDG_CACHE_HOME": str(scratch),
                               "REPOMOD_ROOT": str(work / "workspace"), "XSH_PREPARED_CACHE": "off",
                               "XSH_MODULE_PATH": str(stuff / "xsh")}
                        stdout, stderr, wall, peak = sample(
                            [binary, "xsh/fleet/qualify.xsh", binary, str(scratch / "receipt")],
                            cwd=stuff, env=env, timeout=120, address_limit=limit)
                    if (stderr or not stdout.endswith(b"qualification: passed\n")
                            or stdout.count(b"warm repeat identical, sha256 ") != 12
                            or b"negative control: a changed blocker reference differs\n" not in stdout
                            or b"observation caches: known head observed, neither cache changed\n" not in stdout):
                        raise RuntimeError(("Fleet oracle disagreed", stdout[:3000], stderr[:1000]))
                    if normalized is not None and stdout != normalized:
                        raise RuntimeError(("Fleet normalized output changed", stdout[:3000]))
                    normalized = stdout
                    if git(checkout, "status", "--porcelain") != b"?? dirty.txt\n" or git(stuff, "status", "--porcelain"):
                        raise RuntimeError("Fleet qualification changed a checkout")
                    pair[arm] = [wall, peak]
                outcomes.append([pair[0], pair[1]])
            print(json.dumps({"case": "stuff-fleet-qualification", "arms": ["mimalloc", "xsh-allocator"],
                              "address_space_limit_bytes": limit, "sample_fields": ["wall_ms", "peak_kib"],
                              "pairs": outcomes, "cli_rows": 12, "warm_repeats": 12,
                              "output_sha256": hashlib.sha256(normalized).hexdigest()}), flush=True)



def run_repomod(root, binaries):
    stuff = root / "stuff"
    command = "xsh/repomod/cli.xsh"
    repo = "laputa-systems/stuff"
    missing = "xsh-allocator-probe-no-such-package-20261214"
    expected = {
        "repository": repo, "branch": "main", "origin_valid": True, "dirty": True,
        "local": "dirty (1) on main", "untracked": 1, "staged": 0, "unstaged": 0,
        "ci_state": "unknown",
    }
    with tempfile.TemporaryDirectory() as scratch:
        scratch = Path(scratch)
        workspace = scratch / "workspace"
        checkout = make_fleet_workspace(workspace)
        for case, args, code, stderr in [
            ("repomod-status", ["status", "--offline", "--repo", repo, "--json"], 0, b""),
            ("repomod-substitute", ["tools", "substitute", "--json", "--", "ripgrep"], 0, b""),
            ("repomod-unknown", ["tools", "substitute", "--", missing], 1,
             f"repomod: no owned substitute for '{missing}'\n".encode()),
        ]:
            agreed = None
            pairs = []
            for iteration in range(4):
                pair = {}
                for arm in ([0, 1] if iteration % 2 == 0 else [1, 0]):
                    with tempfile.TemporaryDirectory(dir=scratch) as home:
                        directory = Path(home) / "repomod"
                        directory.mkdir()
                        visibility = directory / "visibility.json"
                        seed = json.dumps({"version": 1, "entries": {
                            repo: {"private": False, "fetched_at": 1767225600}}}).encode()
                        visibility.write_bytes(seed)
                        env = {**os.environ, "HOME": home, "XDG_CACHE_HOME": home,
                               "REPOMOD_ROOT": str(workspace), "XSH_PREPARED_CACHE": "off",
                               "XSH_MODULE_PATH": str(stuff / "xsh"),
                               "REPOMOD_CATALOG": str(stuff / "fleet/catalog.toml")}
                        out, err, wall, peak = sample(
                            [str(binaries[arm]), command, *args], cwd=stuff, env=env,
                            expected_status=code)
                        if list(directory.iterdir()) != [visibility] or visibility.read_bytes() != seed:
                            raise RuntimeError("repomod modified its offline cache")
                    if err != stderr:
                        raise RuntimeError((case, arm, "unexpected stderr", err[:1000]))
                    if case == "repomod-status":
                        rows = json.loads(out)
                        if len(rows) != 1 or any(rows[0].get(key) != value for key, value in expected.items()):
                            raise RuntimeError(("repomod status oracle disagreed", rows))
                        if rows[0]["release"]["state"] != "unknown":
                            raise RuntimeError("repomod unexpectedly had a cached release result")
                    elif case == "repomod-substitute":
                        if json.loads(out) != [{"producer": "laputa-systems/rg",
                                                "kind": "package:apk", "matched": "ripgrep"}]:
                            raise RuntimeError(("repomod substitute oracle disagreed", out))
                    elif out:
                        raise RuntimeError(("unknown repomod substitution produced stdout", out))
                    if agreed is not None and (out, err) != agreed:
                        raise RuntimeError((case, "repomod raw output changed"))
                    agreed = (out, err)
                    if git(checkout, "status", "--porcelain") != b"?? dirty.txt\n" or git(stuff, "status", "--porcelain"):
                        raise RuntimeError("repomod changed a checkout")
                    pair[arm] = [wall, peak]
                if iteration:
                    pairs.append([pair[0], pair[1]])
            print(json.dumps({"case": case, "arms": ["mimalloc", "xsh-allocator"], "exit": code,
                              "sample_fields": ["wall_ms", "peak_kib"], "pairs": pairs,
                              "output_sha256": hashlib.sha256(agreed[0]).hexdigest(),
                              "stderr_sha256": hashlib.sha256(agreed[1]).hexdigest()}), flush=True)


def run(root, binaries, target):
    laputa, usr = root / "laputa", root / "usr"
    for name, checkout in [("laputa", laputa), ("usr", usr)]:
        if git(checkout, "rev-parse", "HEAD").decode().strip() != PINS[name][1]:
            raise RuntimeError(f"{name} pin changed")
    # The catalog command also checks the full ordered inventory internally.
    entries = (laputa / "bench/catalog-x86_64-musl.txt").read_text().splitlines()
    expected_catalog = f"validated {len(entries)} packages including baselayout\n".encode()
    # The layers command emits no output on success. Independently check the
    # frozen Git inventory is populated and the selected layers are disjoint.
    precedence = []
    for layer in ("dotfiles/base", "dotfiles/linux"):
        paths = git(usr, "ls-files", "-z", "--", layer).split(b"\0")[:-1]
        if not paths:
            raise RuntimeError(f"empty layer {layer}")
        precedence.append({path.removeprefix(layer.encode() + b"/") for path in paths})
    if precedence[0] & precedence[1]:
        raise RuntimeError("duplicate owner in pinned Linux layers")
    for case, cwd, module_path, argv, expected in [
        ("laputa-catalog", laputa, laputa, ["bench/catalog.xsh"], expected_catalog),
        ("usr-layers", usr, root / "buildlib",
         ["tools/sync/sync.xsh", "--", str(usr), str(usr / "tools/sync/tools.lock.json"), target, "layers"], b""),
    ]:
        pairs = []
        for iteration in range(6):
            results = {}
            for arm in ([0, 1] if iteration % 2 == 0 else [1, 0]):
                with tempfile.TemporaryDirectory() as home:
                    env = {**os.environ, "HOME": home, "XDG_CACHE_HOME": home,
                           "XSH_MODULE_PATH": str(module_path), "XSH_PREPARED_CACHE": "off"}
                    stdout, stderr, wall, peak = sample([str(binaries[arm]), *argv], cwd=cwd, env=env)
                if stdout != expected or stderr:
                    raise RuntimeError((case, arm, stdout[:1000], stderr[:1000]))
                results[arm] = [wall, peak]
            if iteration:
                pairs.append([results[0], results[1]])
        print(json.dumps({"case": case, "arms": ["mimalloc", "xsh-allocator"],
                          "sample_fields": ["wall_ms", "peak_kib"], "pairs": pairs,
                          "output_sha256": hashlib.sha256(expected).hexdigest(),
                          "catalog_packages": len(entries), "layer_files": [len(p) for p in precedence]}), flush=True)

    run_fleet(root, binaries)
    run_repomod(root, binaries)


if __name__ == "__main__":
    if sys.argv[1] == "stage":
        stage(Path(sys.argv[2]).resolve())
    elif sys.argv[1] == "run":
        run(Path(sys.argv[2]).resolve(), [Path(p).resolve() for p in sys.argv[4:]], sys.argv[3])
    else:
        raise SystemExit("expected stage or run")
