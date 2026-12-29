const SMALL_STACK = {XSH_TEST_SMALL_EVAL_STACK: "1"}
const FIXTURES = p"tests/fixtures/runtime/stack-depth"

type StackCase = {file: Str, stdout: Str?}

proc stack_source(ctx: TestContext, name: Str, source: Str, stdout: Str? = null, status = 0, stderr: List[Str] = [], clean_stderr = false) {
  let output = test.expect(ctx, source, status:, stderr:, env: SMALL_STACK, name: f"{name}.xsh")?
  if let expected = stdout {
    assert output.stdout == expected, f"{name}: {output.stdout}"
  }
  if clean_stderr {
    assert output.stderr == "", f"{name}: {output.stderr}"
  }
}

pure reversed_record_constructor() -> Str {
  let indices = [index for index in range(64)]
  let fields = [f"field_{index}: Int" for index in indices].join(", ")
  let named = [f"field_{index}: {index}" for index in [63 - index for index in indices]].join(", ")
  let assertions = [f"assert profile.field_{index} == {index}" for index in indices].join("\n")
  f"type Profile = {{{fields}}}\nexport let profile: Profile = Profile({named})\n{assertions}\nprint complete\n"
}

pure nested_arithmetic() -> Str {
  let opens = ["1 + (" for _ in range(1, 40)].join("")
  let closes = [")" for _ in range(1, 40)].join("")
  "let value = " + opens + "1 + 1" + closes + "\n" + r"""print ${value}""" + "\n"
}

test test_a_script_is_prepared_under_a_small_main_stack_limit { |ctx|
  let script = test.temp_file(ctx, name: "nested.xsh", contents: bytes.from_text(nested_arithmetic()))?
  let cache = test.temp_dir(ctx, name: "cold-cache")?
  let wrapper = r"""ulimit -S -s 256 || exit 99; exec "$@" """
  env ({XDG_CACHE_HOME: cache}) {
    let out = run.capture --text /bin/sh -c $wrapper small-stack ${ctx.xsh_bin} $script
    assert out.status.ok, out.stderr
    assert out.stdout == "41\n", out.stdout
  }?
}

# One native case preserves the serial stress lane of the original Rust
# harness. Each script runs in a fresh child with its own small evaluator stack.
test test_small_evaluator_stack_preserves_cli_workloads { |ctx|
  test.timeout(ctx, 600s)
  stack_source(ctx, "small-stack-smoke", r"""let value = 40 + 2
print ${value}
""", "42\n", clean_stderr: true)
  stack_source(ctx, "global-record-constructor", reversed_record_constructor(), "complete\n", clean_stderr: true)
  stack_source(ctx, "deep-expression-nesting", nested_arithmetic())

  let cases: List[StackCase] = [
    {file: "main-self-recursion", stdout: null},
    {file: "main-mutual-recursion", stdout: null},
    {file: "main-nested-blocks", stdout: null},
    {file: "par-map-worker-recursion", stdout: null},
    {file: "nested-lowered-result", stdout: "2\n2\n"},
    {file: "nested-process-result", stdout: "631\n"},
    {file: "nested-result-projections", stdout: "7\n"},
    {file: "projection-argument-order", stdout: "base\nbase cleanup\nindex\nexpected\nbase\nbase cleanup\nouter cleanup\ntrue\n"},
    {file: "nested-result-string-transform", stdout: "MT_TOOL_MAX\n"},
    {file: "yield-delegation", stdout: "full 7\nfull 8\nclosed 0\nclosed 3000\nearly 7\nclosed 0\nclosed 3000\n"},
  ]
  for case in cases {
    let source = fp"{FIXTURES}/{case.file}.xsh".read_text()?
    stack_source(ctx, case.file, source, case.stdout)
  }

  stack_source(ctx, "indexed-frame-defer", r"""
defer run printf "%s\\n" top ?

proc main() -> Result[Unit] {
  defer run printf "%s\\n" proc ?
  fail()?
  return Ok()
}

proc fail() -> Result[Unit] {
  defer run printf "%s\\n" nested ?
  exit 9
  return Ok()
}

main()?
""", "nested\nproc\ntop\n", status: 9, clean_stderr: true)
  let late = fp"{FIXTURES}/yield-delegation-error.xsh".read_text()?
  stack_source(ctx, "yield-delegation-error", late, "row 7\nclosed 0\nclosed 3000\n", status: 3, stderr: ["late-delegation-error"])
}

test test_small_evaluator_stack_preserves_nested_xsht_test_body { |ctx|
  let root = test.temp_dir(ctx, name: "stack-depth-xsht-native-test")?
  fp"{root}/tests".mkdir()
  # Sixty nested if blocks are the deepest body the parser allows here. Each
  # is a statement and a block; one more is parse.nesting-depth.
  let opens = ["  if true {\n" for _ in range(60)].join("")
  let closes = ["  }\n" for _ in range(60)].join("")
  fp"{root}/tests/deep.xsh".write("test test_nested [error] {\n" + opens + "  test.eq(\"ok\", \"ok\")?\n" + closes + "}\n")
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let command = process.command_argv(
    xsht, [xsht, "test", "--exact", "tests/deep.xsh::test_nested"],
    cwd: root, env: SMALL_STACK, stdout:, stderr:, timeout: 120s,
  )
  let status = process.run(command)?
  assert status.exited_with(0), f"nested xsht: {stdout.read_text()?}\n{stderr.read_text()?}"
}
