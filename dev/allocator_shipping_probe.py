"""Disposable comparison of two Linux distribution builds on ordinary inputs."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def sample(argv):
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        start = time.monotonic_ns()
        child = subprocess.Popen(argv, stdout=out, stderr=err)
        try:
            while True:
                pid, status, usage = os.wait4(child.pid, os.WNOHANG)
                if pid:
                    child.returncode = os.waitstatus_to_exitcode(status)
                    break
                if time.monotonic_ns() - start > 15_000_000_000:
                    raise TimeoutError(argv[0])
                time.sleep(0.0002)
            elapsed = time.monotonic_ns() - start
        finally:
            if child.returncode is None:
                child.kill()
                child.wait()
        out.seek(0)
        err.seek(0)
        stdout, stderr = out.read(), err.read()
        if child.returncode:
            raise RuntimeError((argv, child.returncode, stderr[:1000]))
        return stdout, stderr, round(elapsed / 1_000_000, 3), usage.ru_maxrss


def main():
    roots = tuple(Path(p).resolve() for p in sys.argv[1:])
    assert len(roots) == 2
    with tempfile.TemporaryDirectory() as raw:
        root = Path(raw)
        source = root / "rows.xsh"
        source.write_text(
            'let rows = [{name: "one", value: 19}, {name: "two", value: 23}]\n'
            'print ${rows[0].value + rows[1].value}\n'
        )
        json_script = root / "json.xsh"
        json_script.write_text("print json.encode(json.read(Path(args[0]))?)?\n")
        json_input = root / "rows.json"
        json_bytes = json.dumps([{"active": i % 2 == 0, "value": i} for i in range(4096)],
                                separators=(",", ":")).encode()
        json_input.write_bytes(json_bytes)
        for name, product, args, expected in [
            ("version", "xsh", ["--version"], None),
            ("small-typed", "xsh", [str(source)], b"42\n"),
            ("json", "xsh", [str(json_script), str(json_input)], json_bytes + b"\n"),
            ("check", "xsht", ["check", str(source)], None),
        ]:
            rows = []
            for iteration in range(7):
                pair = {}
                for arm in ([0, 1] if iteration % 2 == 0 else [1, 0]):
                    stdout, stderr, wall, peak = sample([str(roots[arm] / product), *args])
                    # xsht's textual timing summary is not a semantic output.
                    if name == "check":
                        if stdout or not stderr.startswith(b"xsht check: 1 file in ") or stderr.count(b"\n") != 1:
                            raise RuntimeError((stdout[:1000], stderr[:1000]))
                        stdout = b"one check accepted"
                    elif stderr:
                        raise RuntimeError(stderr[:1000])
                    if expected is not None and stdout != expected:
                        raise RuntimeError((name, stdout[:1000]))
                    pair[arm] = (stdout, wall, peak)
                if pair[0][0] != pair[1][0]:
                    raise RuntimeError((name, "allocator output mismatch"))
                if iteration != 0:
                    rows.append([pair[a][1:] for a in (0, 1)])
            print(json.dumps({"case": name, "arms": ["mimalloc", "xsh-allocator"],
                              "sample_fields": ["wall_ms", "peak_kib"], "pairs": rows,
                              "output_sha256": hashlib.sha256(pair[0][0]).hexdigest()}))


if __name__ == "__main__":
    main()
