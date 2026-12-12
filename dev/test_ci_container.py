import subprocess
import unittest
from unittest.mock import patch
from pathlib import Path

from dev import ci_container


class LintContainerTests(unittest.TestCase):
    def test_host_mounts_the_store_and_both_compiler_binaries(self) -> None:
        with patch.object(ci_container.sys, "argv", ["ci_container.py", "test"]), patch.dict(
            ci_container.os.environ, {"KACHE_CACHE_DIR": "/runner/cache", "XSH_CI_TEST_PART": "native"}
        ), patch.object(ci_container.Path, "cwd", return_value=Path("/checkout")), patch.object(
            ci_container.Path, "mkdir"
        ), patch.object(ci_container.Path, "read_text", return_value="pinned-image\n"), patch.object(
            ci_container.shutil, "which", return_value="/runner/kache/kache"
        ), patch.object(ci_container.sys, "executable", "/runner/python/bin/python3"), patch.object(ci_container.subprocess, "run") as run:
            ci_container.main()
        argv = run.call_args.args[0]
        self.assertIn("/runner/kache:/opt/kache:ro", argv)
        self.assertIn("/runner/cache:/kache", argv)
        self.assertIn("/runner/python:/opt/cpython:ro", argv)
        self.assertIn("RUSTC_WRAPPER=/opt/kache/kache", argv)
        self.assertIn("--privileged", argv)
        self.assertIn("HOST_UID=1000", argv)
        self.assertIn("HOST_GID=1000", argv)
        self.assertIn("XSH_CI_TEST_PART=native", argv)
        self.assertEqual(argv[-4:], ["pinned-image", "/opt/cpython/bin/python3", "dev/ci_container.py", "--test-container"])
        self.assertTrue(run.call_args.kwargs["check"])

    def test_failed_check_stops_the_sequence(self) -> None:
        with patch.object(ci_container.sys, "argv", ["ci_container.py", "--lint-container"]), patch.object(
            ci_container.subprocess, "run", side_effect=[None, subprocess.CalledProcessError(2, "check")]
        ) as run:
            with self.assertRaises(subprocess.CalledProcessError):
                ci_container.main()
        self.assertEqual(run.call_count, 2)

    def test_success_runs_all_checks_before_stopping_daemon(self) -> None:
        with patch.object(ci_container.sys, "argv", ["ci_container.py", "--lint-container"]), patch.object(
            ci_container.subprocess, "run"
        ) as run:
            ci_container.main()
        self.assertEqual([call.args[0] for call in run.call_args_list], [
            ["cargo", "build", "--release", "--target", "aarch64-unknown-linux-musl", "-p", "xsh", "--bin", "xsh", "-p", "xsht", "--bin", "xsht"],
            ["target/aarch64-unknown-linux-musl/release/xsht", "check"],
            ["target/aarch64-unknown-linux-musl/release/xsht", "lint"],
            ["cargo", "dev", "docs", "check"],
            ["/opt/kache/kache", "daemon", "stop"],
        ])

    def test_test_container_runs_existing_suite_before_stopping_daemon(self) -> None:
        with patch.object(ci_container.sys, "argv", ["ci_container.py", "--test-container"]), patch.object(
            ci_container.subprocess, "run"
        ) as run:
            ci_container.main()
        self.assertEqual([call.args[0] for call in run.call_args_list], [
            ["cargo", "dev", "internal", "test-linux-ci"],
            ["/opt/kache/kache", "daemon", "stop"],
        ])
