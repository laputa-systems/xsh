"""Check observable parity, then measure fresh processes in one pinned image."""

import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import selectors
import shutil
import signal
import statistics
import subprocess
import sys
import time

from fixtures import digest, matches_expected, snapshot

HERE = Path(__file__).resolve().parent
WORKLOADS = ("startup", "spawn", "pipeline", "directory", "json")
TOOLS = ("xsh", "dash", "bash", "nushell", "ysh", "elvish", "python")
BINARIES = {"dash": "/opt/comparators/bin/dash", "bash": "/bin/bash", "nushell": "/opt/comparators/bin/nu", "ysh": "/opt/comparators/bin/ysh", "elvish": "/opt/comparators/bin/elvish", "python": "/usr/bin/python3"}
MEMORY_LIMIT_BYTES = 4 * 1024**3


class ProcessCleanupUnresolved(RuntimeError):
    def __init__(self, message, child_status):
        super().__init__(message)
        self.child_status = child_status


def argv_for(tool, workload, fixtures, xsh, bun=None):
    folder, extension = {"xsh": ("xsh", "xsh"), "dash": ("posix", "sh"), "bash": ("posix", "sh"), "nushell": ("nushell", "nu"), "ysh": ("ysh", "ysh"), "elvish": ("elvish", "elv"), "python": ("python", "py"), "bun": ("bun", "js")}[tool]
    options = {"bash": ["--noprofile", "--norc"], "nushell": ["--no-config-file"], "elvish": ["-norc"], "python": ["-I"]}.get(tool, [])
    executable = str(xsh) if tool == "xsh" else str(bun) if tool == "bun" else BINARIES[tool]
    argv = [executable, *options, str(HERE / folder / f"{workload}.{extension}")]
    if workload != "startup":
        if tool == "xsh":
            argv.append("--")
        argv.append(str(fixtures))
    if tool in ("dash", "bash") and workload == "json":
        argv.append(str(HERE / "python" / "json.py"))
    return argv


def order_for(round_index, sample_index, tools=TOOLS):
    # Cyclic rotations distribute position; reversals distribute adjacent pairs.
    offset = (round_index + sample_index // 2) % len(tools)
    order = list(tools[offset:] + tools[:offset])
    return order[::-1] if (round_index + sample_index) % 2 else order


def summarize_samples(samples, tool, workload):
    values = [row["wall_ns"] for row in samples if row["tool"] == tool and row["workload"] == workload]
    median = statistics.median(values)
    rounds = [[row["wall_ns"] for row in samples if row["tool"] == tool and row["workload"] == workload and row["round"] == index] for index in sorted({row["round"] for row in samples})]
    return {"samples": len(values), "median_ns": median, "mad_ns": statistics.median(abs(value - median) for value in values), "round_medians_ns": [statistics.median(round_values) for round_values in rounds]}


def collect_rss(tools, workloads, record, report, write_report):
    for workload in workloads:
        for sample_index in range(3):
            for tool in order_for(0, sample_index, tools):
                observation = record(tool, workload, rss=True)
                observation["sample"] = sample_index
                report["rss_samples"].append(observation)
                if not observation["equal"] or observation["max_rss_bytes"] is None:
                    write_report()
                    raise ValueError(f"RSS parity failed: {tool}/{workload}")
                del observation["stdout_base64"]
            write_report()
    report["method"]["rss"] = "three dedicated fresh processes per tool and workload; /usr/bin/time child wait4 peak; not aggregate process-tree RSS"
    for workload in workloads:
        for tool in tools:
            values = [row["max_rss_bytes"] for row in report["rss_samples"] if row["tool"] == tool and row["workload"] == workload]
            report["summary"][f"{tool}/{workload}"]["rss_median_bytes"] = statistics.median(values)
            report["summary"][f"{tool}/{workload}"]["rss_range_bytes"] = [min(values), max(values)]


def host_allowed_cpus():
    try:
        return sorted(os.sched_getaffinity(0))
    except AttributeError as error:
        raise ValueError("the benchmark host must expose its allowed CPU set") from error


def cgroup_memory_limit():
    paths = (Path("/sys/fs/cgroup/memory.max"), Path("/sys/fs/cgroup/memory/memory.limit_in_bytes"))
    for path in paths:
        try:
            value = path.read_text().strip()
        except FileNotFoundError:
            continue
        return None if value == "max" else int(value)
    raise ValueError("the benchmark container does not expose its cgroup memory limit")


def cgroup_memory_swap_limit():
    version_two = Path("/sys/fs/cgroup/memory.swap.max")
    try:
        value = version_two.read_text().strip()
    except FileNotFoundError:
        memory = Path("/sys/fs/cgroup/memory/memory.limit_in_bytes")
        combined = Path("/sys/fs/cgroup/memory/memory.memsw.limit_in_bytes")
        try:
            memory_bytes = int(memory.read_text().strip())
            combined_bytes = int(combined.read_text().strip())
        except FileNotFoundError as error:
            raise ValueError("the benchmark container does not expose its cgroup swap limit") from error
        return max(0, combined_bytes - memory_bytes)
    return None if value == "max" else int(value)


def validate_container_resources(cpu_id, memory_bytes, actual_cpu_ids, actual_memory_bytes, actual_swap_bytes):
    if actual_cpu_ids != [cpu_id]:
        raise ValueError(f"container CPU affinity differs from its cpuset: {actual_cpu_ids}")
    if memory_bytes != MEMORY_LIMIT_BYTES or actual_memory_bytes != memory_bytes:
        raise ValueError(f"container memory limit differs from the pinned {MEMORY_LIMIT_BYTES}-byte limit: {actual_memory_bytes}")
    if actual_swap_bytes != 0:
        raise ValueError(f"container swap limit must be zero: {actual_swap_bytes}")
    return {"cpuset_cpus": str(cpu_id), "affinity_cpus": actual_cpu_ids, "memory_limit_bytes": actual_memory_bytes, "memory_swap_limit_bytes": memory_bytes, "memory_swap_max_bytes": actual_swap_bytes}


def changes(before, after):
    return {path: {"before": before.get(path), "after": after.get(path)} for path in sorted(before.keys() | after.keys()) if before.get(path) != after.get(path)}


def invoke(argv, cwd, environment, timeout, measured=False, useful_prefix=None, clock_ns=time.perf_counter_ns,
           on_launch=None, on_cleanup_verified=None):
    if useful_prefix is not None and (not isinstance(useful_prefix, bytes) or not useful_prefix):
        raise ValueError("useful output prefix must be nonempty bytes")
    if not hasattr(os, "pidfd_open"):
        raise ValueError("hostpipe sampling requires Linux pidfd ownership")
    before = snapshot(cwd)
    started = clock_ns() if measured else None
    spawning = True
    pending_signal = None
    def cancel(signum, _frame):
        nonlocal pending_signal
        if spawning:
            pending_signal = signum
            return
        if signum == signal.SIGINT:
            raise KeyboardInterrupt
        raise SystemExit(128 + signum)
    def defer(signum, _frame):
        nonlocal pending_signal
        if pending_signal is None:
            pending_signal = signum
    def raise_pending(primary):
        if pending_signal is None:
            return
        cancellation = KeyboardInterrupt() if pending_signal == signal.SIGINT else SystemExit(128 + pending_signal)
        if primary is not None:
            cancellation.add_note(f'earlier error: {primary}')
            for note in getattr(primary, '__notes__', ()):
                cancellation.add_note(note)
        raise cancellation from primary
    def set_handlers(handlers):
        mask = signal.pthread_sigmask(signal.SIG_BLOCK, set(handlers))
        try:
            for signum, handler in handlers.items():
                signal.signal(signum, handler)
        finally:
            signal.pthread_sigmask(signal.SIG_SETMASK, mask)
    deadline = time.monotonic() + timeout
    timed_out = False
    stdout, stderr = bytearray(), bytearray()
    first_useful = None
    useful_observed = False
    primary = None
    finished = None
    pidfd = None
    cpu_ns = None
    max_rss_bytes = None
    previous_signals = {signum: signal.signal(signum, cancel) for signum in (signal.SIGINT, signal.SIGTERM)}
    launch_prepared = on_launch is None
    try:
        if on_launch is not None:
            on_launch()
            launch_prepared = True
        process = subprocess.Popen(argv, cwd=cwd, env=environment, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
    except BaseException as error:
        set_handlers({signum: defer for signum in previous_signals})
        if launch_prepared and on_cleanup_verified is not None:
            try:
                on_cleanup_verified()
            except BaseException as cleanup:
                error.add_note(f'cleanup verification failed: {cleanup}')
        set_handlers(previous_signals)
        raise_pending(error)
        raise
    try:
        spawning = False
        if pending_signal is not None:
            signal_received, pending_signal = pending_signal, None
            cancel(signal_received, None)
        pidfd = os.pidfd_open(process.pid)
        with selectors.DefaultSelector() as selector:
            selector.register(pidfd, selectors.EVENT_READ, None)
            selector.register(process.stdout, selectors.EVENT_READ, stdout)
            selector.register(process.stderr, selectors.EVENT_READ, stderr)
            while selector.get_map():
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    timed_out = True
                    break
                for key, _ in selector.select(remaining):
                    if key.data is None:
                        selector.unregister(key.fileobj)
                        continue
                    chunk = os.read(key.fd, 65536)
                    if not chunk:
                        selector.unregister(key.fileobj)
                        continue
                    key.data.extend(chunk)
                    if not useful_observed and useful_prefix is not None and stdout.startswith(useful_prefix):
                        useful_observed = True
                        if measured:
                            first_useful = clock_ns() - started
        finished = clock_ns() if measured else None
    except BaseException as error:
        primary = error
    set_handlers({signum: defer for signum in previous_signals})
    try:
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        if hasattr(os, "wait4"):
            if pidfd is None:
                pidfd = os.pidfd_open(process.pid)
            with selectors.DefaultSelector() as selector:
                selector.register(pidfd, selectors.EVENT_READ)
                if not selector.select(5):
                    raise subprocess.TimeoutExpired(argv, 5)
            _, status, usage = os.wait4(process.pid, 0)
            process.returncode = os.waitstatus_to_exitcode(status)
            cpu_ns = round((usage.ru_utime + usage.ru_stime) * 1_000_000_000)
            max_rss_bytes = usage.ru_maxrss * 1024
        else:
            process.wait(timeout=5)
        trailing_stdout, trailing_stderr = process.communicate(timeout=5)
        stdout.extend(trailing_stdout)
        stderr.extend(trailing_stderr)
        if on_cleanup_verified is not None:
            on_cleanup_verified()
    except BaseException as cleanup:
        if primary is not None:
            primary.add_note(f"process-group cleanup unresolved: {cleanup}")
        else:
            primary = ProcessCleanupUnresolved(
                f"process-group cleanup unresolved for {process.pid}; status={process.returncode}; stdout={bytes(stdout)!r}; stderr={bytes(stderr)!r}",
                process.returncode,
            )
            primary.__cause__ = cleanup
    finally:
        process.stdout.close()
        process.stderr.close()
        if pidfd is not None:
            os.close(pidfd)
        set_handlers(previous_signals)
    raise_pending(primary)
    if primary is not None:
        raise primary
    elapsed = finished - started if measured else None
    effects = changes(before, snapshot(cwd))
    return {"wall_ns": elapsed, "first_useful_stdout_ns": first_useful, "useful_stdout_observed": useful_observed, "useful_stdout_prefix_bytes": len(useful_prefix) if useful_prefix is not None else None, "cpu_ns": cpu_ns, "max_rss_bytes": max_rss_bytes, "resource_scope": "wait4_owned_leader" if cpu_ns is not None else None, "status": process.returncode, "timed_out": timed_out, "stdout_base64": base64.b64encode(stdout).decode(), "stderr_base64": base64.b64encode(stderr).decode(), "stdout_bytes": len(stdout), "stderr_bytes": len(stderr), "effects": effects}


def equivalent(observation, expected):
    return matches_expected(status=observation["status"], timed_out=observation["timed_out"],
                            stdout=base64.b64decode(observation["stdout_base64"]), stderr=observation["stderr_base64"],
                            effects=observation["effects"], expected=expected)


def validate_fixtures(root):
    pinned = json.loads((HERE / "versions.lock.json").read_text())["fixtures_sha256"]
    if digest(root / "manifest.json") != pinned:
        raise ValueError("fixture manifest differs from the pinned workload")
    manifest = json.loads((root / "manifest.json").read_text())
    actual = snapshot(root)
    del actual["manifest.json"]
    if actual != manifest:
        raise ValueError("fixture bytes, modes, entries, or symlink targets differ from manifest")
    return digest(root / "manifest.json")


def validate_measure_workloads(bun, measure, workloads):
    if bun is not None and measure and workloads and set(workloads) != set(WORKLOADS):
        raise ValueError("Bun measurement requires parity for all workloads")


def selected_tools(bun, bun_sha256, requested=None):
    if (bun is None) != (bun_sha256 is None):
        raise ValueError("--bun and --bun-sha256 must be supplied together")
    available = (*TOOLS, "bun") if bun is not None else TOOLS
    if bun is not None:
        if not re.fullmatch(r"[0-9a-f]{64}", bun_sha256) or not bun.is_file() or not os.access(bun, os.X_OK):
            raise ValueError("Bun executable or digest is invalid")
        if digest(bun) != bun_sha256:
            raise ValueError("Bun executable digest differs from --bun-sha256")
    if requested is None:
        return available
    if len(requested) != len(set(requested)):
        raise ValueError("a comparator was repeated")
    if any(tool not in available for tool in requested):
        raise ValueError("selected comparator is unavailable")
    if bun is not None and not {"xsh", "bun"}.issubset(requested):
        raise ValueError("Bun comparison requires XSH and Bun")
    return tuple(requested)


def identities(xsh, lock, source_commit, tools=TOOLS, bun=None):
    queries = {"bash": [BINARIES["bash"], "--version"], "python": [BINARIES["python"], "--version"], "nushell": [BINARIES["nushell"], "--version"], "ysh": [BINARIES["ysh"], "--version"], "elvish": [BINARIES["elvish"], "-version"]}
    result = {}
    if bun is not None:
        queries["bun"] = [str(bun), "--version"]
    for tool in tools:
        binary = xsh if tool == "xsh" else bun if tool == "bun" else Path(BINARIES[tool])
        version = subprocess.check_output(queries[tool], text=True, timeout=15).strip() if tool in queries else None
        if tool != "bun" and version and not re.search(r"(?<![\d.])" + re.escape(lock["versions"][tool]) + r"(?![\d.])", version):
            raise ValueError(f"{tool} version differs from lock: {version}")
        source_version = source_commit if tool == "xsh" else version if tool == "bun" else lock["versions"][tool]
        result[tool] = {"executable": str(binary), "resolved_executable": str(binary.resolve()), "sha256": digest(binary), "version_output": version, "source_version": source_version}
    return result


def inside(args):
    if not Path("/.dockerenv").exists() or not args.image_id or not args.base_image:
        raise ValueError("workloads must run inside the explicitly identified test image overlay")
    global WORKLOADS
    validate_measure_workloads(args.bun, args.measure, args.workload)
    WORKLOADS = tuple(args.workload or WORKLOADS)
    lock = json.loads((HERE / "versions.lock.json").read_text())
    architecture = {"x86_64": "amd64", "aarch64": "arm64"}[platform.machine()]
    if architecture in lock["base_images"] and args.base_image != lock["base_images"][architecture]:
        raise ValueError("comparator image parent differs from the committed architecture pin")
    if digest(HERE / "versions.lock.json") != digest(Path("/opt/comparators/source/versions.lock.json")):
        raise ValueError("comparator image was prepared with a different version lock")
    if digest(HERE / "sources.lock.json") != digest(Path("/opt/comparators/source/sources.lock.json")):
        raise ValueError("comparator image was prepared with a different source lock")
    cpu_id = int(args.cpuset_cpus)
    container_resources = validate_container_resources(cpu_id, args.memory_bytes, sorted(os.sched_getaffinity(0)), cgroup_memory_limit(), cgroup_memory_swap_limit())
    fixture_hash = validate_fixtures(args.fixtures)
    args.scratch.mkdir(parents=True, exist_ok=True)
    tools = selected_tools(args.bun, args.bun_sha256, args.tool)
    identities_record = identities(args.xsh, lock, args.source_commit, tools, args.bun)
    report = {
        "schema": 1,
        "mode": "measure" if args.measure else "parity",
        "source_commit": args.source_commit,
        "source_dirty": args.source_dirty,
        "image_id": args.image_id,
        "base_image": args.base_image,
        "platform": platform.platform(),
        "machine": platform.machine(),
        "target": {"x86_64": "x86_64-unknown-linux-musl", "aarch64": "aarch64-unknown-linux-musl"}[platform.machine()],
        "cpuinfo": Path("/proc/cpuinfo").read_text(),
        "clock": vars(time.get_clock_info("perf_counter")),
        "resources": {"host_allowed_cpus": [int(cpu) for cpu in args.host_cpus_allowed.split(",")], **container_resources},
        "fixtures_sha256": fixture_hash,
        "lock_sha256": digest(HERE / "versions.lock.json"),
        "sources_lock_sha256": digest(HERE / "sources.lock.json"),
        "harness_sha256": digest(Path(__file__)),
        "fixture_generator_sha256": digest(HERE / "fixtures.py"),
        "tools": identities_record,
        "scripts": {
            str(path.relative_to(HERE)): digest(path)
            for folder in ("xsh", "posix", "nushell", "ysh", "elvish", "python", "bun")
            for path in sorted((HERE / folder).glob("*")) if path.is_file()
        },
        "external_helpers": {
            path: digest(Path(path))
            for path in ("/usr/bin/printf", "/usr/bin/awk", "/usr/bin/find", "/usr/bin/sort", "/usr/bin/python3", "/usr/bin/time", "/bin/rm")
        },
        "parity": [],
        "samples": [],
        "rss_samples": [],
        "summary": {},
    }
    environments = {}
    directories = {}
    for tool in tools:
        for workload in WORKLOADS:
            key = (tool, workload)
            directory = args.scratch / f"{tool}-{workload}"
            directory.mkdir(exist_ok=False)
            for name in ("home", "tmp", "config", "cache", "data"):
                (directory / name).mkdir()
            directories[key] = directory
            environments[key] = {"PATH": "/opt/comparators/bin:/usr/local/bin:/usr/bin:/bin", "LC_ALL": "C", "LANG": "C", "TZ": "UTC", "HOME": str(directory / "home"), "TMPDIR": str(directory / "tmp"), "XDG_CONFIG_HOME": str(directory / "config"), "XDG_CACHE_HOME": str(directory / "cache"), "XDG_DATA_HOME": str(directory / "data"), "PYTHONDONTWRITEBYTECODE": "1", "NO_COLOR": "1"}
    report["environment"] = {f"{tool}/{workload}": value for (tool, workload), value in environments.items()}
    expected = {workload: (args.fixtures / "expected" / workload).read_bytes() for workload in WORKLOADS}

    def record(tool, workload, measured=False, rss=False):
        key = (tool, workload)
        argv = argv_for(tool, workload, args.fixtures, args.xsh, args.bun)
        peak = []
        report_path = directories[key] / "tmp" / "rss-kib"
        def collect_peak():
            try:
                peak.append(int(report_path.read_text().strip()) * 1024)
            finally:
                report_path.unlink(missing_ok=True)
        command = ["/usr/bin/time", "-f", "%M", "-o", str(report_path), *argv] if rss else argv
        observation = invoke(command, directories[key], environments[key], args.timeout, measured=measured,
                             useful_prefix=expected[workload].splitlines(keepends=True)[0],
                             on_cleanup_verified=collect_peak if rss else None)
        if rss:
            observation["max_rss_bytes"] = peak[0]
            observation["resource_scope"] = "time_wait4_child_peak"
        observation.update({"tool": tool, "workload": workload, "argv": command, "equal": equivalent(observation, expected[workload])})
        observation["failure_count"] = int(not observation["equal"])
        return observation

    def write_report():
        args.output.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")

    try:
        for workload in WORKLOADS:
            for tool in tools:
                observation = record(tool, workload)
                report["parity"].append(observation)
                write_report()
                if not observation["equal"]:
                    raise ValueError(f"observable parity failed: {tool}/{workload}; see {args.output}")
        report["method"] = {"rounds": args.rounds, "samples_per_tool_per_round": args.samples or 30, "startup_samples_per_tool_per_round": args.samples or 60, "filesystem": "warm", "process": "fresh", "timing": "serialized wall clock including process creation, script loading/checking, helpers, stdout/stderr capture", "first_useful_stdout": "first complete expected stdout line observed on the host pipe; not first byte", "order": "cyclic rotation with alternating reversal; offsets include round index", "warmups_per_tool_workload": 1}
        if args.measure:
            for workload in WORKLOADS:
                for tool in tools:
                    if not record(tool, workload)["equal"]:
                        raise ValueError(f"warmup parity failed: {tool}/{workload}")
                for round_index in range(args.rounds):
                    for sample_index in range(args.samples or (60 if workload == "startup" else 30)):
                        order = order_for(round_index, sample_index, tools)
                        for position, tool in enumerate(order):
                            observation = record(tool, workload, measured=True)
                            observation.update({"round": round_index, "sample": sample_index, "position": position, "order": order})
                            report["samples"].append(observation)
                            # Successful byte output is retained once in parity; sample hashes bind it.
                            observation["stdout_sha256"] = hashlib.sha256(base64.b64decode(observation["stdout_base64"])).hexdigest()
                            if observation["equal"]:
                                del observation["stdout_base64"]
                            else:
                                write_report()
                                raise ValueError(f"sample parity failed: {tool}/{workload}")
                        write_report()
                for tool in tools:
                    report["summary"][f"{tool}/{workload}"] = summarize_samples(report["samples"], tool, workload)
            collect_rss(tools, WORKLOADS, record, report, write_report)
        if validate_fixtures(args.fixtures) != fixture_hash:
            raise ValueError("fixtures changed during the run")
        report["complete"] = True
        write_report()
    finally:
        # The host also removes scratch on launch failure; no workload children survive timeout.
        shutil.rmtree(args.scratch)
    print(f"{len(report['parity'])} parity checks passed; {len(report['samples'])} timing samples")


def host(args):
    if not args.image or not args.xsh or not args.fixtures or not args.output or not args.scratch:
        raise ValueError("supply --image, --xsh, --fixtures, --output, and --scratch")
    for path in (args.output, args.scratch):
        if Path("/tmp") == path.resolve() or Path("/tmp") in path.resolve().parents:
            raise ValueError("results and scratch must live on disk outside /tmp")
    selected_tools(args.bun, args.bun_sha256, args.tool)
    validate_measure_workloads(args.bun, args.measure, args.workload)
    args.source_dirty = "dirty" if subprocess.check_output(["git", "status", "--porcelain"], cwd=HERE, text=True).strip() else "clean"
    image_info = json.loads(subprocess.check_output(["docker", "image", "inspect", args.image]))[0]
    image_id = image_info["Id"]
    base_image = image_info.get("Config", {}).get("Labels", {}).get("org.xsh.comparative.base")
    if not base_image or not re.fullmatch(r"(?:[^@]+@)?sha256:[0-9a-f]{64}", base_image):
        raise ValueError("image must be a prepared overlay of the immutable Dockerfile.test image")
    available_cpus = host_allowed_cpus()
    if not available_cpus:
        raise ValueError("the benchmark host has no allowed CPUs")
    cpu_id = available_cpus[0]
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.scratch.mkdir(parents=True, exist_ok=False)
    command = ["docker", "run", "--rm", "--init", "--network", "none", "--read-only", "--platform", "linux/" + image_info["Architecture"], "--cpuset-cpus", str(cpu_id), "--memory", str(MEMORY_LIMIT_BYTES), "--memory-swap", str(MEMORY_LIMIT_BYTES), "--user", f"{os.getuid()}:{os.getgid()}", "-v", f"{HERE}:/suite:ro", "-v", f"{args.xsh.resolve()}:/bench/xsh:ro", "-v", f"{args.fixtures.resolve()}:/fixtures:ro", "-v", f"{args.output.parent.resolve()}:/results", "-v", f"{args.scratch.resolve()}:/scratch", "-w", "/suite"]
    if args.bun is not None:
        command += ["-v", f"{args.bun.resolve()}:/bench/bun:ro"]
    command += [image_id, "/usr/bin/python3", "-B", "/suite/run.py", "--inside", "--xsh", "/bench/xsh", "--fixtures", "/fixtures", "--output", "/results/" + args.output.name, "--scratch", "/scratch/run", "--image-id", image_id, "--base-image", base_image, "--source-commit", args.source_commit, "--timeout", str(args.timeout), "--cpuset-cpus", str(cpu_id), "--host-cpus-allowed", ",".join(str(cpu) for cpu in available_cpus), "--memory-bytes", str(MEMORY_LIMIT_BYTES)]
    command += ["--rounds", str(args.rounds), "--source-dirty", args.source_dirty]
    if args.bun is not None:
        command += ["--bun", "/bench/bun", "--bun-sha256", args.bun_sha256]
    for tool in args.tool or []:
        command += ["--tool", tool]
    if args.samples:
        command += ["--samples", str(args.samples)]
    for workload in args.workload or []:
        command += ["--workload", workload]
    if args.measure:
        command += ["--measure"]
    try:
        subprocess.run(command, check=True)
    finally:
        shutil.rmtree(args.scratch)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--image")
    parser.add_argument("--xsh", type=Path)
    parser.add_argument("--bun", type=Path, help="include this Bun executable in the comparison")
    parser.add_argument("--bun-sha256", help="expected SHA-256 of the selected Bun executable")
    parser.add_argument("--tool", action="append", choices=(*TOOLS, "bun"), help="select a comparator; repeat to select more")
    parser.add_argument("--fixtures", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--scratch", type=Path)
    parser.add_argument("--source-commit", required=True)
    parser.add_argument("--measure", action="store_true")
    parser.add_argument("--workload", action="append", choices=WORKLOADS)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--samples", type=int)
    parser.add_argument("--source-dirty", default="unknown")
    parser.add_argument("--timeout", type=float, default=60)
    parser.add_argument("--inside", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument("--image-id", help=argparse.SUPPRESS)
    parser.add_argument("--base-image", help=argparse.SUPPRESS)
    parser.add_argument("--cpuset-cpus", help=argparse.SUPPRESS)
    parser.add_argument("--host-cpus-allowed", help=argparse.SUPPRESS)
    parser.add_argument("--memory-bytes", type=int, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.rounds < 1 or (args.samples is not None and args.samples < 1):
        parser.error("rounds and samples must be positive")
    inside(args) if args.inside else host(args)
