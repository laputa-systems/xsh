"""Compare XSH's default execution route with forced frames on generated loop programs.

A seeded generator writes loop programs that mix rows the statement driver runs
in place, statements it hands to frames (`print`, `defer`, `eprint`) and assigned
procedure calls (the driver's `Call` rows, pure, effectful and failing). The
runner executes each program on the default route and with
`XSH_INTERNAL_TEST_FORCE_FRAMES=1` and reports any difference in stdout, stderr
or exit status. With `--coverage` it also runs `xsht test --cov-json` on a test
wrapping the program on both routes and compares the coverage reports.

    python3 dev/route_differential.py --xsh PATH [--xsht PATH] [--seed N]
        [--count N] [--coverage] [--keep DIR]

The defaults (seed 0, count 8) finish in well under a minute on a built tree.
"""

from __future__ import annotations

import argparse
import difflib
import json
import os
import random
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

KINDS = (("mixed", False), ("mixed", True), ("frames", False), ("frames", True))
TIMEOUT_SECONDS = 60

HEAD_MIXED = '''error StepError = Failed(message: Str)
pure sq(v: Int) -> Int { v * v % 97 }
proc noisy(v: Int) [io] -> Int {
  print "noisy" $v
  v % 13 + 1
}
proc check(v: Int) [io, error] -> Result[Int, StepError] {
  if v % 11 == 7 { return Err(StepError.Failed(message: f"bad {v}")) }
  Ok(v % 5)
}
pure div(v: Int) -> Int { 100 / (v % 17 - 16) }
'''

HEAD_FRAMES = '''pure sq(v: Int) -> Int { v * v % 97 }
proc noisy(v: Int) [io] -> Int {
  print "noisy" $v
  v % 13 + 1
}
pure div(v: Int) -> Int { 100 / (v % 17 - 16) }
'''


@dataclass(frozen=True)
class Program:
    """A generated program: declarations plus the statements that run them."""

    definitions: str
    entry: str
    toplevel: bool

    @property
    def text(self) -> str:
        return self.definitions + self.entry


class _Mixed:
    def __init__(self, seed: int, toplevel: bool):
        self.r = random.Random(seed)
        self.toplevel = toplevel
        self.counter = 0

    def fresh(self) -> str:
        self.counter += 1
        return f"v{self.counter}"

    def expr(self, names: list[str]) -> str:
        v = self.r.choice(names)
        c = self.r.randint(0, 9)
        return self.r.choice([f"{v} + {c}", f"{v} * 2", f"{v} % 7", f"sq({v})", f"{v} - {c}"])

    def cond(self, names: list[str]) -> str:
        v = self.r.choice(names)
        c = self.r.randint(0, 9)
        base = self.r.choice([f"{v} > {c}", f"{v} % 2 == 0", f"{v} == {c}", f"{v} < {c}"])
        if self.r.random() < 0.3:
            base = f"{base} {self.r.choice(['and', 'or'])} {self.r.choice(names)} != {self.r.randint(0, 9)}"
        return base

    def scond(self, names: list[str]) -> str:
        v = self.r.choice(names)
        c = self.r.randint(0, 9)
        return self.r.choice([f"{v} > {c}", f"{v} % 2 == 0", f"{v} == {c}", f"{v} < {c}", f"div({v}) > 0"])

    def block(self, depth: int, names: list[str], inloop: bool, ind: int) -> list[str]:
        r = self.r
        out: list[str] = []
        names = list(names)
        p = "  " * ind
        prelude = r.random() < 0.5
        for step in range(r.randint(1, 5)):
            k = r.random()
            if step == 0 and prelude:
                v = self.fresh()
                out.append(f"{p}let {v} = noisy({self.expr(names)})")
                names.append(v)
            elif k < 0.15:
                v = self.fresh()
                out.append(f"{p}let {v} = {self.expr(names)}")
                names.append(v)
            elif k < 0.28:
                v = self.fresh()
                out.append(f"{p}let {v} = noisy({self.expr(names)})")
                names.append(v)
            elif k < 0.33:
                v = self.fresh()
                out.append(f"{p}let {v} = check({self.expr(names)}) ?? 2" if self.toplevel else f"{p}let {v} = check({self.expr(names)})?")
                names.append(v)
            elif k < 0.40:
                out.append(f"{p}t += {self.expr(names)}")
            elif k < 0.46:
                out.append(f"{p}t = t + noisy({r.choice(names)})")
            elif k < 0.50:
                out.append(f"{p}t += div({self.expr(names)})")
            elif k < 0.56:
                out.append(f"{p}print \"p\" ${r.choice(names)} $t")
            elif k < 0.62:
                out.append(f"{p}defer {{ print \"d{self.counter}\" ${r.choice(names)} }}")
                self.counter += 1
            elif k < 0.75 and depth < 4:
                out.append(f"{p}if {self.cond(names)} {{")
                out += self.block(depth + 1, names, inloop, ind + 1)
                if r.random() < 0.4:
                    out.append(f"{p}}} else {{")
                    out += self.block(depth + 1, names, inloop, ind + 1)
                out.append(f"{p}}}")
            elif k < 0.82 and depth < 3:
                v = self.fresh()
                if r.random() < 0.5:
                    out.append(f"{p}for {v} in range({r.randint(0, 4)}) {{")
                else:
                    out.append(f"{p}for {v} in [{r.randint(0, 9)}, {r.randint(0, 9)}, {r.randint(0, 9)}] {{")
                out += self.block(depth + 1, names + [v], True, ind + 1)
                out.append(f"{p}}}")
            elif k < 0.86 and inloop:
                out.append(f"{p}if {self.cond(names)} {{ continue }}")
            elif k < 0.90 and inloop:
                out.append(f"{p}if {self.cond(names)} {{ break }}")
            elif k < 0.93 and not self.toplevel:
                out.append(f"{p}if {self.cond(names)} {{ return t + {r.choice(names)} }}")
            elif k < 0.96 and depth < 4:
                v = r.choice(names)
                out.append(f"{p}match f\"{{{v} % 3}}\" {{")
                out.append(f"{p}  \"0\" => {{")
                out += self.block(depth + 1, names, inloop, ind + 2)
                out.append(f"{p}  }}")
                out.append(f"{p}  \"1\" => t += 1")
                out.append(f"{p}  else => {{")
                out += self.block(depth + 1, names, inloop, ind + 2)
                out.append(f"{p}  }}")
                out.append(f"{p}}}")
            elif k < 0.975:
                v = self.fresh()
                out.append(f"{p}let {v} = {self.scond(names)} {r.choice(['and', 'or'])} ({self.scond(names)} {r.choice(['and', 'or'])} {self.scond(names)})")
                out.append(f"{p}if {v} {{ t += 3 }}")
            elif k < 0.98:
                v = self.fresh()
                out.append(f"{p}let {v} = f\"s{{{r.choice(names)}}}\".trim().byte_len()")
                names.append(v)
            elif k < 0.985:
                out.append(f"{p}t = noisy(t % 50)")
            elif k < 0.99:
                out.append(f"{p}t += check({r.choice(names)}) ?? 1" if self.toplevel else f"{p}t += check({r.choice(names)})?")
            elif k < 0.995 and depth < 3:
                v = self.fresh()
                out.append(f"{p}var {v} = 0")
                out.append(f"{p}while {v} < {r.randint(0, 3)} {{")
                out.append(f"{p}  {v} += 1")
                out += self.block(depth + 1, names + [v], True, ind + 1)
                out.append(f"{p}}}")
            else:
                out.append(f"{p}t -= 1")
        return out

    def program(self) -> Program:
        r = self.r
        if self.toplevel:
            xs = [r.randint(0, 30) for _ in range(r.randint(1, 6))]
            lines = ["var t = 0", "proc peek() [io] { print \"peek\" $t }", "let seed = 3", f"for x in {xs} {{"]
            lines += self.block(0, ["x", "t", "seed"], True, 1)
            lines += ["  peek()", "}", "print $t"]
            return Program(HEAD_MIXED, "\n".join(lines) + "\n", True)
        body = ["proc work(xs: List[Int], seed: Int) [io, error] -> Result[Int, StepError] {", "  var t = 0", "  defer { print \"fn-defer\" $t }", "  for x in xs {"]
        body += self.block(0, ["x", "t", "seed"], True, 2)
        body += ["  }", "  Ok(t)", "}"]
        xs = [r.randint(0, 30) for _ in range(r.randint(1, 6))]
        tail = ["for s in range(3) {", f"  match work({xs}, s) {{", "    Ok(v) => print \"ok\" $v", "    Err(e) => print \"err\" $e.message", "  }", "}"]
        return Program(HEAD_MIXED + "\n".join(body) + "\n", "\n".join(tail) + "\n", False)


class _Frames:
    def __init__(self, seed: int, toplevel: bool):
        self.r = random.Random(seed)
        self.toplevel = toplevel
        self.counter = 0

    def fresh(self) -> str:
        self.counter += 1
        return f"v{self.counter}"

    def statement(self, names: list[str], p: str, inloop: bool) -> list[str]:
        r = self.r
        k = r.random()
        v = r.choice(names)
        if k < 0.3:
            return [f'{p}print "p" ${v} $t']
        if k < 0.5:
            self.counter += 1
            return [f'{p}defer {{ print "d{self.counter}" ${v} }}']
        if k < 0.7:
            return [f'{p}t = t + noisy({v})']
        if k < 0.8:
            return [f'{p}t = t + div({v} + {r.randint(0, 20)}) * 0 + noisy(t % 9)']
        if k < 0.9 and inloop:
            return [f'{p}if {v} > {r.randint(0, 9)} {{ break }}']
        return [f'{p}eprint "e" ${v}']

    def statements(self, names: list[str], p: str, inloop: bool, count: int | None = None) -> list[str]:
        out: list[str] = []
        for _ in range(count if count is not None else self.r.randint(1, 3)):
            out += self.statement(names, p, inloop)
        return out

    def body(self, names: list[str], depth: int, ind: int) -> list[str]:
        r = self.r
        p = "  " * ind
        shapes = ["frames", "one_inplace", "if", "match", "nested"] if depth < 2 else ["frames", "one_inplace", "if", "match"]
        shape = r.choice(shapes)
        if shape == "frames":
            out = self.statements(names, p, True)
        elif shape == "one_inplace":
            out = self.statements(names, p, True, r.randint(0, 2)) + [f"{p}t += {r.choice(names)} % 5"] + self.statements(names, p, True, r.randint(1, 2))
        elif shape == "if":
            v = r.choice(names)
            out = [f"{p}if {v} % 3 == {r.randint(0, 2)} {{"] + self.statements(names, p + "  ", True) + [f"{p}}} else {{"] + self.statements(names, p + "  ", True) + [f"{p}}}"]
        elif shape == "match":
            v = r.choice(names)
            out = [f'{p}match f"{{{v} % 3}}" {{', f'{p}  "0" => {{'] + self.statements(names, p + "    ", True) + [f"{p}  }}", f'{p}  "1" => {{'] + self.statements(names, p + "    ", True) + [f"{p}  }}", f"{p}  else => {{"] + self.statements(names, p + "    ", True) + [f"{p}  }}", f"{p}}}"]
        else:
            w = self.fresh()
            out = [f"{p}{self.loop_head(w, names)} {{"] + self.body(names + [w], depth + 1, ind + 1) + [f"{p}}}"]
        if r.random() < 0.3:
            out.append(f"{p}if {r.choice(names)} == {r.randint(0, 9)} {{ continue }}")
        return out

    def loop_head(self, w: str, names: list[str]) -> str:
        r = self.r
        k = r.random()
        if k < 0.4:
            return f"for {w} in range({r.choice(names)} % 4, {r.randint(0, 5)})"
        if k < 0.6:
            return f"for {w} in range({r.randint(0, 4)})"
        if k < 0.8:
            return f"for {w} in [{r.randint(0, 9)}, {r.randint(0, 9)}, {r.randint(0, 9)}]"
        return f"for {w} in range(div({r.choice(names)}) % 3, 4)"

    def program(self) -> Program:
        w = self.fresh()
        if self.toplevel:
            lines = ["var t = 0", "let s = 2", f"{self.loop_head(w, ['s', 't'])} {{"] + self.body([w, "s", "t"], 0, 1) + ["}", "print $t"]
            return Program(HEAD_FRAMES, "\n".join(lines) + "\n", True)
        lines = ["proc work(s: Int) [io] -> Int {", "  var t = 0", "  defer { print \"fn\" $t }", f"  {self.loop_head(w, ['s', 't'])} {{"] + self.body([w, "s", "t"], 0, 2) + ["  }", "  t", "}"]
        return Program(HEAD_FRAMES + "\n".join(lines) + "\n", "for k in range(3) { print ${work(k)} }\n", False)


def generate(seed: int, shape: str, toplevel: bool) -> Program:
    """The program for `seed`; the same arguments always give the same text."""
    if shape == "mixed":
        return _Mixed(seed, toplevel).program()
    if shape == "frames":
        return _Frames(seed, toplevel).program()
    raise ValueError(f"unknown shape {shape!r}")


def kind_for(index: int) -> tuple[str, bool]:
    """The generator shape and mode of the `index`th program, cycling through all four."""
    return KINDS[index % len(KINDS)]


@dataclass(frozen=True)
class Outcome:
    stdout: bytes
    stderr: str
    status: int | str


def run_program(xsh: str, path: Path, forced: bool) -> Outcome:
    """Runs one program; `forced` selects the frames route. Prepared caches are off."""
    env = {key: value for key, value in os.environ.items() if key != "XSH_INTERNAL_TEST_FORCE_FRAMES"}
    env["XSH_PREPARED_CACHE"] = "off"
    if forced:
        env["XSH_INTERNAL_TEST_FORCE_FRAMES"] = "1"
    try:
        done = subprocess.run([xsh, str(path)], env=env, capture_output=True, timeout=TIMEOUT_SECONDS, check=False)
    except subprocess.TimeoutExpired:
        return Outcome(b"", "", "timeout")
    stderr = "".join(line for line in done.stderr.decode(errors="replace").splitlines(keepends=True) if not line.startswith("executable:"))
    return Outcome(done.stdout, stderr, done.returncode)


def output_differences(xsh: str, path: Path) -> list[str]:
    default, forced = run_program(xsh, path, False), run_program(xsh, path, True)
    found = []
    if default.status != forced.status:
        found.append(f"exit status: default {default.status}, frames {forced.status}")
    if default.stdout != forced.stdout:
        found.append("stdout differs:\n" + _diff(default.stdout.decode(errors="replace"), forced.stdout.decode(errors="replace")))
    if default.stderr != forced.stderr:
        found.append("stderr differs:\n" + _diff(default.stderr, forced.stderr))
    return found


def _diff(default: str, forced: str) -> str:
    lines = difflib.unified_diff(default.splitlines(), forced.splitlines(), "default", "frames", lineterm="", n=1)
    return "\n".join(list(lines)[:40])


def coverage_report(xsht: str, program: Program, workdir: Path, forced: bool) -> str | None:
    """The normalized coverage JSON of the program wrapped in one test, or None when xsht fails."""
    tests = workdir / "tests"
    tests.mkdir(parents=True, exist_ok=True)
    entry = "".join(f"  {line}\n" if line else "\n" for line in program.entry.splitlines())
    (tests / "main.xsh").write_text(f"{program.definitions}test test_routes {{\n{entry}}}\n")
    report = workdir / ("frames.json" if forced else "default.json")
    env = {key: value for key, value in os.environ.items() if key != "XSH_INTERNAL_TEST_FORCE_FRAMES"}
    env["XSH_PREPARED_CACHE"] = "off"
    if forced:
        env["XSH_INTERNAL_TEST_FORCE_FRAMES"] = "1"
    try:
        subprocess.run([xsht, "test", "--cov-json", str(report)], cwd=workdir, env=env, capture_output=True, timeout=TIMEOUT_SECONDS, check=False)
    except subprocess.TimeoutExpired:
        return None
    if not report.exists():
        return None
    return json.dumps(json.loads(report.read_text()), indent=1, sort_keys=True)


def coverage_differences(xsht: str, program: Program, workdir: Path) -> list[str]:
    default = coverage_report(xsht, program, workdir, False)
    forced = coverage_report(xsht, program, workdir, True)
    if default is None or forced is None:
        return [f"coverage report missing: default {'present' if default else 'absent'}, frames {'present' if forced else 'absent'}"]
    if default != forced:
        return ["coverage differs:\n" + _diff(default, forced)]
    return []


def run(xsh: str, xsht: str | None, seed: int, count: int, coverage: bool, keep: Path | None) -> list[str]:
    """Checks `count` programs numbered from `seed`; returns one report per failing program."""
    failures: list[str] = []
    with tempfile.TemporaryDirectory(prefix="route-differential-") as scratch:
        for number in range(seed, seed + count):
            shape, toplevel = kind_for(number)
            program = generate(number, shape, toplevel)
            label = f"seed {number} ({shape}, {'top level' if toplevel else 'proc'})"
            workdir = Path(scratch) / str(number)
            workdir.mkdir()
            path = workdir / "program.xsh"
            path.write_text(program.text)
            found = output_differences(xsh, path)
            if coverage and not toplevel:
                assert xsht is not None
                found += coverage_differences(xsht, program, workdir / "cov")
            if found:
                failures.append(label + "\n" + "\n".join(found))
                if keep is not None:
                    keep.mkdir(parents=True, exist_ok=True)
                    (keep / f"seed{number}.xsh").write_text(program.text)
    return failures


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--xsh", required=True, help="the xsh binary")
    parser.add_argument("--xsht", help="the xsht binary, required with --coverage")
    parser.add_argument("--seed", type=int, default=0, help="first seed (default 0)")
    parser.add_argument("--count", type=int, default=8, help="number of programs (default 8)")
    parser.add_argument("--coverage", action="store_true", help="also compare coverage reports of proc programs")
    parser.add_argument("--keep", type=Path, help="directory that receives each failing program")
    args = parser.parse_args(argv[1:])
    if args.coverage and not args.xsht:
        parser.error("--coverage needs --xsht")
    if args.count < 1:
        parser.error("--count must be positive")
    failures = run(args.xsh, args.xsht, args.seed, args.count, args.coverage, args.keep)
    for failure in failures:
        print(failure, file=sys.stderr)
    print(f"{args.count - len(failures)} of {args.count} programs agree between the default route and forced frames")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
