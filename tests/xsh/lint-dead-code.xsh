type Captured = {status: Status, stdout: Str, stderr: Str}

const unreachable = "warn[lint.dead-code]: unreachable code"

# Runs `xsht lint` with `arguments` on `file`.
proc lint(file: Path, arguments: List[Str]) [process, env, error] -> Result[Captured] {
  run.capture --text "xsht" lint @arguments $file
}

# The first line of each diagnostic in `stderr`, `SEVERITY[CODE]: MESSAGE`,
# in the order they were reported.
pure headers(stderr: Str) -> List[Str] {
  let found = collect {
    for line in stderr.lines() {
      yield line when rx"^(warn|err|note)\[[^\]]+\]: ".matches(line)
    }
  }

  found
}

# Writes `source` to a fresh `dead.xsh` and reports its dead code alone.
proc dead_code(ctx: TestContext, source: Str) [fs, process, env, error] -> Result[Captured] {
  let root = test.temp_dir(ctx, name: "dead-code")?
  let file = fp"{root}/dead.xsh"
  file.write(source)
  lint(file, ["--only", "lint.dead-code"])
}

# Writes `source` to a fresh `callables.xsh` and reports its unused callables
# alone.
proc unused_callables(ctx: TestContext, source: Str) [fs, process, env, error] -> Result[Captured] {
  let root = test.temp_dir(ctx, name: "unused-callable")?
  let file = fp"{root}/callables.xsh"
  file.write(source)
  lint(file, ["--only", "lint.unused-callable"])
}

# Writes `source` to a fresh file, applies every fix `xsht lint` offers for
# it, and requires the result to check and to be laid out as `xsht fmt`
# prints it.
proc assert_fixes_check_and_stay_formatted(ctx: TestContext, source: Str) [fs, process, env, error] {
  let root = test.temp_dir(ctx, name: "fixed")?
  let file = fp"{root}/fixed.xsh"
  file.write(source)
  let fixed = lint(file, ["--fix"])?
  assert fixed.status.exited_with(0) or fixed.status.exited_with(1), fixed.stderr
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
  let formatted = run.capture --text "xsht" fmt --check $file
  assert formatted.status.exited_with(0), formatted.stdout + formatted.stderr
}

test test_lint_reports_dead_code_after_all_returning_match { |ctx|
  let source = "enum Tok { TOp(Str), TEOF }\n\npure is_op(t: Tok, name: Str) -> Bool {\n  match t {\n    TOp(s) => return s == name\n    else => return false\n  }\n\n  return false\n}\n"
  let reported = dead_code(ctx, source)?
  assert headers(reported.stderr) == [unreachable], reported.stderr
  assert "dead.xsh:9:3\n" in reported.stderr, reported.stderr
  assert_fixes_check_and_stay_formatted(ctx, source)
}

test test_lint_reports_dead_code_after_return { |ctx|
  let source = "proc work() {\n  return\n  print \"never\"\n}\n"
  let reported = dead_code(ctx, source)?
  assert headers(reported.stderr) == [unreachable], reported.stderr
  assert "dead.xsh:3:3\n" in reported.stderr, reported.stderr
  assert_fixes_check_and_stay_formatted(ctx, source)
}

test test_lint_reports_one_dead_region_after_loop_branches_exit { |ctx|
  let reported = dead_code(
    ctx,
    "proc work(stop: Bool) {\n  loop {\n    if stop {\n      break\n    } else {\n      return\n    }\n    print \"unreachable\"\n    print \"also unreachable\"\n  }\n  print \"reachable\"\n}\n",
  )?
  # One finding covers the region; it starts at its first statement.
  assert headers(reported.stderr) == [unreachable], reported.stderr
  assert "dead.xsh:8:5\n      print \"unreachable\"\n" in reported.stderr, reported.stderr
}

test test_lint_keeps_following_code_reachable_after_conditional_exit_and_zero_iteration_loop { |ctx|
  let reported = dead_code(
    ctx,
    "proc work(stop: Bool) {\n  return when stop\n  while stop {\n    return\n  }\n  print \"reachable\"\n}\n",
  )?
  assert reported.status.exited_with(0), reported.stderr
  assert headers(reported.stderr) == [], reported.stderr
}

test test_lint_keeps_pattern_condition_fallback_reachable { |ctx|
  let reported = dead_code(
    ctx,
    "proc work(outcome: Result[Int]) {\n  if let Ok(value) = outcome {\n    return\n  }\n  print \"reachable after pattern condition\"\n}\n",
  )?
  assert reported.status.exited_with(0), reported.stderr
  assert headers(reported.stderr) == [], reported.stderr
}

test test_lint_flow_preserves_defer_try_and_sugar_continuations { |ctx|
  let reported = dead_code(
    ctx,
    "proc deferred() {\n  defer { print \"cleanup\" }\n  print \"reachable after defer\"\n}\n\nproc repeated(count: Int) {\n  for _ in range(count) { return }\n  print \"reachable after repeat\"\n}\n\nproc indexed() {\n  for index, item in [\"item\"] { return }\n  print \"reachable after indexed loop\"\n}\n\nproc propagated() [error] {\n  let value = \"7\".parse_int()?\n  print \"reachable after try\"\n}\n\nproc guarded(ready: Bool) [error] {\n  guard ready else { fail \"not ready\" }\n  print \"reachable after guard\"\n}\n\nproc waited() [time, error] {\n  wait until true within 1ms\n  print \"reachable after wait\"\n}\n",
  )?
  assert reported.status.exited_with(0), reported.stderr
  assert headers(reported.stderr) == [], reported.stderr
}

test test_lint_flow_keeps_producer_returns_inside_the_producer { |ctx|
  let reported = dead_code(
    ctx,
    "stream values() -> Stream[Int] {\n  return\n  yield 1\n}\n\nproc later() {\n  print \"reachable\"\n}\n",
  )?
  assert headers(reported.stderr) == [unreachable], reported.stderr
  assert "dead.xsh:3:3\n" in reported.stderr, reported.stderr
}

test test_lint_flow_carries_atomic_body_returns_to_the_enclosing_sequence { |ctx|
  let reported = dead_code(
    ctx,
    "proc publish(dest: Path) [fs, error] -> Result[Unit] {\n  atomically replace dest as partial {\n    return\n  }\n  print \"unreachable\"\n}\n",
  )?
  assert headers(reported.stderr) == [unreachable], reported.stderr
  assert "dead.xsh:5:3\n" in reported.stderr, reported.stderr
}

test test_lint_flow_preserves_guard_fail_pacing_and_builder_transfers { |ctx|
  let reported = dead_code(
    ctx,
    "proc guarded(ready: Bool) {\n  guard ready else { return }\n  print \"reachable after block guard\"\n}\n\nproc unless_return(stop: Bool) {\n  return unless stop\n  print \"reachable after unless\"\n}\n\nproc paced() [time, error] {\n  wait until true within 1ms every 1ms\n  wait until true within 1ms backoff 1ms..4ms\n  print \"reachable after waits\"\n}\n\nproc failed() [error] {\n  fail \"failed\"\n  print \"unreachable after fail\"\n}\n\nproc built(stop: Bool) [process, error] {\n  let command = process.command_argv(\n    \"true\", [\"true\"],\n    timeout: if stop { return } else { return },\n  )\n  print \"unreachable after builder\"\n}\n",
  )?
  assert headers(reported.stderr) == [unreachable, unreachable], reported.stderr
  assert "dead.xsh:19:3\n" in reported.stderr, reported.stderr
  assert "dead.xsh:27:3\n" in reported.stderr, reported.stderr
}

test test_lint_keeps_code_after_loop_break_reachable_but_reports_dead_loop_body { |ctx|
  let reported = dead_code(
    ctx,
    "proc work(stop: Bool) {\n  loop {\n    if stop {\n      break\n    } else {\n      continue\n    }\n    print \"dead in loop body\"\n  }\n  print \"reachable after break\"\n}\n",
  )?
  assert headers(reported.stderr) == [unreachable], reported.stderr
  assert "dead.xsh:8:5\n      print \"dead in loop body\"\n" in reported.stderr, reported.stderr
}

test test_lint_reports_dead_code_after_match_without_a_normal_no_arm_path { |ctx|
  let reported = dead_code(
    ctx,
    "proc work(choice: Int) {\n  match choice {\n    1 => return\n  }\n  print \"unreachable\"\n}\n",
  )?
  assert headers(reported.stderr) == [unreachable], reported.stderr
  assert "dead.xsh:5:3\n" in reported.stderr, reported.stderr
}

test test_lint_reports_dead_code_after_all_match_arms_exit { |ctx|
  let reported = dead_code(
    ctx,
    "proc work() {\n  match Ok(1) {\n    Ok(value) => { return }\n    Err(_) => { return }\n  }\n  print \"unreachable\"\n}\n",
  )?
  assert headers(reported.stderr) == [unreachable], reported.stderr
  assert "dead.xsh:6:3\n" in reported.stderr, reported.stderr
}

test test_lint_reports_dead_code_after_exit { |ctx|
  let source = "proc main() {\n  exit 0\n  print \"unreachable\"\n}\n"
  let reported = dead_code(ctx, source)?
  assert headers(reported.stderr) == [unreachable], reported.stderr
  assert "dead.xsh:3:3\n" in reported.stderr, reported.stderr
  assert_fixes_check_and_stay_formatted(ctx, source)
}

test test_lint_reports_unused_callable_but_keeps_main_calls_and_dynamic_references_live { |ctx|
  let source = "pure direct() -> Str {\n  return \"direct\"\n}\n\npure dynamic() -> Str {\n  return \"dynamic\"\n}\n\npure unused() -> Str {\n  return \"unused\"\n}\n\nproc main() {\n  let callback = dynamic\n  print direct() callback.call()\n}\n"
  let reported = unused_callables(ctx, source)?
  assert headers(reported.stderr) == ["warn[lint.unused-callable]: unused callable `unused`"], reported.stderr
  assert_fixes_check_and_stay_formatted(ctx, source)
}

# `[dead-code] exclude` turns off the reachability rules for the matching
# files and nothing else.
test test_lint_config_disables_dead_code_diagnostics_without_disabling_other_lints { |ctx|
  let root = test.temp_dir(ctx, name: "dead-code-excluded")?
  let file = fp"{root}/main.xsh"
  let source = "pure unused() -> Str {\n  return \"unused\"\n}\n\nproc main() {\n  let unused = 1\n}\n\nproc dead() {\n  return\n  print \"dead\"\n}\n"
  file.write(source)
  let enabled = lint(file, [])?
  assert "warn[lint.dead-code]" in enabled.stderr, enabled.stderr
  assert "warn[lint.unused-callable]" in enabled.stderr, enabled.stderr

  fp"{root}/xsht-config.ini".write("[dead-code]\nexclude = *.xsh\n")
  let disabled = lint(file, [])?
  assert "lint.dead-code" not in disabled.stderr, disabled.stderr
  assert "lint.unused-callable" not in disabled.stderr, disabled.stderr
  assert "warn[lint.unused-local]" in disabled.stderr, disabled.stderr
  assert_fixes_check_and_stay_formatted(ctx, source)
}

# A call inside the local's scope is `check.call-target` (the runtime
# would call the local); after the scope ends the call is the function's.
test test_lint_follows_declared_callable_resolution_past_local_bindings { |ctx|
  let reported = unused_callables(
    ctx,
    "pure helper() -> Str {\n  return \"callable\"\n}\n\nproc main() {\n  if true {\n    let helper = 1\n    print \$helper\n  }\n  print helper()\n}\n",
  )?
  assert reported.status.exited_with(0), reported.stderr
  assert headers(reported.stderr) == [], reported.stderr
}

test test_lint_callable_edges_include_reachable_defaults_and_ignore_shadowed_cli_values { |ctx|
  let root = test.temp_dir(ctx, name: "callable-default-cli-shadow")?
  let file = fp"{root}/main.xsh"
  file.write(
    "pure default_target() -> Int {\n  return 1\n}\n\npure selected(value: Int = default_target()) -> Int {\n  return value\n}\n\npure shadowed() -> Int {\n  return 9\n}\n\nlet shadowed = 2\ncli main() [] {\n  print selected()\n  print $shadowed\n}\n",
  )
  let reported = lint(file, ["--only", "lint.unused-callable"])?
  assert headers(reported.stderr) == ["warn[lint.unused-callable]: unused callable `shadowed`"], reported.stderr
}

test test_lint_signal_hooks_use_final_top_level_bindings_and_order_findings_by_source { |ctx|
  let reported = unused_callables(
    ctx,
    "pure z_unused() -> Int {\n  return 1\n}\n\npure shadowed() -> Int {\n  return 2\n}\n\non USR1 [] {\n  let callback = shadowed\n}\n\nlet shadowed = 3\npure a_unused() -> Int {\n  return 4\n}\n",
  )?
  assert headers(reported.stderr) == [
    "warn[lint.unused-callable]: unused callable `z_unused`",
    "warn[lint.unused-callable]: unused callable `shadowed`",
    "warn[lint.unused-callable]: unused callable `a_unused`",
  ], reported.stderr
}

test test_lint_resource_scope_body_fields_shadow_top_level_callables { |ctx|
  let reported = unused_callables(
    ctx,
    "pure target() -> Int {\n  return 1\n}\n\nproc main(root: Path) [fs, error] -> Result[Path] {\n  let value = with target = fs.open_root(root)? {\n    target.host_path()?\n  }\n  value\n}\n",
  )?
  assert reported.status.exited_with(1), reported.stderr
  assert headers(reported.stderr) == ["warn[lint.unused-callable]: unused callable `target`"], reported.stderr
}

test test_lint_resource_scope_initializers_use_prior_bindings_and_names_do_not_escape { |ctx|
  let reported = unused_callables(
    ctx,
    "pure first() -> Int {\n  return 1\n}\n\npure second() -> Int {\n  return 2\n}\n\npure escaped() -> Int {\n  return 3\n}\n\nproc main() [fs, error] -> Result[Path] {\n  let value = with first = fs.tempdir()?, second = fs.open_root(first.host_path()?)?, escaped = fs.open_root(first.host_path()?)? {\n    second.host_path()?\n  }\n  let callback = escaped\n  value\n}\n",
  )?
  assert headers(reported.stderr) == [
    "warn[lint.unused-callable]: unused callable `first`",
    "warn[lint.unused-callable]: unused callable `second`",
  ], reported.stderr
}

test test_lint_resource_scope_initializer_resolves_outer_callable_before_binding { |ctx|
  let reported = unused_callables(
    ctx,
    "pure target(root: Path) -> Path {\n  return root\n}\n\nproc main(root: Path) [fs, error] -> Result[Path] {\n  let value = with target = fs.open_root(target(root))? {\n    target.host_path()?\n  }\n  value\n}\n",
  )?
  assert reported.status.exited_with(0), reported.stderr
  assert headers(reported.stderr) == [], reported.stderr
}

test test_lint_callable_reachability_uses_import_aliases_and_reports_shared_modules_once { |ctx|
  let root = test.temp_dir(ctx, name: "callable-shared-import")?
  fp"{root}/helper.xsh".write(
    "##! Shared helper.\n## Exposes the shared API.\nexport pure public_api() -> Int {\n  return private_helper()\n}\n\npure private_helper() -> Int {\n  return 1\n}\n\npure unused_helper() -> Int {\n  return 2\n}\n",
  )
  let first = fp"{root}/first.xsh"
  let second = fp"{root}/second.xsh"
  first.write("use helper as alias\n\nproc main() {\n  let callback = alias.public_api\n  print callback()\n}\n")
  second.write("use helper as alias\n\nproc main() {\n  print alias.public_api()\n}\n")
  let reported = run.capture --text "xsht" lint --only lint.unused-callable $first $second
  assert reported.status.exited_with(1), reported.stderr
  assert headers(reported.stderr) == ["warn[lint.unused-callable]: unused callable `unused_helper`"], reported.stderr
}

test test_lint_keeps_native_tests_exports_and_recursive_callables_live { |ctx|
  let source = "##! Callable reachability fixture.\n## Calls the reachable helper chain.\nexport pure public_api() -> Int {\n  return helper()\n}\n\npure helper() -> Int {\n  return recursive_a()\n}\n\npure recursive_a() -> Int {\n  return recursive_b()\n}\n\npure recursive_b() -> Int {\n  return 1\n}\n\ntest test_callable_roots {\n  print public_api()\n}\n"
  let reported = unused_callables(ctx, source)?
  assert reported.status.exited_with(0), reported.stderr
  assert headers(reported.stderr) == [], reported.stderr
  assert_fixes_check_and_stay_formatted(ctx, source)
}

test test_lint_reports_unused_module_callable_without_reporting_exported_module_api { |ctx|
  let root = test.temp_dir(ctx, name: "module-reachability")?
  fp"{root}/helper.xsh".write(
    "##! Helper reachability fixture module.\n## Exposes the reachable public API.\nexport pure public_api() -> Int {\n  return private_helper()\n}\n\npure private_helper() -> Int {\n  return 1\n}\n\npure unused_helper() -> Int {\n  return 2\n}\n",
  )
  let entry = fp"{root}/main.xsh"
  entry.write("use helper\n\nproc main() {\n  print helper.public_api()\n}\n")
  let reported = lint(entry, ["--only", "lint.unused-callable"])?
  assert headers(reported.stderr) == ["warn[lint.unused-callable]: unused callable `unused_helper`"], reported.stderr
  # The finding is located in the module that declares the callable.
  assert "helper.xsh:11:1\n" in reported.stderr, reported.stderr
}

test test_lint_counts_a_record_type_annotation_as_a_type_use { |ctx|
  let root = test.temp_dir(ctx, name: "type-use")?
  let file = fp"{root}/types.xsh"
  let declaration = "type Accum = {total: Int, out: List[Str]}\n"
  file.write(declaration + "let initial = 1\n")
  let unused = lint(file, ["--only", "lint.unused-type"])?
  assert headers(unused.stderr) == ["warn[lint.unused-type]: unused type declaration `Accum`"], unused.stderr

  let source = declaration + "let initial: Accum = {total: 0, out: []}\n"
  file.write(source)
  let reported = lint(file, ["--only", "lint.unused-type"])?
  assert reported.status.exited_with(0), reported.stderr
  assert headers(reported.stderr) == [], reported.stderr
  assert_fixes_check_and_stay_formatted(ctx, source)
}

test test_lint_counts_nested_type_references_as_uses { |ctx|
  let root = test.temp_dir(ctx, name: "nested-type-use")?
  let file = fp"{root}/types.xsh"
  let used = [
    r"""type Named = {name: Str}

type Sized = {size: Int}

pure label(item: Union[Named, Sized]) -> Str {
  match item {
    named is Named => named.name
    sized is Sized => f"{sized.size}"
  }
}

print label({name: "a"})
""",
    r"""type Named = {name: Str}

pure count(items: List[Union[Named, Int]]?) -> Int {
  (items ?? []).len()
}

print count(null)
""",
    r"""type Request = {path: Str}

type Reply = {status: Int}

pure ok(request: Request) -> Reply {
  {status: request.path.byte_len()}
}

pure serve(handler: pure(request: Request) -> Reply) -> Int {
  handler({path: "/"}).status
}

print serve(ok)
""",
    r"""type Request = {path: Str}

type Reply = {status: Int}

pure serve(handler: pure(request: Request) -> Reply) -> Int {
  handler({path: "/"}).status
}

""",
  ]
  for source in used {
    file.write(source)
    let checked = run.capture --text "xsht" check $file
    assert checked.status.exited_with(0), source + checked.stderr
    let reported = lint(file, ["--only", "lint.unused-type"])?
    assert reported.status.exited_with(0), source + reported.stderr
    assert headers(reported.stderr) == [], source + reported.stderr
  }

  file.write(r"""type Named = {name: Str}

type Spare = {size: Int}

pure count(items: List[Union[Named, Int]]) -> Int {
  items.len()
}

print count([1])
""")
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
  let reported = lint(file, ["--only", "lint.unused-type"])?
  assert reported.status.exited_with(1), reported.stderr
  assert headers(reported.stderr) == ["warn[lint.unused-type]: unused type declaration `Spare`"], reported.stderr
  assert "types.xsh:3:1\n" in reported.stderr, reported.stderr
}

test test_lint_reports_unused_private_const { |ctx|
  let root = test.temp_dir(ctx, name: "unused-const")?
  let file = fp"{root}/constants.xsh"
  file.write("pure read() -> Int { used }\npure shadow(unused: Int) -> Int { unused }\nconst unused = 1\nconst used = 2\nexport const public_value = 3\nprint read()\n")
  let reported = lint(file, ["--only", "lint.unused-const"])?
  assert headers(reported.stderr) == ["warn[lint.unused-const]: unused constant `unused`"], reported.stderr
}

test test_lint_keeps_the_main_of_a_module_that_is_also_run_directly { |ctx|
  let root = test.temp_dir(ctx, name: "dual-use-main")?
  fp"{root}/helper.xsh".write(
    "##! Library that also runs as a command.\n## Exposes the shared API.\nexport pure public_api() -> Int {\n  return 1\n}\n\npure cli_helper() -> Int {\n  return 2\n}\n\nproc main() {\n  print cli_helper()\n}\n",
  )
  let entry = fp"{root}/entry.xsh"
  entry.write("use helper\n\nproc main() {\n  print helper.public_api()\n}\n")
  let reported = lint(entry, ["--only", "lint.unused-callable"])?
  assert reported.status.exited_with(0), reported.stderr
  assert headers(reported.stderr) == [], reported.stderr
}
