import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import release_test_darwin


class DarwinReleaseRunnerTest(unittest.TestCase):
    def test_compatibility_timeout_and_physical_scratch_directory(self) -> None:
        scratch = Path(".work/tmp").resolve()
        scratch.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=scratch) as fixture:
            tools = Path(fixture)
            (tools / "gtimeout").symlink_to("/usr/bin/true")
            cargo = tools / "cargo"
            cargo.write_text(
                '#!/bin/sh\n'
                'set -eu\n'
                'test "$*" = "dev test macos --ci --target aarch64-apple-darwin"\n'
                'test "$(cd "$TMPDIR" && pwd -P)" = "$TMPDIR"\n'
                'timeout\n'
                'printf "%s\\n" "$(command -v timeout)" > "$RESULT"\n'
            )
            cargo.chmod(0o700)
            result = tools / "observed-timeout"
            with patch.dict(os.environ, {
                "PATH": str(tools), "RESULT": str(result),
                "RELEASE_TARGET": "aarch64-apple-darwin",
            }):
                release_test_darwin.main()
            timeout = Path(result.read_text().strip())
            self.assertEqual(timeout.parent.parent, scratch)
            self.assertFalse(timeout.is_symlink())
