import subprocess
import unittest
from unittest.mock import patch
from pathlib import Path

from dev import ci_container

FORGE_BUILD = [
    "/opt/forge/bin/forge", "build", "--release", "--target", "aarch64-unknown-linux-musl",
    "-p", "xsh", "--bin", "xsh", "-p", "xsht", "--bin", "xsht",
]
DEV = ["target/aarch64-unknown-linux-musl/debug/xsh", "dev/main.xsh", "--"]


class LintContainerTests(unittest.TestCase):
    def test_host_mounts_forge_its_store_and_settings(self) -> None:
        files = {"dev/images.lock": "pinned-image\n", ".github/forge.env": "# strict\nFORGE_NO_LLVM_FALLBACK=1\n\n"}
        with patch.object(ci_container.sys, "argv", ["ci_container.py", "test"]), patch.dict(
            ci_container.os.environ, {"FORGE_STORE": "/runner/store", "XSH_CI_TEST_PART": "native"}
        ), patch.object(ci_container.Path, "cwd", return_value=Path("/checkout")), patch.object(
            ci_container.Path, "mkdir"
        ), patch.object(
            ci_container.Path, "read_text", autospec=True, side_effect=lambda path: files[str(path.relative_to("/checkout"))]
        ), patch.object(
            ci_container.Path, "resolve", autospec=True, side_effect=lambda path: path
        ), patch.object(
            ci_container.shutil, "which", return_value="/runner/forge/bin/forge"
        ), patch.object(ci_container.sys, "executable", "/runner/python/bin/python3"), patch.object(ci_container.subprocess, "run") as run:
            ci_container.main()
        argv = run.call_args.args[0]
        self.assertIn("/runner/forge:/opt/forge-install:ro", argv)
        self.assertIn("/runner/store:/forge-store", argv)
        self.assertIn("/runner/python:/opt/cpython:ro", argv)
        self.assertIn("XSH_CODEGEN=forge", argv)
        self.assertIn("XSH_FORGE=/opt/forge/bin/forge", argv)
        self.assertIn("FORGE_BACKEND=/opt/forge/lib/librustc_codegen_forge.so", argv)
        self.assertIn("FORGE_STORE=/forge-store", argv)
        self.assertIn("FORGE_NO_LLVM_FALLBACK=1", argv)
        self.assertNotIn("# strict", argv)
        self.assertIn("--privileged", argv)
        self.assertIn("HOST_UID=1000", argv)
        self.assertIn("HOST_GID=1000", argv)
        self.assertIn("XSH_CI_TEST_PART=native", argv)
        self.assertEqual(argv[-4:], ["pinned-image", "/opt/cpython/bin/python3", "dev/ci_container.py", "--test-container"])
        self.assertTrue(run.call_args.kwargs["check"])

    def test_failed_check_stops_the_sequence(self) -> None:
        with patch.object(ci_container.sys, "argv", ["ci_container.py", "--lint-container"]), patch.object(
            ci_container.shutil, "copytree"
        ), patch.object(
            ci_container.subprocess, "run", side_effect=[None, subprocess.CalledProcessError(2, "check")]
        ) as run:
            with self.assertRaises(subprocess.CalledProcessError):
                ci_container.main()
        self.assertEqual(run.call_count, 2)

    def test_lint_container_copies_forge_then_runs_all_checks(self) -> None:
        with patch.object(ci_container.sys, "argv", ["ci_container.py", "--lint-container"]), patch.object(
            ci_container.shutil, "copytree"
        ) as copytree, patch.object(ci_container.subprocess, "run") as run:
            ci_container.main()
        copytree.assert_called_once_with("/opt/forge-install", "/opt/forge", symlinks=True)
        self.assertEqual([call.args[0] for call in run.call_args_list], [
            FORGE_BUILD,
            ["target/aarch64-unknown-linux-musl/release/xsht", "check"],
            ["target/aarch64-unknown-linux-musl/release/xsht", "lint"],
            ["target/aarch64-unknown-linux-musl/release/xsh", "dev/main.xsh", "--", "docs", "check"],
        ])

    def test_test_container_runs_existing_suite_with_forge(self) -> None:
        with patch.object(ci_container.sys, "argv", ["ci_container.py", "--test-container"]), patch.object(
            ci_container.shutil, "copytree"
        ), patch.object(ci_container.subprocess, "run") as run:
            ci_container.main()
        self.assertEqual([call.args[0] for call in run.call_args_list], [
            ["/opt/forge/bin/forge", "build", "--quiet", "--target", "aarch64-unknown-linux-musl", "-p", "xsh", "--bin", "xsh"],
            [*DEV, "internal", "test-linux-ci"],
        ])
