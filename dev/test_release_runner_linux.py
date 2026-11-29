import os
import unittest
from unittest.mock import call, patch

import release_test_linux


class LinuxReleaseRunnerTest(unittest.TestCase):
    def test_prepares_namespaces_when_apparmor_is_present(self) -> None:
        for apparmor in [False, True]:
            with self.subTest(apparmor=apparmor), patch.dict(os.environ, {
                "RELEASE_TARGET": "aarch64-unknown-linux-musl",
            }), patch.object(release_test_linux.Path, "is_file", return_value=apparmor), \
                patch.object(release_test_linux.subprocess, "run") as execute:
                release_test_linux.main()

            expected = [
                call(["cargo", "dev", "test", "linux", "--ci", "--target",
                      "aarch64-unknown-linux-musl"], check=True),
            ]
            if apparmor:
                expected.insert(0, call(
                    ["sudo", "sysctl", "-w", "kernel.apparmor_restrict_unprivileged_userns=0"],
                    check=True,
                ))
            self.assertEqual(execute.call_args_list, expected)
