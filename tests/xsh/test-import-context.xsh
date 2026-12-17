proc discover(ctx: TestContext, root: Path, expected: Int) {
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let command = process.command_argv(
    tool, [tool, "test", "--jobs", "4"], cwd: root, stdout: out, stderr: err,
  )
  let status = process.run(command)?
  let summary = out.read_text()?
  let diagnostics = err.read_text()?
  assert status.exited_with(0), summary + diagnostics
  assert diagnostics.is_empty(), diagnostics
  assert f"{expected} passed; 0 failed; 0 skipped" in summary, summary
}

# Both entries import the very same file via XSH_MODULE_PATH. Its transitive
# import must still use the configuration nearest each entry, not the first
# project to discover it.
proc context_project(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx)?.resolve()?
  fp"{root}/common".mkdir()
  fp"{root}/xsht-config.ini".write("test_roots = tests\n")
  for side in ["left", "right"] {
    fp"{root}/tests/{side}".mkdir()
    fp"{root}/{side}_modules".mkdir()
    fp"{root}/tests/{side}/xsht-config.ini".write(f"module_path = ../../{side}_modules\n")
  }
  Ok(root)
}

test test_roots_share_imported_modules_during_parallel_discovery { |ctx|
  let root = test.temp_dir(ctx)?.resolve()?
  fp"{root}/tests".mkdir()
  fp"{root}/tests/shared.xsh".write(r"""##! Shared native test value.
## Return its fixed value.
export pure answer() -> Int { 42 }
""")
  fp"{root}/tests/a.xsh".write(r"""use shared
test first_root { |_| assert shared.answer() == 42 }
""")
  fp"{root}/tests/b.xsh".write(r"""use shared
test second_root { |_| assert shared.answer() == 42 }
""")
  discover(ctx, root, 2)
}

test test_roots_resolve_shared_modules_in_their_nearest_config_context { |ctx|
  let root = context_project(ctx)?
  fp"{root}/common/shared.xsh".write(r"""##! Shared native test module.
##! Resolve its dependency from the importing test's project.
use nested
## Return the value from the context-specific dependency.
export pure answer() -> Int { nested.value() }
""")
  fp"{root}/left_modules/nested.xsh".write(r"""##! Left native test dependency.
## Return the left context's value.
export pure value() -> Int { 11 }
""")
  fp"{root}/right_modules/nested.xsh".write(r"""##! Right native test dependency.
## Return the right context's value.
export pure value() -> Int { 22 }
""")
  fp"{root}/tests/left/first.xsh".write(r"""use shared
test left_context { |_| assert shared.answer() == 11 }
""")
  fp"{root}/tests/right/second.xsh".write(r"""use shared
test right_context { |_| assert shared.answer() == 22 }
""")
  env ({XSH_MODULE_PATH: fp"{root}/common"}) {
    discover(ctx, root, 2)
  }
}

test test_roots_lower_contextual_nominal_imports_in_the_selected_scope { |ctx|
  let root = context_project(ctx)?
  fp"{root}/common/shared.xsh".write(r"""##! Shared test helpers over a context-specific nominal module.
use nested as n
## Build this context's tagged value.
export pure state() -> n.State { n.Right }
## Match this context's tag.
export pure is_right(state: n.State) -> Bool { match state { n.Right => true; else => false } }
## Build this context's error family variant.
export pure failure() -> Result[Unit, n.ContextError] { Err(n.ContextError.Right(n.value())) }
## Build its error value directly for a checked identity match.
export pure failure_value() -> n.ContextError { n.ContextError.Right(n.value()) }
## Match this context's error family variant and payload.
export pure is_right_failure(failure: Result[Unit, n.ContextError]) -> Bool { match failure { Err(n.ContextError.Right { value }) => value == n.value(); else => false } }
""")
  fp"{root}/left_modules/nested.xsh".write(r"""##! Left context nominal types.
## The state tags resolved in the left context.
export enum State { Left, Right }
## The error family resolved in the left context.
export error ContextError = Left | Right(value: Int)
## Supply the left error variant's declared payload.
export pure value() -> Int { 11 }
""")
  fp"{root}/right_modules/nested.xsh".write(r"""##! Right context nominal types.
## The state tags resolved in the right context.
export enum State { Left, Right }
## The error family resolved in the right context.
export error ContextError = Left | Right(value: Str)
## Supply the right error variant's declared payload.
export pure value() -> Str { "twenty-two" }
""")
  fp"{root}/common/other.xsh".write(r"""##! A separate error declaration with the same visible family name.
## Keep its same-shaped variant distinct from nested.ContextError.
export error ContextError = Left | Right(value: Int)
""")
  fp"{root}/common/other_right.xsh".write(r"""##! A separate right-shaped error declaration with the same visible family name.
## Keep its same-shaped variant distinct from nested.ContextError.
export error ContextError = Left | Right(value: Str)
""")
  fp"{root}/tests/left/first.xsh".write(r"""use shared
use nested as n
use other as o
let root_failure: Result[Unit, n.ContextError] = Err(n.ContextError.Right(n.value()))
test left_root_context { |_| let state: n.State = n.Right; assert state == n.Right; let failure: Result[Unit, n.ContextError] = Err(n.ContextError.Right(n.value())); assert shared.is_right_failure(failure); assert match failure { Err(n.ContextError.Right { value }) => value == 11; else => false }; assert shared.is_right_failure(root_failure); let direct_error: n.ContextError = n.ContextError.Right(n.value()); let direct: Any = direct_error; assert match direct { o.ContextError.Right { .. } => false; else => true } }
test left_transitive_context { |_| assert shared.is_right(shared.state()); assert shared.is_right_failure(shared.failure()); let transitive: Any = shared.failure_value(); assert match transitive { n.ContextError.Right { value } => value == 11; else => false }; assert match transitive { o.ContextError.Right { .. } => false; else => true } }
""")
  fp"{root}/tests/right/second.xsh".write(r"""use shared
use nested as n
use other_right as o
let root_failure: Result[Unit, n.ContextError] = Err(n.ContextError.Right(n.value()))
test right_root_context { |_| let state: n.State = n.Right; assert state == n.Right; let failure: Result[Unit, n.ContextError] = Err(n.ContextError.Right(n.value())); assert shared.is_right_failure(failure); assert match failure { Err(n.ContextError.Right { value }) => value == "twenty-two"; else => false }; assert shared.is_right_failure(root_failure); let direct_error: n.ContextError = n.ContextError.Right(n.value()); let direct: Any = direct_error; assert match direct { o.ContextError.Right { .. } => false; else => true } }
test right_transitive_context { |_| assert shared.is_right(shared.state()); assert shared.is_right_failure(shared.failure()); let transitive: Any = shared.failure_value(); assert match transitive { n.ContextError.Right { value } => value == "twenty-two"; else => false }; assert match transitive { o.ContextError.Right { .. } => false; else => true } }
""")
  env ({XSH_MODULE_PATH: fp"{root}/common"}) {
    discover(ctx, root, 4)
  }
}
