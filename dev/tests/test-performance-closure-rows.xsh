use performance.closure_fixture as fixture
use performance.closure_rows as rows
use performance.measure

const ENTRY = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.whole.xshprep"
const OTHER_ENTRY = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc.whole.xshprep"
const STAMP = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.xshexe"
# What the Python fixture (random.Random(47)) produced for the default
# specification: the SHA-256 of every generated file as `name\ntext` in name
# order, and of each expected stdout.
const PYTHON_TREE = "c2b0a49b152d04012994d10612cd1e96dac526a7a0eaacebe13672f95fed817f"
const PYTHON_STATIC = {
  none: "1475dc267eeec6b05fee79f42a5b2ba34eacc266fc1c738ac9731043054b14fc",
  value: "845c61383b4c79b5b43175fda2557d0a1b10fb236d14e1d8e85f7bfee5e982b3",
}
const PYTHON_DYNAMIC = {
  none: "b98f02478687f4b4e601c58856924e5a734186c798b98fa1a828b62593f75b92",
  value: "bcc980b0449ddf1b08fbc0f3ed71e804fce810afaa9764b0c66e469d0f0956a1",
}

type Line = {command: Str, input: Int, result: Int, revision: Int}

type PluginLine = {plugin: Str, result: Int, revision: Int}

type Aggregate = {plugins: Int, static_revision: Int, total: Int}

pure identity(inode: Int, size = 100, mtime = 1) -> measure.Entry {
  measure.Entry(size:, inode:, mtime_ns: mtime)
}

pure snap(names: List[Str], found: List[measure.Entry]) -> rows.Snapshot {
  let entries: rows.Snapshot = {[names[index]]: found[index] for index in range(names.len())}
  entries
}

pure failure(outcome: Result[Str, Error]) -> Str {
  if let Err(error) = outcome {
    error.message
  } else {
    ""
  }
}

pure unit_failure(outcome: Result[Unit, Error]) -> Str {
  if let Err(error) = outcome {
    error.message
  } else {
    ""
  }
}

pure state(
  row: Str,
  before: rows.Snapshot,
  after: rows.Snapshot,
  default_after: rows.Snapshot = {},
) -> Result[Str, Error] {
  rows.effective_state(row, rows.observed_state(row, before, after, {}, default_after)?, null)
}

pure receipt(policy: Str, lookup: Str, store: Str, counts: Map[Int]) -> Map[Any] {
  var modules = {
    name: counts.get(name) ?? 0
    for name in [
      "disabled",
      "hit",
      "hit_checked",
      "miss",
      "rejected",
      "none",
      "stored",
      "store_failed",
      "store_declined",
    ]
  }
  {receipt: "xsh-prepared-cache", version: 1, pid: 7, policy, entry: {lookup, store}, modules}
}

proc tree_text(root: Path) -> Result[Str, Error] {
  let names = [child.name for child in fs.children(root)?] |> sort
  var text = ""
  for name in names {
    text += name + "\n" + fp"{root}/{name}".read_text()?
  }

  Ok(text)
}

test test_closure_shape_matches_the_specification {
  let graph = fixture.closure(fixture.spec()?)?
  assert [graph.leaves.len(), graph.intermediates.len(), graph.commands.len(), graph.plugins.len()] == [8, 16, 16, 64]
  let leaves = [node.name for node in graph.leaves]
  let intermediates = [node.name for node in graph.intermediates]
  let commands = [node.name for node in graph.commands]
  for node in graph.intermediates {
    assert node.imports.len() == 2 and node.imports[0] != node.imports[1]
    assert node.imports[0] in leaves and node.imports[1] in leaves
  }

  for node in graph.commands {
    assert node.imports.len() == 2 and node.imports[0] != node.imports[1]
    assert node.imports[0] in intermediates and node.imports[1] in intermediates
  }

  assert set.from([node.imports[0] for node in graph.plugins]) == set.from(commands)
  assert set.from(
    [
      name
      for node in graph.intermediates
      for name in node.imports
    ],
  ) == set.from(leaves)
}

test test_frozen_draws_keep_the_python_generator_ranges {
  let graph = fixture.closure(fixture.spec()?)?
  for node in graph.leaves + graph.intermediates + graph.commands + graph.plugins {
    assert node.salt >= 1 and node.salt < 997
    let helpers = if node.name.starts_with("plugin_") { fixture.PLUGIN_HELPERS } else { fixture.HELPERS }
    assert node.steps.len() == helpers
    for step in node.steps {
      assert step.multiplier >= 3 and step.multiplier < 997
      assert step.offset >= 1 and step.offset < 9973
    }
  }

  assert fixture.spec(helpers: 0) is Err(_)
  assert fixture.spec(helpers: 25) is Err(_)
  assert fixture.spec(command: 16) is Err(_)
  assert fixture.spec(argument: fixture.MODULUS) is Err(_)
  let smaller = fixture.closure(fixture.spec(helpers: 3)?)?
  assert smaller.leaves[0].steps == graph.leaves[0].steps[..3]
}

test test_generation_matches_the_python_fixture { |ctx|
  let first = fp"{ctx.temp_root}/first"
  let second = fp"{ctx.temp_root}/second"
  fixture.generate(first, fixture.spec()?)
  fixture.generate(second, fixture.spec()?)
  let names = [child.name for child in fs.children(first)?]
  assert names.len() == 8 + 16 + 16 + 64 + 2
  let text = tree_text(first)?
  assert text == tree_text(second)?
  assert hash.sha256(bytes.from_text(text)).hex() == PYTHON_TREE
  for edit in ["none", "value"] {
    assert hash.sha256(fixture.static_expected(fixture.spec()?, edit:)?).hex() == PYTHON_STATIC[edit]
    assert hash.sha256(fixture.dynamic_expected(fixture.spec()?, edit:)?).hex() == PYTHON_DYNAMIC[edit]
  }
}

test test_value_edit_changes_every_variant_and_a_comment_edit_changes_none { |ctx|
  let given = fixture.spec()?
  assert fixture.static_expected(given, edit: "value")? != fixture.static_expected(given)?
  assert fixture.static_expected(given, edit: "comment")? == fixture.static_expected(given)?
  assert fixture.dynamic_expected(given, edit: "value")? != fixture.dynamic_expected(given)?
  assert fixture.dynamic_expected(given, edit: "comment")? == fixture.dynamic_expected(given)?
  let root = ctx.temp_root
  fixture.generate(root, given)
  let leaf = fp"{root}/{fixture.edited_leaf(given)?}.xsh"
  let original = leaf.read_bytes()?
  fixture.apply_edit(root, given, "comment")
  assert leaf.read_bytes()? != original
  fixture.apply_edit(root, given, "none")
  assert leaf.read_bytes()? == original
  assert try { fixture.apply_edit(root, given, "other")? } is Err(_)
}

test test_edited_leaf_is_in_the_selected_command_closure {
  let given = fixture.spec()?
  let graph = fixture.closure(given)?
  let reachable: List[Str] = collect {
    for middle in fixture.find(graph, fixture.command_name(given))?.imports {
      yield @fixture.find(graph, middle)?.imports
    }
  }

  assert fixture.edited_leaf(given)? in reachable
}

test test_static_record_is_one_exact_json_line {
  let output = fixture.static_expected(fixture.spec()?)?.utf8()?
  assert output.ends_with("\n") and output.lines().len() == 1
  let record = json.decode(output)?.require(Line)?
  assert record.revision == 4
  assert output == "{\"command\":\"cmd_05\",\"input\":12345,\"result\":588877,\"revision\":4}\n"
}

test test_dynamic_records_cover_every_plugin_and_the_aggregate {
  let lines = fixture.dynamic_expected(fixture.spec()?)?.utf8()?.lines()
  assert lines.len() == 65
  let plugins = [json.decode(text)?.require(PluginLine)? for text in lines[..64]]
  assert [record.plugin for record in plugins] == [f"plugin_{index:02}" for index in range(64)]
  let aggregate = json.decode(lines[64])?.require(Aggregate)?
  assert aggregate.plugins == 64
  assert aggregate.total == ([record.result for record in plugins] |> sum) % fixture.MODULUS
}

test test_exact_output_passes {
  let expected = fixture.dynamic_expected(fixture.spec()?)?
  rows.check_output("dynamic", 0, expected, b"", expected)
}

test test_wrong_record_is_rejected {
  let expected = fixture.static_expected(fixture.spec()?)?
  let record = json.decode(expected as Str)?.require(Line)?
  let wrong = bytes.from_text(
    json.encode(Line(command: record.command, input: record.input, result: record.result + 1, revision: record.revision))? + "\n",
  )
  assert "record 0 differs" in unit_failure(try { rows.check_output("static", 0, wrong, b"", expected) })
}

test test_missing_plugin_record_is_rejected {
  let expected = fixture.dynamic_expected(fixture.spec()?)?
  let lines = expected.utf8()?.lines()
  let without_plugin = bytes.from_text([line + "\n" for line in lines[..17] + lines[18..]].join(""))
  assert "record 17 differs" in unit_failure(try { rows.check_output("dynamic", 0, without_plugin, b"", expected) })
  let short = bytes.from_text([line + "\n" for line in lines[..64]].join(""))
  assert "1 records missing" in unit_failure(try { rows.check_output("dynamic", 0, short, b"", expected) })
}

test test_status_and_stderr_are_part_of_the_oracle {
  let expected = fixture.static_expected(fixture.spec()?)?
  assert "exit 3" in unit_failure(try { rows.check_output("static", 3, expected, b"", expected) })
  assert "stderr" in unit_failure(try { rows.check_output("static", 0, expected, b"warning\n", expected) })
}

test test_each_row_accepts_its_own_observation {
  let primed = snap([ENTRY, STAMP], [identity(1), identity(2)])
  assert state("off", {}, {})? == "disabled"
  assert state("miss", {}, primed)? == "stored"
  assert state("hit", primed, primed)? == "reused"
  assert state("edited", snap([ENTRY], [identity(1)]), snap([ENTRY, OTHER_ENTRY], [identity(1), identity(3)]))? == "stored"
}

test test_hit_row_that_missed_is_rejected {
  let primed = snap([ENTRY], [identity(1)])
  assert "expected reused but the cache directory shows stored" in failure(
    state("hit", primed, snap([ENTRY], [identity(4)])),
  )
  assert "expected reused" in failure(state("hit", primed, snap([ENTRY], [identity(1, mtime: 2)])))
}

test test_miss_row_that_hit_is_rejected {
  let primed = snap([ENTRY], [identity(1)])
  assert "expected stored but the cache directory shows reused" in failure(state("miss", primed, primed))
  assert "not empty" in unit_failure(rows.check_preconditions("miss", primed))
}

test test_cache_row_without_a_store_is_rejected {
  assert "shows unstored" in failure(state("miss", {}, snap([STAMP], [identity(2)])))
}

test test_off_row_that_wrote_the_default_location_is_rejected {
  assert "default cache location" in failure(state("off", {}, {}, default_after: snap(["xsh"], [identity(5)])))
}

test test_disappearing_entries_and_leftovers_are_rejected {
  let replaced = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd.whole.xshprep"
  assert "disappeared" in failure(state("edited", snap([ENTRY], [identity(1)]), snap([replaced], [identity(2)])))
  let leftover = snap([ENTRY, f".{ENTRY}.1.2.tmp"], [identity(1), identity(2)])
  assert "temporary" in failure(state("miss", {}, leftover))
}

test test_hit_row_needs_a_primed_entry {
  assert "no primed" in unit_failure(rows.check_preconditions("hit", snap([STAMP], [identity(2)])))
}

test test_receipt_must_agree_with_the_directory {
  assert "receipt stored contradicts" in failure(rows.effective_state("hit", "reused", "stored"))
  assert rows.effective_state("hit", "reused", "reused")? == "reused"
}

test test_receipt_states_follow_the_runtime_outcomes {
  assert rows.receipt_state("off", receipt("off", "disabled", "none", {disabled: 3, none: 3}))? == "disabled"
  assert rows.receipt_state("miss", receipt("directory", "miss", "stored", {}))? == "stored"
  assert rows.receipt_state("hit", receipt("directory", "hit", "none", {hit: 2, hit_checked: 1, none: 3}))? == "reused"
  assert rows.receipt_state("edited", receipt("directory", "hit", "none", {miss: 1, stored: 1, hit: 2, none: 2}))? == "stored"
  assert rows.receipt_state("hit", receipt("directory", "hit", "none", {miss: 1, store_declined: 1}))? == "unstored"
  assert rows.receipt_state("miss", receipt("directory", "miss", "store_declined", {}))? == "unstored"
  assert "policy off, expected directory" in failure(rows.receipt_state("hit", receipt("off", "disabled", "none", {})))
  assert "rejected prepared entry" in failure(
    rows.receipt_state("edited", receipt("directory", "rejected", "stored", {})),
  )
  assert "rejected prepared entry" in failure(
    rows.receipt_state("hit", receipt("directory", "hit", "none", {rejected: 1, stored: 1})),
  )
  assert "failed store" in failure(rows.receipt_state("miss", receipt("directory", "miss", "store_failed", {})))
  let reused = rows.receipt_state("miss", receipt("directory", "hit", "none", {}))?
  assert "receipt reused contradicts the cache directory (stored)" in failure(
    rows.effective_state("miss", "stored", reused),
  )
  assert "unknown runtime receipt" in failure(rows.receipt_state("miss", {receipt: "other", version: 1}))
}

test test_selected_cli_receipts_require_each_preparation_to_match_the_row {
  let wrong = json.decode(r"""{"receipt":"xsh-prepared-cache","version":1,"policy":"directory","entry":{"lookup":"hit","store":"none"},"modules":{"disabled":0,"hit":0,"hit_checked":0,"miss":0,"rejected":0,"none":0,"stored":0,"store_failed":0,"store_declined":0},"preparations":[{"kind":"interface","lookup":"miss","store":"stored"},{"kind":"command","lookup":"hit","store":"none"}]}""")?.require(Map[Any])?
  assert "not every entry preparation agrees" in failure(rows.receipt_state("hit", wrong))
  let warm = json.decode(r"""{"receipt":"xsh-prepared-cache","version":1,"policy":"directory","entry":{"lookup":"hit","store":"none"},"modules":{"disabled":0,"hit":0,"hit_checked":0,"miss":0,"rejected":0,"none":0,"stored":0,"store_failed":0,"store_declined":0},"preparations":[{"kind":"interface","lookup":"hit","store":"none"},{"kind":"command","lookup":"hit","store":"none"}]}""")?.require(Map[Any])?
  assert rows.receipt_state("hit", warm)? == "reused"
}

test test_receipt_file_is_one_line_or_absent { |ctx|
  let file = fp"{ctx.temp_root}/receipt.jsonl"
  assert rows.read_receipt(file)? == null
  file.write("{\"version\": 1}\n")
  assert json.encode(rows.read_receipt(file)?)? == "{\"version\":1}"
  file.write("{}\n{}\n")
  let outcome = try { rows.read_receipt(file)? }
  let message = if let Err(error) = outcome { error.message } else { "" }
  assert "found 2" in message
}

test test_snapshot_reads_identity_from_the_directory { |ctx|
  let entry = fp"{ctx.temp_root}/{ENTRY}"
  entry.write("xxxxxxx")
  let observed = rows.snapshot(ctx.temp_root)?
  assert observed[ENTRY].size == 7
  assert observed[ENTRY].inode == fs.stat(entry)?.ino
  assert rows.snapshot(fp"{ctx.temp_root}/absent")?.is_empty()
  assert rows.snapshot(null)?.is_empty()
  assert rows.directory_bytes(ctx.temp_root)? == 7
}

test test_rows_apply_their_policy_whatever_the_caller_inherits { |ctx|
  let default_root = p"/scratch/default-cache"
  let off = rows.environment(null, default_root)?
  let off_overlay: Map[Str] = {XDG_CACHE_HOME: "/scratch/default-cache", XSH_PREPARED_CACHE: "off"}
  assert off.overlay == off_overlay
  assert off.unset == ["XSH_MODULE_PATH"]
  let cached = rows.environment(p"/scratch/cache", default_root)?
  let cached_overlay: Map[Str] = {XDG_CACHE_HOME: "/scratch/default-cache", XSH_PREPARED_CACHE: "/scratch/cache"}
  assert cached.overlay == cached_overlay
  assert cached.unset == ["XSH_MODULE_PATH"]
  assert rows.environment(p"relative", default_root) is Err(_)
  let probe = ["sh", "-c", r"""echo ${XSH_PREPARED_CACHE-unset} ${XSH_MODULE_PATH-unset} $XDG_CACHE_HOME"""]
  for inherited in [
    {XSH_MODULE_PATH: "/elsewhere"},
    {XSH_MODULE_PATH: "/elsewhere", XSH_PREPARED_CACHE: "/tmp/inherited-cache"},
  ] {
    let launched = env (inherited) {
      measure.launch(probe, ctx.temp_root, cached.overlay, cached.unset, 10s, ctx.temp_root)?
    }?
    assert launched.stdout == b"/scratch/cache unset /scratch/default-cache\n"
  }
}

test test_arm_parses_path_at_revision { |ctx|
  let program = fp"{ctx.temp_root}/x@y"
  program.write("")
  let parsed = rows.arm(f"{program}@r1", "baseline")?
  assert parsed.name == "baseline" and parsed.revision == "r1" and parsed.xsh == program.resolve()?
  assert rows.arm("no-revision", "baseline") is Err(_)
  assert rows.arm(f"{program}@", "baseline") is Err(_)
  assert rows.arm("@r1", "baseline") is Err(_)
}

test test_candidate_and_baseline_order_is_interleaved_and_balanced {
  let placements = rows.schedule(4, rows.VARIANTS, rows.ROWS, ["baseline", "candidate"])
  assert rows.balanced(placements, ["baseline", "candidate"])
  assert placements.len() == 4 * rows.VARIANTS.len() * rows.ROWS.len() * 2
  for half in range(placements.len() / 2) {
    let index = half * 2
    assert placements[index].pair == placements[index + 1].pair
    assert placements[index].arm != placements[index + 1].arm
    assert placements[index].order == 0 and placements[index + 1].order == 1
  }

  let unbalanced = [
    placement
    for placement in placements
    if ! (placement.order == 0 and placement.arm == "candidate" and placement.pair.ends_with("-0"))
  ]
  assert ! rows.balanced(unbalanced, ["baseline", "candidate"])
  let single = rows.schedule(3, ["static"], ["off", "hit"], ["baseline"])
  assert [placement.pair for placement in single] == [
    "static-off-0",
    "static-hit-0",
    "static-hit-1",
    "static-off-1",
    "static-off-2",
    "static-hit-2",
  ]
}

test test_changed_executable_fails_the_window { |ctx|
  let program = fp"{ctx.temp_root}/xsh"
  program.write("one")
  let arms = [rows.Arm(name: "baseline", xsh: program, revision: "r1")]
  let digests: Map[Str] = {baseline: measure.sha256_file(program)?}
  rows.verify_digests(arms, digests)
  program.write("two")
  assert "changed" in unit_failure(try { rows.verify_digests(arms, digests) })
}

test test_every_row_passes_on_a_small_closure { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the rows read /proc/loadavg"); return }
  # A one-helper closure keeps this end-to-end run short; the oracle and the
  # cache evidence are checked exactly as at the default size.
  let repository = ctx.file.resolve()?.parent().parent().parent()
  let output = fp"{ctx.temp_root}/closure.json"
  let program = ctx.xsh_bin
  let argv = [
    "dev/performance/closure_rows.xsh",
    "--baseline",
    f"{program}@test",
    "--profile",
    "debug",
    "--target",
    "test",
    "--repeats",
    "1",
    "--variant",
    "static",
    "--helpers",
    "1",
    "--json",
    f"{output}",
  ]
  let done = cd (repository) { run.capture --text $program @argv }?
  assert done.status.shell_code()? == 0, done.stdout + done.stderr
  for row in rows.ROWS {
    assert f"baseline/static/{row}: {rows.expected_state(row)} (receipts 1/1)" in done.stdout, done.stdout
  }

  let result = json.read(output)?.require(Map[Any])?
  let samples = (result.get("samples") ?? null).require(List[Map[Any]])?
  assert samples.len() == 5
  let usage = cd (repository) {
    run.capture --text $program dev/performance/closure_rows.xsh --baseline "x@y" --profile p --target t --row other
  }?
  assert usage.status.shell_code()? == 2 and "invalid choice: 'other'" in usage.stderr, usage.stderr
}
