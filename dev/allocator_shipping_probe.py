"""Disposable comparison of two Linux distribution builds on ordinary inputs."""
import hashlib
import json
import os
import resource
import signal
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def sample(argv, *, cwd=None, env=None, timeout=15, address_limit=None, expected_status=0):
    def cap_address_space():
        resource.setrlimit(resource.RLIMIT_AS, (address_limit, address_limit))

    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        start = time.monotonic_ns()
        child = subprocess.Popen(argv, stdout=out, stderr=err, cwd=cwd, env=env,
                                 start_new_session=True,
                                 preexec_fn=cap_address_space if address_limit else None)
        try:
            while True:
                pid, status, usage = os.wait4(child.pid, os.WNOHANG)
                if pid:
                    child.returncode = os.waitstatus_to_exitcode(status)
                    break
                if time.monotonic_ns() - start > timeout * 1_000_000_000:
                    raise TimeoutError(argv[0])
                time.sleep(0.0002)
            elapsed = time.monotonic_ns() - start
        finally:
            if child.returncode is None:
                os.killpg(child.pid, signal.SIGKILL)
                child.wait()
        out.seek(0)
        err.seek(0)
        stdout, stderr = out.read(), err.read()
        if child.returncode != expected_status:
            raise RuntimeError((argv, child.returncode, stderr[:1000]))
        return stdout, stderr, round(elapsed / 1_000_000, 3), usage.ru_maxrss


def live_memory(child):
    status = Path(f"/proc/{child.pid}/status").read_text()
    fields = {"VmRSS", "VmHWM", "VmSize"}
    result = {}
    for line in status.splitlines():
        key, _, value = line.partition(":")
        if key in fields:
            amount, unit = value.split()
            if unit != "kB":
                raise RuntimeError(line)
            result[key] = int(amount)
    if result.keys() != fields:
        raise RuntimeError("missing live memory counters")
    return result


def idle_sample(binary, script, fixture, marker):
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        child = subprocess.Popen([str(binary), str(script), str(fixture), str(marker)],
                                 stdout=out, stderr=err)
        try:
            deadline = time.monotonic() + 10
            while not marker.exists() or marker.stat().st_size == 0:
                if child.poll() is not None or time.monotonic() > deadline:
                    err.seek(0)
                    raise RuntimeError(("idle marker unavailable", err.read(1000)))
                time.sleep(0.005)
            first = live_memory(child)
            time.sleep(2)
            later = live_memory(child)
            if child.wait(timeout=6) != 0:
                err.seek(0)
                raise RuntimeError(("idle child failed", err.read(1000)))
            out.seek(0)
            err.seek(0)
            if marker.read_bytes() != b"ready" or out.read() != b"42\n" or err.read():
                raise RuntimeError("idle fixture oracle disagrees")
            return {"first": first, "after_2s": later}
        finally:
            if child.poll() is None:
                child.kill()
                child.wait()



def dag_sample(binary, report):
    rows = {"empty-shared-cache", "prepared-hit"}
    argv = [str(binary), str(Path("dev/performance/worker_dag.xsh").resolve()),
            "--", "--xsh", str(binary), "--part", "rows", "--repeats", "1",
            "--row", "empty-shared-cache", "--row", "prepared-hit", "--json", str(report)]
    env = {**os.environ, "XSH_MODULE_PATH": str(Path("dev").resolve()),
           "XSH_PREPARED_CACHE": "off"}
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        child = subprocess.Popen(argv, stdout=out, stderr=err, env=env, start_new_session=True)
        try:
            status = child.wait(timeout=120)
        except subprocess.TimeoutExpired:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait()
            raise
        err.seek(0)
        if status or err.read(1):
            err.seek(0)
            raise RuntimeError(("worker DAG failed", binary, status, err.read(6000)))
    data = json.loads(report.read_bytes())
    with binary.open("rb") as program:
        binary_hash = hashlib.file_digest(program, "sha256").hexdigest()
    if data["xsh_sha256"] != binary_hash:
        raise RuntimeError("worker DAG used the wrong product")
    actual = {(row["row"], row["jobs"]): row for row in data["samples"]}
    if len(data["samples"]) != 4 or set(actual) != {(row, jobs) for row in rows for jobs in (1, 4)}:
        raise RuntimeError("worker DAG omitted a required row")
    for (row, jobs), sample in sorted(actual.items()):
        expected = "empty" if row == "empty-shared-cache" else "primed"
        if sample["workers"] != 16 or sample["cache"]["state"] != expected:
            raise RuntimeError(("worker DAG evidence mismatch", row, jobs, sample))
    return [value for _, value in sorted(actual.items())]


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
        tree = root / "tree"
        tree.mkdir()
        tree_rows = []
        for i in range(128):
            name = f"{i:03}.txt"
            payload = b"ordinary row\n"
            (tree / name).write_bytes(payload)
            tree_rows.append(f"{name}\tfile\t{len(payload)}\n")
        traversal = Path("dev/performance/fixtures/core-cases/traversal.xsh").resolve()
        parallel = root / "parallel.xsh"
        parallel.write_text(
            "let rows = range(512) |> par-map(jobs: 3) { |value| value * 10 }\n"
            "print json.encode(rows)?\n"
        )
        parallel_bytes = json.dumps(list(range(0, 5120, 10)), separators=(",", ":")).encode()
        for name, product, args, expected in [
            ("version", "xsh", ["--version"], None),
            ("small-typed", "xsh", [str(source)], b"42\n"),
            ("json", "xsh", [str(json_script), str(json_input)], json_bytes + b"\n"),
            ("frozen-traversal-command", "xsh", [str(traversal), str(tree)], "".join(tree_rows).encode()),
            ("parallel-stream", "xsh", [str(parallel)], parallel_bytes + b"\n"),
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

        idle_script = root / "idle.xsh"
        idle_script.write_text("""
proc use_rows(source: Path) [fs, error] -> Result[Str] {
  json.encode(json.read(source)?)
}
let source = Path(args[0])
let marker = Path(args[1])
let expected = source.read_text()?
for _ in range(6) {
  assert use_rows(source)? == expected
}
marker.write("ready")
time.sleep(4s)?
print 42
""")
        idle_pairs = []
        for iteration in range(3):
            pair = {}
            for arm in ([0, 1] if iteration % 2 == 0 else [1, 0]):
                pair[arm] = idle_sample(roots[arm] / "xsh", idle_script, json_input,
                                       root / f"ready-{iteration}-{arm}")
            idle_pairs.append([pair[0], pair[1]])
        print(json.dumps({"case": "idle-after-ordinary-json", "units": "KiB",
                          "arms": ["mimalloc", "xsh-allocator"], "pairs": idle_pairs}))

        # The canonical harness independently checks task outputs, receipts,
        # scheduling, and the cache state for both the cold and primed routes.
        # It cannot observe process-tree peak RSS; leave that field null.
        for iteration in range(3):
            for arm in ([0, 1] if iteration % 2 == 0 else [1, 0]):
                name = ["mimalloc", "xsh-allocator"][arm]
                evidence = dag_sample(roots[arm] / "xsh", root / f"dag-{iteration}-{arm}.json")
                for row in evidence:
                    print(json.dumps({"case": "worker-dag", "arm": name, "pair": iteration,
                                      "row": row["row"], "jobs": row["jobs"], "wall_s": row["wall"],
                                      "workers": row["workers"], "cache": row["cache"]["state"],
                                      "cache_evidence": row["cache"]["evidence"],
                                      "runtime_receipt": row["cache"]["runtime_receipt"],
                                      "tree_peak_kib": row["max_rss_kib"]}), flush=True)


if __name__ == "__main__":
    main()
