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


if __name__ == "__main__":
    if sys.argv[1] == "stage":
        stage(Path(sys.argv[2]).resolve())
    elif sys.argv[1] == "run":
        run(Path(sys.argv[2]).resolve(), [Path(p).resolve() for p in sys.argv[4:]], sys.argv[3])
    else:
        raise SystemExit("expected stage or run")
