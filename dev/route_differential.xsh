##! Compares XSH's default execution route with forced frames on generated loop programs.
##!
##! A seeded generator writes loop programs that mix rows the statement driver
##! runs in place, statements it hands to frames (`print`, `defer`, `eprint`)
##! and assigned procedure calls (the driver's `Call` rows: pure, effectful and
##! failing). The runner executes each program on the default route and with
##! `XSH_INTERNAL_TEST_FORCE_FRAMES=1` and reports any difference in stdout,
##! stderr or exit status. With `--coverage` it also runs
##! `xsht test --cov-json` on a test wrapping each proc program on both routes
##! and compares the coverage reports.
##!
##!     xsh dev/route_differential.xsh --xsh PATH [--xsht PATH] [--seed N]
##!         [--count N] [--coverage] [--keep DIR]
##!
##! The defaults (seed 0, count 8) finish in well under a minute on a built tree.

## The two program families the generator produces.
export enum Shape { Mixed, Frames }

## A generator shape and whether its program runs at the top level or in a proc.
export type Kind = {shape: Shape, toplevel: Bool}

## A generated program: declarations plus the statements that run them.
export type Program = {definitions: Str, entry: Str, toplevel: Bool}

## What one run of a program produced, with the executable line of a trace removed.
export type Outcome = {stdout: Str, stderr: Str, status: Str}

## One runner invocation: binaries, seed range, coverage comparison and failure directory.
export type Options = {
  xsh: Path,
  xsht: Path,
  seed: Int,
  count: Int,
  coverage: Bool,
  keep: Path,
}

## The generator shapes and modes, in the order programs cycle through them.
export const kinds: List[Kind] = [
  {shape: Mixed, toplevel: false},
  {shape: Mixed, toplevel: true},
  {shape: Frames, toplevel: false},
  {shape: Frames, toplevel: true},
]

const head_mixed = """error StepError = Failed(message: Str)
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
"""

const head_frames = """pure sq(v: Int) -> Int { v * v % 97 }
proc noisy(v: Int) [io] -> Int {
  print "noisy" $v
  v % 13 + 1
}
pure div(v: Int) -> Int { 100 / (v % 17 - 16) }
"""

pure mix(x: Int) -> Int {
  var state = x % 2147483648
  for _ in range(3) {
    state = (state * 1103515245 + 12345) % 2147483648
  }

  state
}

pure sub(key: Int, site: Int) -> Int {
  mix(key * 31 + site + 1)
}

pure at(key: Int, site: Int, limit: Int) -> Int {
  sub(key, site) / 65536 % limit
}

pure rint(key: Int, site: Int, low: Int, high: Int) -> Int {
  low + at(key, site, high - low + 1)
}

pure roll(key: Int, site: Int) -> Int {
  at(key, site, 1000)
}

pure choice(key: Int, site: Int, items: List[Str]) -> Str {
  items[at(key, site, items.len())]
}

pure pad(depth: Int) -> Str {
  ["  " for _ in range(depth)].join("")
}

pure inputs(key: Int, site: Int) -> Str {
  let count = rint(key, site, 1, 6)
  let values = [f"{rint(key, site + 1 + index, 0, 30)}" for index in range(count)]
  f"[{values.join(", ")}]"
}

pure mixed_expr(key: Int, names: List[Str]) -> Str {
  let v = choice(key, 0, names)
  let c = rint(key, 1, 0, 9)
  choice(key, 2, [f"{v} + {c}", f"{v} * 2", f"{v} % 7", f"sq({v})", f"{v} - {c}"])
}

pure mixed_cond(key: Int, names: List[Str]) -> Str {
  let v = choice(key, 0, names)
  let c = rint(key, 1, 0, 9)
  let base = choice(key, 2, [f"{v} > {c}", f"{v} % 2 == 0", f"{v} == {c}", f"{v} < {c}"])
  if roll(key, 3) < 300 {
    f"{base} {choice(key, 4, ["and", "or"])} {choice(key, 5, names)} != {rint(key, 6, 0, 9)}"
  } else {
    base
  }
}

pure mixed_scond(key: Int, names: List[Str]) -> Str {
  let v = choice(key, 0, names)
  let c = rint(key, 1, 0, 9)
  choice(key, 2, [f"{v} > {c}", f"{v} % 2 == 0", f"{v} == {c}", f"{v} < {c}", f"div({v}) > 0"])
}

pure mixed_block(key: Int, depth: Int, outer_names: List[Str], inloop: Bool, top: Bool, indent: Int) -> List[Str] {
  var out = []
  var names = outer_names
  let p = pad(indent)
  let prelude = roll(key, 1) < 500
  for step in range(rint(key, 2, 1, 5)) {
    let sk = sub(key, 100 + step)
    let k = roll(sk, 0)
    let v = f"v{depth}_{step}"
    let sub_expr = sub(sk, 1) |> mixed_expr(_, names)
    let name = choice(sk, 2, names)
    let inner = sub(sk, 3)
    let other = sub(sk, 4)
    if step == 0 and prelude {
      out += [f"{p}let {v} = noisy({sub_expr})"]
      names += [v]
    } else if k < 150 {
      out += [f"{p}let {v} = {sub_expr}"]
      names += [v]
    } else if k < 280 {
      out += [f"{p}let {v} = noisy({sub_expr})"]
      names += [v]
    } else if k < 330 {
      out += [if top { f"{p}let {v} = check({sub_expr}) ?? 2" } else { f"{p}let {v} = check({sub_expr})?" }]
      names += [v]
    } else if k < 400 {
      out += [f"{p}t += {sub_expr}"]
    } else if k < 460 {
      out += [f"{p}t = t + noisy({name})"]
    } else if k < 500 {
      out += [f"{p}t += div({sub_expr})"]
    } else if k < 560 {
      out += [p + "print \"p\" $" + name + " $t"]
    } else if k < 620 {
      out += [f"{p}defer {{ print \"d{depth}_{step}\" $" + name + " }"]
    } else if k < 750 and depth < 4 {
      out += [f"{p}if {mixed_cond(sub(sk, 5), names)} {{"]
      out += mixed_block(inner, depth + 1, names, inloop, top, indent + 1)
      if roll(sk, 6) < 400 {
        out += [f"{p}}} else {{"]
        out += mixed_block(other, depth + 1, names, inloop, top, indent + 1)
      }

      out += [f"{p}}}"]
    } else if k < 820 and depth < 3 {
      if roll(sk, 5) < 500 {
        out += [f"{p}for {v} in range({rint(sk, 6, 0, 4)}) {{"]
      } else {
        out += [f"{p}for {v} in [{rint(sk, 6, 0, 9)}, {rint(sk, 7, 0, 9)}, {rint(sk, 8, 0, 9)}] {{"]
      }

      out += mixed_block(inner, depth + 1, [@names, v], true, top, indent + 1)
      out += [f"{p}}}"]
    } else if k < 860 and inloop {
      out += [f"{p}if {mixed_cond(sub(sk, 5), names)} {{ continue }}"]
    } else if k < 900 and inloop {
      out += [f"{p}if {mixed_cond(sub(sk, 5), names)} {{ break }}"]
    } else if k < 930 and ! top {
      out += [f"{p}if {mixed_cond(sub(sk, 5), names)} {{ return t + {name} }}"]
    } else if k < 960 and depth < 4 {
      out += [f"{p}match f\"{{{name} % 3}}\" {{"]
      out += [f"{p}  \"0\" => {{"]
      out += mixed_block(inner, depth + 1, names, inloop, top, indent + 2)
      out += [f"{p}  }}"]
      out += [f"{p}  \"1\" => t += 1"]
      out += [f"{p}  else => {{"]
      out += mixed_block(other, depth + 1, names, inloop, top, indent + 2)
      out += [f"{p}  }}"]
      out += [f"{p}}}"]
    } else if k < 975 {
      let first = sub(sk, 5) |> mixed_scond(_, names)
      let second = sub(sk, 6) |> mixed_scond(_, names)
      let third = sub(sk, 7) |> mixed_scond(_, names)
      out += [f"{p}let {v} = {first} {choice(sk, 8, ["and", "or"])} ({second} {choice(sk, 9, ["and", "or"])} {third})"]
      out += [f"{p}if {v} {{ t += 3 }}"]
    } else if k < 980 {
      out += [f"{p}let {v} = f\"s{{{name}}}\".trim().byte_len()"]
      names += [v]
    } else if k < 985 {
      out += [f"{p}t = noisy(t % 50)"]
    } else if k < 990 {
      out += [if top { f"{p}t += check({name}) ?? 1" } else { f"{p}t += check({name})?" }]
    } else if k < 995 and depth < 3 {
      out += [f"{p}var {v} = 0"]
      out += [f"{p}while {v} < {rint(sk, 5, 0, 3)} {{"]
      out += [f"{p}  {v} += 1"]
      out += mixed_block(inner, depth + 1, [@names, v], true, top, indent + 1)
      out += [f"{p}}}"]
    } else {
      out += [f"{p}t -= 1"]
    }
  }

  out
}

pure mixed_program(seed: Int, top: Bool) -> Program {
  let key = mix(seed * 7919 + 17)
  if top {
    var lines = [
      "var t = 0",
      "proc peek() [io] { print \"peek\" $t }",
      "let seed = 3",
      f"for x in {inputs(key, 10)} {{",
    ]
    lines += mixed_block(sub(key, 11), 0, ["x", "t", "seed"], true, true, 1)
    lines += ["  peek()", "}", "print $t"]
    return {definitions: head_mixed, entry: lines.join("\n") + "\n", toplevel: true}
  }

  var body = [
    "proc work(xs: List[Int], seed: Int) [io, error] -> Result[Int, StepError] {",
    "  var t = 0",
    "  defer { print \"fn-defer\" $t }",
    "  for x in xs {",
  ]
  body += mixed_block(sub(key, 11), 0, ["x", "t", "seed"], true, false, 2)
  body += ["  }", "  Ok(t)", "}"]
  let tail = [
    "for s in range(3) {",
    f"  match work({inputs(key, 10)}, s) {{",
    "    Ok(v) => print \"ok\" $v",
    "    Err(e) => print \"err\" $e.message",
    "  }",
    "}",
  ]
  {definitions: head_mixed + body.join("\n") + "\n", entry: tail.join("\n") + "\n", toplevel: false}
}

pure frames_statement(key: Int, names: List[Str], p: Str, inloop: Bool, label: Str) -> List[Str] {
  let k = roll(key, 0)
  let v = choice(key, 1, names)
  return [p + "print \"p\" $" + v + " $t"] when k < 300

  return [f"{p}defer {{ print \"d{label}\" $" + v + " }"] when k < 500

  return [f"{p}t = t + noisy({v})"] when k < 700

  return [f"{p}t = t + div({v} + {rint(key, 2, 0, 20)}) * 0 + noisy(t % 9)"] when k < 800

  return [f"{p}if {v} > {rint(key, 2, 0, 9)} {{ break }}"] when k < 900 and inloop

  [p + "eprint \"e\" $" + v]
}

pure frames_statements(key: Int, names: List[Str], p: Str, inloop: Bool, count: Int) -> List[Str] {
  let out: List[Str] = collect {
    for index in range(count) {
      yield @frames_statement(sub(key, 200 + index), names, p, inloop, f"{index}_{p.byte_len()}_{key % 1000}")
    }
  }
  out
}

pure frames_loop_head(key: Int, w: Str, names: List[Str]) -> Str {
  let k = roll(key, 0)
  if k < 400 {
    return f"for {w} in range({choice(key, 1, names)} % 4, {rint(key, 2, 0, 5)})"
  }

  return f"for {w} in range({rint(key, 1, 0, 4)})" when k < 600

  if k < 800 {
    return f"for {w} in [{rint(key, 1, 0, 9)}, {rint(key, 2, 0, 9)}, {rint(key, 3, 0, 9)}]"
  }

  f"for {w} in range(div({choice(key, 1, names)}) % 3, 4)"
}

pure frames_body(key: Int, names: List[Str], depth: Int, indent: Int) -> List[Str] {
  let p = pad(indent)
  let shapes = if depth < 2 {
    ["frames", "one_inplace", "if", "match", "nested"]
  } else {
    ["frames", "one_inplace", "if", "match"]
  }
  let shape = choice(key, 0, shapes)
  let v = choice(key, 1, names)
  var out = []
  if shape == "frames" {
    out = frames_statements(sub(key, 2), names, p, true, rint(key, 3, 1, 3))
  } else if shape == "one_inplace" {
    out = frames_statements(sub(key, 2), names, p, true, rint(key, 3, 0, 2))
    out += [f"{p}t += {choice(key, 4, names)} % 5"]
    out += frames_statements(sub(key, 5), names, p, true, rint(key, 6, 1, 2))
  } else if shape == "if" {
    out = [f"{p}if {v} % 3 == {rint(key, 2, 0, 2)} {{"]
    out += frames_statements(sub(key, 3), names, p + "  ", true, rint(key, 4, 1, 3))
    out += [f"{p}}} else {{"]
    out += frames_statements(sub(key, 5), names, p + "  ", true, rint(key, 6, 1, 3))
    out += [f"{p}}}"]
  } else if shape == "match" {
    out = [f"{p}match f\"{{{v} % 3}}\" {{", f"{p}  \"0\" => {{"]
    out += frames_statements(sub(key, 3), names, p + "    ", true, rint(key, 4, 1, 3))
    out += [f"{p}  }}", f"{p}  \"1\" => {{"]
    out += frames_statements(sub(key, 5), names, p + "    ", true, rint(key, 6, 1, 3))
    out += [f"{p}  }}", f"{p}  else => {{"]
    out += frames_statements(sub(key, 7), names, p + "    ", true, rint(key, 8, 1, 3))
    out += [f"{p}  }}", f"{p}}}"]
  } else {
    let w = f"w{depth + 1}"
    out = [f"{p}{frames_loop_head(sub(key, 2), w, names)} {{"]
    out += frames_body(sub(key, 3), [@names, w], depth + 1, indent + 1)
    out += [f"{p}}}"]
  }

  if roll(key, 9) < 300 {
    out += [f"{p}if {choice(key, 10, names)} == {rint(key, 11, 0, 9)} {{ continue }}"]
  }

  out
}

pure frames_program(seed: Int, top: Bool) -> Program {
  let key = mix(seed * 7919 + 29)
  if top {
    var lines = ["var t = 0", "let s = 2", f"{frames_loop_head(key, "w0", ["s", "t"])} {{"]
    lines += frames_body(sub(key, 1), ["w0", "s", "t"], 0, 1)
    lines += ["}", "print $t"]
    return {definitions: head_frames, entry: lines.join("\n") + "\n", toplevel: true}
  }

  var lines = [
    "proc work(s: Int) [io] -> Int {",
    "  var t = 0",
    "  defer { print \"fn\" $t }",
    f"  {frames_loop_head(key, "w0", ["s", "t"])} {{",
  ]
  lines += frames_body(sub(key, 1), ["w0", "s", "t"], 0, 2)
  lines += ["  }", "  t", "}"]
  {
    definitions: head_frames + lines.join("\n") + "\n",
    entry: "for k in range(3) { print \${work(k)} }\n",
    toplevel: false,
  }
}

## The program for `seed`; the same arguments always give the same text.
export pure generate(seed: Int, shape: Shape, toplevel: Bool) -> Program {
  match shape {
    Mixed => mixed_program(seed, toplevel)
    Frames => frames_program(seed, toplevel)
  }
}

## The generator shape and mode of the `index`th program, cycling through all four.
export pure kind_for(index: Int) -> Kind {
  kinds[index % kinds.len()]
}

## The whole text of a generated program.
export pure program_text(program: Program) -> Str {
  program.definitions + program.entry
}

pure kind_label(kind: Kind) -> Str {
  let shape = match kind.shape {
    Mixed => "mixed",
    Frames => "frames",
  }
  f"{shape}, {if kind.toplevel { "top level" } else { "proc" }}"
}

pure route_prefix(forced: Bool) -> List[Str] {
  let base = ["env", "-u", "XSH_INTERNAL_TEST_FORCE_FRAMES", "XSH_PREPARED_CACHE=off"]
  if forced { [@base, "XSH_INTERNAL_TEST_FORCE_FRAMES=1"] } else { base }
}

pure without_executable_lines(stderr: Str) -> Str {
  [line + "\n" for line in stderr.split("\n") if line != "" and ! line.starts_with("executable:")].join("")
}

## A unified-style diff of the first differing region, at most 40 lines.
export pure line_diff(default: Str, forced: Str) -> Str {
  let before = default.split("\n")
  let after = forced.split("\n")
  var start = 0
  while start < before.len() and start < after.len() and before[start] == after[start] {
    start += 1
  }

  var tail = 0
  while tail < before.len() - start and tail < after.len() - start
    and before[before.len() - 1 - tail] == after[after.len() - 1 - tail] {
    tail += 1
  }

  var lines = ["--- default", "+++ frames"]
  lines += [" " + before[start - 1]] when start > 0
  lines += ["-" + line for line in before[start..before.len() - tail]]
  lines += ["+" + line for line in after[start..after.len() - tail]]
  lines += [" " + before[before.len() - tail]] when tail > 0
  let shown = if lines.len() > 40 { 40 } else { lines.len() }
  lines[0..shown].join("\n")
}

## Runs one program; `forced` selects the frames route. Prepared caches are off.
export proc run_program(xsh: Path, program_path: Path, forced: Bool) [process, error] -> Result[Outcome, Error] {
  let prefix = route_prefix(forced)
  let attempt = try run.capture --text --timeout=60s @prefix $xsh $program_path
  match attempt {
    Ok(done) => Ok({
      stdout: done.stdout,
      stderr: without_executable_lines(done.stderr),
      status: f"{done.status.shell_code()?}",
    })
    Err(ProcessError.Timeout {..}) => Ok({stdout: "", stderr: "", status: "timeout"})
    Err(failure) => Err(failure)
  }
}

## Differences in exit status, stdout and stderr between the two routes.
export proc output_differences(xsh: Path, program_path: Path) [process, error] -> Result[List[Str], Error] {
  let default = run_program(xsh, program_path, false)?
  let forced = run_program(xsh, program_path, true)?
  let found: List[Str] = collect {
    yield f"the program does not check:\n{default.stderr}" when default.status == "2"

    if default.status != forced.status {
      yield f"exit status: default {default.status}, frames {forced.status}"
    }

    if default.stdout != forced.stdout {
      yield f"stdout differs:\n{line_diff(default.stdout, forced.stdout)}"
    }

    if default.stderr != forced.stderr {
      yield f"stderr differs:\n{line_diff(default.stderr, forced.stderr)}"
    }
  }
  found
}

## The normalized coverage JSON of the program wrapped in one test, or null when xsht fails.
export proc coverage_report(
  xsht: Path,
  program: Program,
  workdir: Path,
  forced: Bool,
) [fs, process, env, error] -> Result[Str?, Error] {
  let tests = fp"{workdir}/tests"
  tests.mkdir()
  let entry = [if line == "" { "" } else { f"  {line}\n" } for line in program.entry.split("\n") if line != ""].join("")
  fp"{tests}/main.xsh".write(f"{program.definitions}test test_routes {{\n{entry}}}\n")
  let report = fp"{workdir}/{if forced { "frames.json" } else { "default.json" }}"
  let prefix = route_prefix(forced)
  var finished = true
  cd (workdir) {
    let attempt = try run.capture --text --timeout=60s @prefix $xsht test --cov-json $report
    if attempt is Err(ProcessError.Timeout {..}) {
      finished = false
    } else {
      let _ = attempt?
    }
  }

  return null unless finished
  return null unless report.exists()
  json.encode(json.decode(report.read_text()?)?, pretty: true)?
}

## Differences between the coverage reports of the two routes.
export proc coverage_differences(
  xsht: Path,
  program: Program,
  workdir: Path,
) [fs, process, env, error] -> Result[List[Str], Error] {
  let default = coverage_report(xsht, program, workdir, false)?
  let forced = coverage_report(xsht, program, workdir, true)?
  if default == null or forced == null {
    return [
      f"coverage report missing: default {if default == null { "absent" } else { "present" }}, frames {if forced == null { "absent" } else { "present" }}",
    ]
  }

  return [f"coverage differs:\n{line_diff(default, forced)}"] when default != forced
  []
}

## Checks `count` programs numbered from `seed`; returns one report per failing program.
export proc run_differential(options: Options) [fs, process, env, error] -> Result[List[Str], Error] {
  let handle = fs.tempdir()?
  let scratch = handle.host_path()?
  let failures: List[Str] = collect {
    for number in range(options.seed, options.seed + options.count) {
      let kind = kind_for(number)
      let program = generate(number, kind.shape, kind.toplevel)
      let label = f"seed {number} ({kind_label(kind)})"
      let workdir = fp"{scratch}/{number}"
      workdir.mkdir()
      let source = fp"{workdir}/program.xsh"
      source.write(program_text(program))
      var found = output_differences(options.xsh, source)?
      if options.coverage and ! kind.toplevel {
        found += coverage_differences(options.xsht, program, fp"{workdir}/cov")?
      }

      if ! found.is_empty() {
        yield label + "\n" + found.join("\n")
        if options.keep != p"" {
          options.keep.mkdir()
          fp"{options.keep}/seed{number}.xsh".write(program_text(program))
        }
      }
    }
  }
  failures
}

proc usage(message: Str) {
  eprint f"route_differential: {message}"
  eprint "usage: route_differential.xsh --xsh PATH [--xsht PATH] [--seed N] [--count N] [--coverage] [--keep DIR]"
  exit 2
}

proc main(...raw: List[Str]) [fs, process, env, error, io] {
  let parsed = cli.parse(
    raw,
    {
      xsh: {form: "--xsh PATH", required: true},
      xsht: {form: "--xsht PATH", default: ""},
      seed: {form: "--seed N", default: 0},
      count: {form: "--count N", default: 8},
      coverage: {form: "--coverage", default: false},
      keep: {form: "--keep DIR", default: ""},
    },
  )?
  let options = Options(
    xsh: fp"{parsed.xsh}",
    xsht: fp"{parsed.xsht}",
    seed: parsed.seed,
    count: parsed.count,
    coverage: parsed.coverage,
    keep: fp"{parsed.keep}",
  )
  usage("--coverage needs --xsht") when options.coverage and options.xsht == p""
  usage("--count must be positive") when options.count < 1
  let failures = run_differential(options)?
  for failure in failures {
    eprint $failure
  }

  print f"{options.count - failures.len()} of {options.count} programs agree between the default route and forced frames"
  exit 1 unless failures.is_empty()
}
