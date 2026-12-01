import subprocess
import unittest
from unittest.mock import patch
from pathlib import Path

from dev import ci_lint


class LintContainerTests(unittest.TestCase):
    def test_host_mounts_the_store_and_both_compiler_binaries(self) -> None:
        with patch.object(ci_lint.sys, "argv", ["ci_lint.py"]), patch.dict(
            ci_lint.os.environ, {"KACHE_CACHE_DIR": "/runner/cache"}
        ), patch.object(ci_lint.Path, "cwd", return_value=Path("/checkout")), patch.object(
            ci_lint.Path, "mkdir"
        ), patch.object(ci_lint.Path, "read_text", return_value="pinned-image\n"), patch.object(
            ci_lint.shutil, "which", return_value="/runner/kache/kache"
        ), patch.object(ci_lint.subprocess, "run") as run:
            ci_lint.main()
        argv = run.call_args.args[0]
        self.assertIn("/runner/kache:/opt/kache:ro", argv)
        self.assertIn("/runner/cache:/kache", argv)
        self.assertIn("RUSTC_WRAPPER=/opt/kache/kache", argv)
        self.assertEqual(argv[-4:], ["pinned-image", "python3", "dev/ci_lint.py", "--container"])
        self.assertTrue(run.call_args.kwargs["check"])

    def test_failed_check_stops_the_sequence(self) -> None:
        with patch.object(ci_lint.sys, "argv", ["ci_lint.py", "--container"]), patch.object(
            ci_lint.subprocess, "run", side_effect=[None, subprocess.CalledProcessError(2, "check")]
        ) as run:
            with self.assertRaises(subprocess.CalledProcessError):
                ci_lint.main()
        self.assertEqual(run.call_count, 2)

    def test_success_runs_all_checks_before_stopping_daemon(self) -> None:
        with patch.object(ci_lint.sys, "argv", ["ci_lint.py", "--container"]), patch.object(
            ci_lint.subprocess, "run"
        ) as run:
            ci_lint.main()
        self.assertEqual([call.args[0] for call in run.call_args_list], [
            ["cargo", "build", "--release", "-p", "xsht", "--bin", "xsht"],
            ["target/aarch64-unknown-linux-musl/release/xsht", "check"],
            ["target/aarch64-unknown-linux-musl/release/xsht", "lint"],
            ["cargo", "dev", "docs", "check"],
            ["/opt/kache/kache", "daemon", "stop"],
        ])
