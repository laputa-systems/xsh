import tempfile
import unittest
from pathlib import Path

from dev import check_workflows

MAIN = """help_text() -> Str {
  \"\"\"usage

commands:
  build
  release smoke|package  release steps
  dist [--target TRIPLE]

internal
\"\"\"
}
"""

WORKFLOW = """name: Test
on:
  push:
    branches: [master]
jobs:
  test:
    runs-on: ubuntu
    steps:
      - uses: actions/checkout@abc # v1
      - name: Build
        run: |
          cargo dev dist --target x
          python3 -B tools/run.py
          make all
      - run: python3 -m unittest dev.test_x
"""


def tree(case: unittest.TestCase, workflow: str) -> Path:
    root = Path(case.enterContext(tempfile.TemporaryDirectory()))
    (root / ".github/workflows").mkdir(parents=True)
    (root / ".github/workflows/ci.yml").write_text(workflow)
    (root / "dev").mkdir()
    (root / "dev/main.xsh").write_text(MAIN)
    (root / "dev/test_x.py").write_text("")
    (root / "tools").mkdir()
    (root / "tools/run.py").write_text("")
    (root / "Makefile").write_text("all:\n\ttrue\n")
    return root


class ParseTests(unittest.TestCase):
    def test_reads_nested_blocks_flow_sequences_and_block_scalars(self) -> None:
        document = check_workflows.parse(WORKFLOW)
        self.assertEqual(document["on"]["push"]["branches"], ["master"])
        steps = document["jobs"]["test"]["steps"]
        self.assertEqual(steps[0], {"uses": "actions/checkout@abc"})
        self.assertEqual(steps[1]["run"].splitlines()[0], "cargo dev dist --target x")

    def test_rejects_malformed_documents(self) -> None:
        for text in ("a:\n\tb: 1\n", "a: 1\na: 2\n", "a: 'open\n", "a: [1, 2\n", "a:\n  b: 1\n c: 2\n", "just text\n", ""):
            with self.subTest(text=text), self.assertRaises(check_workflows.YamlError):
                check_workflows.parse(text)


class RepositoryTests(unittest.TestCase):
    def test_accepts_a_consistent_tree(self) -> None:
        self.assertEqual(check_workflows.problems(tree(self, WORKFLOW)), [])

    def test_names_each_missing_target(self) -> None:
        cases = {
            "cargo dev nonesuch": "`cargo dev nonesuch` is not a dev command",
            "cargo dev release ship": "`cargo dev release ship` is not a dev command",
            "make missing": "`make missing` names no Makefile target",
            "python3 -B tools/gone.py": "script tools/gone.py does not exist",
            "python3 -m unittest dev.test_gone": "unittest module dev.test_gone does not exist",
            "python3 -m unittest discover -s dev -p 'nope_*.py'": "finds no file",
            "sh tools/gone.sh": "script tools/gone.sh does not exist",
        }
        for command, expected in cases.items():
            with self.subTest(command=command):
                workflow = WORKFLOW.replace("make all", command)
                found = check_workflows.problems(tree(self, workflow))
                self.assertEqual(len(found), 1, found)
                self.assertIn(expected, found[0])

    def test_reports_structure_errors(self) -> None:
        self.assertIn("expected top-level name, on and jobs", check_workflows.problems(tree(self, "name: x\n"))[0])
        bare = "name: x\non: push\njobs:\n  a:\n    runs-on: u\n    steps:\n      - name: nothing\n"
        self.assertIn("needs run or uses", check_workflows.problems(tree(self, bare))[0])

    def test_workflow_files_are_required(self) -> None:
        root = tree(self, WORKFLOW)
        (root / ".github/workflows/ci.yml").unlink()
        self.assertEqual(check_workflows.problems(root), [".github/workflows: no workflow file"])

    def test_the_repository_workflows_are_valid(self) -> None:
        root = Path(check_workflows.__file__).resolve().parent.parent
        self.assertEqual(check_workflows.problems(root), [])


if __name__ == "__main__":
    unittest.main()
