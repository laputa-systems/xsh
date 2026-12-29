test test_runtime_stats_preserves_deliberately_inherited_descriptors { |ctx|
  let root = test.temp_dir(ctx, name: "runtime-stats-inherited")?.resolve()?
  let script = fp"{root}/probe.xsh"
  script.write(r"""let visible = run.text sh -c "test -e /dev/fd/117 && printf visible"
assert visible == "visible", visible
print "visible"
""")
  let source = unix.open_fd(p"/dev/null", write: true)?
  defer unix.close_fd(source)
  unix.dup_fd(source, 117)
  defer unix.close_fd(117)
  let report = fp"{root}/report.json"
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let output = run.text $xsht runtime-stats --json $report $script
  assert output == "visible\n", output
}

test test_script_path_is_the_script_as_invoked { |ctx|
  let root = test.temp_dir(ctx, name: "script-path")?.resolve()?
  let script = fp"{root}/probe.xsh"
  script.write("""proc main(...argv: List[Str]) [error, io, process] -> Result[Unit] {
  print process.script_path()?.display()
}
""")
  fp"{root}/alias".symlink(to: p"probe.xsh")

  let plain = run.text ${ctx.xsh_bin} $script
  assert plain == f"{script}\n"

  let separated = run.text ${ctx.xsh_bin} -- $script extra
  assert separated == f"{script}\n"

  let alias = fp"{root}/alias"
  let aliased = run.text ${ctx.xsh_bin} $alias
  assert aliased == f"{alias}\n", "a symlink alias must keep its own name"

  let stdout = fp"{root}/relative.txt"
  let relative = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, "./alias"], cwd: root, stdout:)
  assert process.run(relative)?.exited_with(0)
  assert stdout.read_text()? == "./alias\n", "a relative path must stay relative and unresolved"
}

test test_observers_preserve_the_entry_script_alias { |ctx|
  let root = test.temp_dir(ctx, name: "observed-path")?.resolve()?
  fp"{root}/helper.xsh".write("##! Invocation probe.\n## Reports the original script operand.\nexport proc entry() { process.script_path()?.display() }")
  fp"{root}/probe.xsh".write("use helper\nprint helper.entry()?")
  fp"{root}/alias".symlink(to: p"probe.xsh")
  let report = fp"{root}/report"
  let alias = fp"{root}/alias"
  let ordinary = run.text ${ctx.xsh_bin} $alias
  assert ordinary == f"{alias}\n"
  let measured = run.text "xsht" runtime-stats --json $report $alias
  let profiled = run.text "xsht" profile --quiet --json $report $alias
  let traced = run.text "xsht" trace --trace-file $report $alias
  assert measured == ordinary, measured
  assert profiled == ordinary, profiled
  assert traced == ordinary, traced
}

test test_module_initializer_sees_the_invoking_script { |ctx|
  let root = test.temp_dir(ctx, name: "dynamic-entry-path")?.resolve()?
  fp"{root}/probe.xsh".write("##! Dynamic entry path probe.\n## The operand observed at initialization.\nexport let observed = process.script_path()?.display()")
  fp"{root}/main.xsh".write(r"""type Probe = module { export let observed: Str }
let entry = process.script_path()?
let loaded = module.load(fp"{entry.parent}/probe.xsh")?.require(Probe)?
print $loaded.observed
""")
  let alias = fp"{root}/alias"
  alias.symlink(to: p"main.xsh")
  let report = fp"{root}/report"
  let expected = f"{alias}\n"
  assert (run.text ${ctx.xsh_bin} $alias) == expected
  assert (run.text "xsht" runtime-stats --json $report $alias) == expected
  assert (run.text "xsht" profile --quiet --json $report $alias) == expected
  assert (run.text "xsht" trace --trace-file $report $alias) == expected
}

type ModuleOriginEntry = {lookup: Str}
type ModuleOriginCounts = {hit: Int, hit_checked: Int, miss: Int, rejected: Int, disabled: Int}
type ModuleOriginReceipt = {entry: ModuleOriginEntry, modules: ModuleOriginCounts}

test test_module_path_tracks_physical_defining_file { |ctx|
  let root = test.temp_dir(ctx, name: "module-origin")?.resolve()?
  let lib = fp"{root}/lib"
  lib.mkdir()
  let helper = fp"{lib}/helper.xsh"
  let nested = fp"{lib}/nested.xsh"
  let raw = bytes.concat([lib.bytes(), b"/raw\xff.xsh"]) as Path
  nested.write("""##! Nested source probe.
## Path of the nested defining file.
export pure own() -> Path? { module.path() }
""")
  helper.write("""##! Resource source probe.
use nested
## Path of the defining file.
export pure own() -> Path? { module.path() }
## Path of the nested defining file.
export pure nested_path() -> Path? { nested.own() }
## Read current sibling data.
export proc data() -> Result[Str, Error] {
  let path = module.path() ?? p"/missing-origin"
  fp"{path.parent()}/asset.txt".read_text()
}
""")
  let raw_write = raw.write("""##! Non-UTF-8 file name.
## Origin as native bytes.
export pure own() -> Path? { module.path() }
""")
  let raw_flag: List[Str] = if let Err(failure) = raw_write {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    []
  } else {
    ["raw"]
  }
  fp"{lib}/alias.xsh".symlink(to: p"helper.xsh")
  let asset = fp"{lib}/asset.txt"
  asset.write("first")
  fp"{root}/asset.txt".write("wrong")
  let script = fp"{root}/entry.xsh"
  script.write(r"""use helper
use alias as alias_probe
type Origin = module {
  export pure own() -> Path?
  export pure nested_path() -> Path?
  export proc data() -> Result[Str, Error]
}
type Raw = module { export pure own() -> Path? }
let lib = Path(args[0])
let helper_file = fp"{lib}/helper.xsh"
let nested_file = fp"{lib}/nested.xsh"
let raw_file = bytes.concat([lib.bytes(), b"/raw\xff.xsh"]) as Path
let dynamic = module.load(helper_file)?.require(Origin)?
let alias = module.load(fp"{lib}/alias.xsh")?.require(Origin)?
assert helper.own() == helper_file
assert alias_probe.own() == helper_file
assert dynamic.own() == helper_file
assert alias.own() == helper_file
assert helper.nested_path() == nested_file
assert dynamic.nested_path() == nested_file
if args.len() > 1 {
  let raw = module.load(raw_file)?.require(Raw)?
  assert raw.own() == raw_file
}
assert module.path() == process.script_path()?.resolve()?
print helper.data()?
print dynamic.data()?
print alias.data()?
""")
  let cache = fp"{root}/cache"
  let direct = run.capture --text XSH_MODULE_PATH=$lib XSH_PREPARED_CACHE=off ${ctx.xsh_bin} $script $lib @raw_flag
  let cold = run.capture --text XSH_MODULE_PATH=$lib XSH_PREPARED_CACHE=$cache ${ctx.xsh_bin} $script $lib @raw_flag
  assert direct.status.exited_with(0), direct.stderr
  assert cold.status.exited_with(0), cold.stderr
  assert direct.stdout == "first\nfirst\nfirst\n", direct.stdout
  assert cold.stdout == direct.stdout, cold.stdout
  asset.write("second")
  let receipt = fp"{root}/warm.jsonl"
  let warm = run.capture --text XSH_MODULE_PATH=$lib XSH_PREPARED_CACHE=$cache XSH_PREPARED_CACHE_RECEIPT=$receipt ${ctx.xsh_bin} $script $lib @raw_flag
  assert warm.status.exited_with(0), warm.stderr
  assert warm.stdout == "second\nsecond\nsecond\n", warm.stdout
  let lines = receipt.read_lines()?
  assert lines.len() == 1
  let observed = json.decode(lines[0])?.require(ModuleOriginReceipt)?
  assert observed.entry.lookup == "hit", lines[0]
  let hits = observed.modules.hit + observed.modules.hit_checked
  assert hits == 1, lines[0]
  assert hits + observed.modules.miss + observed.modules.rejected + observed.modules.disabled == 1 + raw_flag.len(), lines[0]

  let relative_output = fp"{root}/relative-origin.txt"
  let relative = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, "./entry.xsh", lib, @raw_flag], cwd: root, env: {XSH_MODULE_PATH: lib, XSH_PREPARED_CACHE: "off"}, stdout: relative_output)
  assert process.run(relative)?.exited_with(0)
  assert relative_output.read_text()? == warm.stdout
}

test test_module_path_is_null_for_non_file_sources { |ctx|
  let root = test.temp_dir(ctx, name: "module-origin-fifo")?.resolve()?
  let fifo = fp"{root}/script"
  fs.mkfifo(fifo, 0o600)
  let source = "assert module.path() == null\nprint \"non-file\"\n"
  let drive = r"""printf %s "$1" > "$2" &
"$0" "$2"
status=$?
wait
exit "$status"
"""
  let output = run.capture --text --timeout=10s sh -c $drive ${ctx.xsh_bin} $source $fifo
  assert output.status.exited_with(0), output.stderr
  assert output.stdout == "non-file\n", output.stdout
}
