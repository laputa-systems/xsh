import json
import re
import stat
import tempfile
import unittest
from pathlib import Path

from dev import route_differential as rd


def script(directory: Path, name: str, body: str) -> str:
    path = directory / name
    path.write_text("#!/bin/sh\n" + body)
    path.chmod(path.stat().st_mode | stat.S_IEXEC)
    return str(path)


class GeneratorTests(unittest.TestCase):
    def test_a_seed_gives_one_program(self) -> None:
        for shape, toplevel in rd.KINDS:
            first = rd.generate(7, shape, toplevel)
            self.assertEqual(first, rd.generate(7, shape, toplevel))
            self.assertNotEqual(first.text, rd.generate(8, shape, toplevel).text)

    def test_every_kind_cycles_in_order(self) -> None:
        self.assertEqual([rd.kind_for(i) for i in range(8)], list(rd.KINDS) * 2)

    def test_the_default_seeds_reach_frames_statements_and_call_rows(self) -> None:
        call_row = re.compile(r"^\s*(let v\d+ = |t = t \+ |t = )noisy\(", re.MULTILINE)
        handed_off = re.compile(r"^\s*(print \"p\"|defer \{|eprint )", re.MULTILINE)
        nested = re.compile(r"^\s{4,}(let v\d+ = noisy\(|t = t \+ noisy\(|print \"p\"|defer \{|eprint )", re.MULTILINE)
        programs = [rd.generate(seed, *rd.kind_for(seed)) for seed in range(8)]
        self.assertTrue(any(call_row.search(program.text) for program in programs))
        self.assertTrue(any(handed_off.search(program.text) for program in programs))
        self.assertTrue(any(nested.search(program.text) for program in programs))
        self.assertTrue(any(re.search(r"^\s+if .*\{$", program.text, re.MULTILINE) for program in programs))

    def test_proc_programs_split_declarations_from_the_entry(self) -> None:
        for shape in ("mixed", "frames"):
            program = rd.generate(3, shape, False)
            self.assertIn("proc work(", program.definitions)
            self.assertIn("work(", program.entry)
            self.assertNotIn("proc work(", program.entry)


class RunnerTests(unittest.TestCase):
    def setUp(self) -> None:
        self.dir = Path(self.enterContext(tempfile.TemporaryDirectory()))
        (self.dir / "p.xsh").write_text("")

    def differences(self, body: str) -> list[str]:
        return rd.output_differences(script(self.dir, "xsh", body), self.dir / "p.xsh")

    def test_equal_routes_report_nothing(self) -> None:
        self.assertEqual(self.differences('echo out; echo "executable: $0" >&2; exit 3\n'), [])

    def test_the_forced_route_is_selected_by_the_environment(self) -> None:
        found = self.differences('if [ "$XSH_INTERNAL_TEST_FORCE_FRAMES" = 1 ]; then echo forced; else echo plain; fi\n')
        self.assertEqual(len(found), 1)
        self.assertIn("-plain", found[0])
        self.assertIn("+forced", found[0])

    def test_stderr_and_status_differences_are_reported(self) -> None:
        found = self.differences('if [ -n "$XSH_INTERNAL_TEST_FORCE_FRAMES" ]; then echo bad >&2; exit 1; fi\n')
        self.assertEqual(len(found), 2)
        self.assertTrue(found[0].startswith("exit status: default 0, frames 1"))
        self.assertTrue(found[1].startswith("stderr differs"))

    def test_the_prepared_cache_is_off_for_both_routes(self) -> None:
        self.assertEqual(self.differences('test "$XSH_PREPARED_CACHE" = off || exit 9\n'), [])

    def test_coverage_reports_are_compared_after_normalization(self) -> None:
        program = rd.generate(1, "frames", False)
        same = script(self.dir, "same", 'printf \'{"b": 1, "a": [1]}\' > "$3"\n')
        reordered = script(self.dir, "reordered", 'if [ -n "$XSH_INTERNAL_TEST_FORCE_FRAMES" ]; then printf \'{"a": [1],\\n "b": 1}\' > "$3"; else printf \'{"b": 1, "a": [1]}\' > "$3"; fi\n')
        different = script(self.dir, "different", 'if [ -n "$XSH_INTERNAL_TEST_FORCE_FRAMES" ]; then echo \'{"a": 2}\' > "$3"; else echo \'{"a": 1}\' > "$3"; fi\n')
        silent = script(self.dir, "silent", "exit 1\n")
        self.assertEqual(rd.coverage_differences(same, program, self.dir / "c1"), [])
        self.assertEqual(rd.coverage_differences(reordered, program, self.dir / "c2"), [])
        self.assertTrue(rd.coverage_differences(different, program, self.dir / "c3")[0].startswith("coverage differs"))
        self.assertTrue(rd.coverage_differences(silent, program, self.dir / "c4")[0].startswith("coverage report missing"))
        written = (self.dir / "c1/tests/main.xsh").read_text()
        self.assertTrue(written.startswith(program.definitions + "test test_routes {\n"))
        self.assertIn("  for k in range(3)", written)

    def test_run_names_the_failing_seed_and_keeps_its_program(self) -> None:
        xsh = script(self.dir, "xsh", 'if [ -n "$XSH_INTERNAL_TEST_FORCE_FRAMES" ]; then echo forced; fi\n')
        keep = self.dir / "kept"
        failures = rd.run(xsh, None, 5, 2, False, keep)
        self.assertEqual(len(failures), 2)
        self.assertTrue(failures[0].startswith("seed 5 (mixed, top level)"))
        self.assertEqual(sorted(path.name for path in keep.iterdir()), ["seed5.xsh", "seed6.xsh"])
        self.assertEqual((keep / "seed5.xsh").read_text(), rd.generate(5, "mixed", True).text)

    def test_main_exit_status_follows_the_comparison(self) -> None:
        good = script(self.dir, "good", "echo same\n")
        bad = script(self.dir, "bad", 'if [ -n "$XSH_INTERNAL_TEST_FORCE_FRAMES" ]; then exit 1; fi\n')
        self.assertEqual(rd.main(["x", "--xsh", good, "--count", "2"]), 0)
        self.assertEqual(rd.main(["x", "--xsh", bad, "--count", "1"]), 1)
        with self.assertRaises(SystemExit):
            rd.main(["x", "--xsh", good, "--coverage"])


if __name__ == "__main__":
    unittest.main()
