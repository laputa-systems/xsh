use performance.consolidation_fixtures as fixtures
use performance.workloads

type Ran = {status: Int, stdout: Str, stderr: Str}

# The checkout that holds the tests: dev/tests/FILE is two levels below it.
proc repository(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  Ok(ctx.file.resolve()?.parent().parent().parent())
}

# Runs the XSH program `program` of the checkout with `args`.
proc execute(ctx: TestContext, program: Path, args: List[Str]) [fs, process, env, error] -> Result[Ran, Error] {
  let module = f"XSH_MODULE_PATH={repository(ctx)?}/dev"
  let attempt = try run.capture --text --timeout=120s env $module $ctx.xsh_bin $program -- @args
  let done = attempt?
  Ok(Ran(status: done.status.shell_code()?, stdout: done.stdout, stderr: done.stderr))
}

# Generates the first shape into a new directory of the test.
proc generated(ctx: TestContext, name: Str) [fs, error] -> Result[Path, Error] {
  let root = fp"{test.temp_dir(ctx, name:)?}/2048"
  fixtures.generate(root, 2048)
  Ok(root)
}

test test_shapes_are_the_frozen_workload_shapes { |_|
  assert fixtures.PACKAGE_ROW_SHAPES == workloads.PACKAGE_ROW_SHAPES
  assert fixtures.DEMANDING_PACKAGE_ROW_SHAPES == workloads.DEMANDING_PACKAGE_ROW_SHAPES
}

test test_the_committed_workload_prints_the_generated_oracle { |ctx|
  let root = generated(ctx, "oracle")?
  let program = fp"{repository(ctx)?}/bench/consolidation/xsh/json.xsh"
  let ran = execute(ctx, program, [root.display()])?
  assert ran.status == 0 and ran.stderr == "", ran.stderr
  assert bytes.from_text(ran.stdout) == fp"{root}/expected/json".read_bytes()?
}

test test_manifest_covers_every_entry_and_generation_is_byte_stable { |ctx|
  let first = generated(ctx, "first")?
  let second = generated(ctx, "second")?
  let manifest = fp"{first}/manifest.json".read_bytes()?
  assert manifest == fp"{second}/manifest.json".read_bytes()?
  assert manifest.slice(manifest.len() - 1, length: 1) == b"\n"
  let recorded = json.decode(manifest as Str)?
  # The manifest lists every entry but itself.
  let tree = fixtures.snapshot(first)?
  assert "manifest.json" in tree.keys()
  var entries: fixtures.Snapshot = {}
  for {key, value} in tree {
    entries[key] = value unless key == "manifest.json"
  }

  assert json.encode(recorded)? == json.encode(entries)?
  assert fixtures.snapshot(first)? == fixtures.snapshot(second)?
  assert fs.stat(first)?.mode % 0o1000 == 0o755
  assert fs.stat(fp"{first}/index.json")?.mode % 0o1000 == 0o644
}

test test_unfrozen_shapes_and_existing_destinations_are_refused { |ctx|
  let base = test.temp_dir(ctx, name: "refused")?
  match fixtures.generate(fp"{base}/odd", 100) {
    Ok(_) => assert false, "an unfrozen shape must be refused"
    Err(failure) => assert "frozen shapes" in failure.message, failure.message
  }

  assert ! fp"{base}/odd".exists()?
  fp"{base}/present".mkdir()
  match fixtures.generate(fp"{base}/present", 2048) {
    Ok(_) => assert false, "an existing destination must be refused"
    Err(failure) => assert "File exists" in failure.message, failure.message
  }
}

test test_command_writes_the_first_shape_and_refuses_bad_command_lines { |ctx|
  let entry = fp"{repository(ctx)?}/dev/performance/consolidation-fixtures.xsh"
  let base = test.temp_dir(ctx, name: "command")?
  let ran = execute(ctx, entry, [f"{base}/2048"])?
  assert ran.status == 0 and ran.stdout == "" and ran.stderr == "", ran.stderr
  assert fixtures.snapshot(fp"{base}/2048")? == fixtures.snapshot(generated(ctx, "reference")?)?
  let again = execute(ctx, entry, [f"{base}/2048"])?
  assert again.status == 1 and again.stdout == ""
  assert again.stderr.starts_with("consolidation-fixtures.xsh: "), again.stderr
  let usage = "usage: consolidation-fixtures.xsh [-h] destination\n"
  let none = execute(ctx, entry, [])?
  assert none.status == 2 and none.stderr == usage + "consolidation-fixtures.xsh: error: the following arguments are required: destination\n"
  let extra = execute(ctx, entry, ["one", "two"])?
  assert extra.status == 2 and extra.stderr == usage + "consolidation-fixtures.xsh: error: unrecognized arguments: two\n"
  let help = execute(ctx, entry, ["--help"])?
  assert help.status == 0 and help.stdout.starts_with(usage) and help.stderr == ""
}
