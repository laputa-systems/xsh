from __future__ import annotations

import importlib.util
import contextlib
import io
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
import unittest
from pathlib import Path
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[2]


def load_script(name: str):
    spec = importlib.util.spec_from_file_location(name, ROOT / "formal/scripts" / f"{name}.py")
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {name}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CHECK = load_script("check-fresh")
SANDBOX = load_script("check-sandbox")


class ParanoidCheckTests(unittest.TestCase):
    def test_checker_progress_survives_a_deadline(self):
        output = io.StringIO()
        errors = io.StringIO()
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(errors):
            status = CHECK.run_guarded(
                [sys.executable, "-c", "import signal; print('checker progress', flush=True); signal.pause()"],
                ROOT, os.environ.copy(), "checker", wall_limit_seconds=1,
            )
        self.assertEqual(status, 124)
        self.assertIn("checker progress", output.getvalue())
        self.assertIn("exceeded 1s", errors.getvalue())

    def test_deadline_covers_output_held_by_descendant_after_leader_exits(self):
        output = io.StringIO()
        errors = io.StringIO()
        with tempfile.TemporaryDirectory(dir=ROOT / ".work/tmp") as directory:
            ready = Path(directory) / "ready"
            stopped = Path(directory) / "stopped"
            descendant = (
                "import pathlib, signal, time\n"
                f"ready = pathlib.Path({str(ready)!r})\n"
                f"stopped = pathlib.Path({str(stopped)!r})\n"
                "def stop(*args):\n"
                "    stopped.touch()\n"
                "    raise SystemExit(0)\n"
                "signal.signal(signal.SIGTERM, stop)\n"
                "ready.touch()\n"
                "print('descendant ready', flush=True)\n"
                "time.sleep(3)\n"
            )
            leader = (
                "import pathlib, subprocess, sys, time\n"
                f"subprocess.Popen([sys.executable, '-c', {descendant!r}])\n"
                f"ready = pathlib.Path({str(ready)!r})\n"
                "while not ready.exists(): time.sleep(0.01)\n"
            )
            started = time.monotonic()
            with contextlib.redirect_stdout(output), contextlib.redirect_stderr(errors):
                status = CHECK.run_guarded(
                    [sys.executable, "-c", leader], ROOT, os.environ.copy(), "checker",
                    wall_limit_seconds=0.5,
                )
            elapsed = time.monotonic() - started
            self.assertEqual(status, 124)
            self.assertLess(elapsed, 2)
            self.assertTrue(stopped.exists())
        self.assertIn("descendant ready", output.getvalue())
        self.assertNotIn("checker passed", output.getvalue())
        self.assertIn("exceeded 0.5s", errors.getvalue())

    def test_checker_output_is_written_while_the_checker_runs(self):
        output = io.StringIO()
        with tempfile.TemporaryDirectory(dir=ROOT / ".work/tmp") as directory:
            release = Path(directory) / "release"
            child = (
                "import pathlib, time\n"
                "print('first kernel accepted', flush=True)\n"
                f"release = pathlib.Path({str(release)!r})\n"
                "while not release.exists():\n"
                "    time.sleep(0.05)\n"
            )

            def release_after_output():
                deadline = time.monotonic() + 10
                while time.monotonic() < deadline:
                    if "first kernel accepted" in output.getvalue():
                        release.touch()
                        return
                    time.sleep(0.05)

            observer = threading.Thread(target=release_after_output)
            with contextlib.redirect_stdout(output), contextlib.redirect_stderr(io.StringIO()):
                observer.start()
                status = CHECK.run_guarded(
                    [sys.executable, "-c", child], ROOT, os.environ.copy(), "checker", wall_limit_seconds=5)
            observer.join()
        self.assertEqual(status, 0)

    def test_sandbox_forwards_the_project_worker_limit_to_con_leche(self):
        args = ["--ro-bind", "/", "/", "--", "/lean/bin/con-leche", "/work/export"]
        result = SANDBOX.sandbox_args(args, threads="3", stack_size_kb="32768")
        self.assertEqual(result[result.index("--") + 1:],
                         ["/lean/bin/con-leche", "--jobs=3", "/work/export"])
        arena = ["--ro-bind", "/", "/", "--", "/lean/bin/con-ron", "/work/export"]
        result = SANDBOX.sandbox_args(arena, threads="3", stack_size_kb="32768")
        self.assertEqual(result[result.index("--") + 1:],
                         ["/lean/bin/con-ron", "--jobs=1", "/work/export"])
        other = ["--ro-bind", "/", "/", "--", "/lean/bin/leanchecker", "/work/export"]
        result = SANDBOX.sandbox_args(other, threads="3", stack_size_kb="32768")
        self.assertEqual(result[result.index("--") + 1:], ["/lean/bin/leanchecker", "/work/export"])

    def test_failed_build_stops_check_and_removes_its_scratch(self):
        workspaces = []

        def fail_build(command, cwd, env, label):
            workspaces.append(cwd)
            self.assertEqual(env["MALLOC_ARENA_MAX"], env["LEAN_NUM_THREADS"])
            scratch = Path(env["TMPDIR"]) / "interrupted-export"
            self.assertTrue(scratch.is_relative_to(cwd))
            scratch.write_text("incomplete export")
            return 17

        with patch.object(CHECK, "run_guarded", side_effect=fail_build) as run:
            with patch.object(CHECK.shutil, "which", return_value="/usr/bin/false"):
                self.assertEqual(CHECK.main(), 17)
        self.assertEqual(run.call_count, 1)
        self.assertEqual(len(workspaces), 1)
        self.assertFalse(workspaces[0].exists())

    def test_workspace_keeps_proof_sources_and_targets_inside_sandbox(self):
        formal = ROOT / "formal"
        with tempfile.TemporaryDirectory(dir=ROOT / ".work/tmp") as directory:
            workspace = Path(directory)
            CHECK.prepare_workspace(formal, workspace)
            original = tomllib.loads((formal / "lakefile.toml").read_text())
            staged = tomllib.loads((workspace / "lakefile.toml").read_text())
            for field in ("name", "defaultTargets", "moreLeanArgs", "lean_lib"):
                self.assertEqual(original[field], staged[field])
            for field in ("srcDir", "buildDir", "packagesDir"):
                self.assertTrue((workspace / staged[field]).resolve().is_relative_to(workspace))
            expected = {
                source.relative_to(formal): source.read_bytes()
                for source in formal.rglob("*.lean")
                if source.relative_to(formal).parts[0] != "scripts"
            }
            actual = {
                source.relative_to(workspace / staged["srcDir"]): source.read_bytes()
                for source in (workspace / staged["srcDir"]).rglob("*.lean")
            }
            self.assertEqual(expected, actual)
            self.assertEqual((formal / "lean-toolchain").read_bytes(),
                             (workspace / "lean-toolchain").read_bytes())
            self.assertEqual((formal / "scripts/check-sandbox.py").read_bytes(),
                             (workspace / "check-sandbox.py").read_bytes())
            self.assertFalse((workspace / "check-sandbox.py").samefile(
                formal / "scripts/check-sandbox.py"))

    def test_real_sandbox_preserves_read_only_sources_and_hides_home(self):
        bwrap = shutil.which("bwrap")
        if bwrap is None:
            self.skipTest("bubblewrap is unavailable")
        with tempfile.TemporaryDirectory(dir=ROOT / ".work/tmp") as directory:
            workspace = Path(directory)
            source = workspace / "source"
            source.write_text("proof\n")
            probe = """
                IFS= read -r contents < "$1"
                test "$contents" = proof
                test ! -e "$2"
                test -d /run/user
                test "$LEAN_NUM_THREADS" = 3
                test "$LEAN_STACK_SIZE_KB" = 32768
                if (: >> "$1") 2>/dev/null; then
                    echo "sandbox source opened for writing" >&2
                    exit 1
                fi
            """
            args = [
                "--ro-bind", "/", "/", "--tmpfs", "/home", "--tmpfs", "/root",
                "--tmpfs", "/run/user", "--tmpfs", "/tmp", "--dev", "/dev",
                "--proc", "/proc", "--clearenv", "--ro-bind", str(workspace), str(workspace),
                "--unshare-all", "--die-with-parent", "--chdir", str(workspace),
                "--", "/bin/sh", "-eu", "-c", probe, "sandbox-check",
                str(source), str(ROOT / "AGENTS.md"),
            ]
            command = [sys.executable, str(ROOT / "formal/scripts/check-sandbox.py"),
                       bwrap, "3", "32768", *args]
            result = subprocess.run(command,
                                    capture_output=True, text=True, timeout=10, env={})
            self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
