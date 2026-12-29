# The `xsht trace` command line: where the script's output and the trace go,
# and which options the subcommand takes.

test test_trace_runs_the_script_and_summarizes_on_stderr {
  let traced = run.capture --text "xsht" trace tests/fixtures/runtime/cli-simple.xsh
  assert traced.status.exited_with(0), traced.stderr
  assert traced.stdout == "hello\n"
  assert "trace summary" in traced.stderr, traced.stderr
}

test test_trace_passes_script_arguments_without_a_separator {
  let traced = run.capture --text "xsht" trace tests/fixtures/runtime/cli-args.xsh one two
  assert traced.status.exited_with(0), traced.stderr
  assert traced.stdout == "one\ntwo\n"
  assert "trace summary" in traced.stderr, traced.stderr
}

test test_xsht_rejects_unknown_commands_and_trace_options_without_the_subcommand {
  for command in ["stale", "--syscalls"] {
    let output = run.capture --text "xsht" $command tests/fixtures/runtime/cli-simple.xsh
    assert output.status.exited_with(2), output.stderr
    assert f"unknown command '{command}'" in output.stderr, output.stderr
  }
}

test test_trace_rejects_a_zero_top_syscalls_count {
  let output = run.capture --text "xsht" trace --syscalls --trace-top-syscalls 0 \
    tests/fixtures/runtime/cli-simple.xsh
  assert output.status.exited_with(2), output.stderr
  assert "`--trace-top-syscalls` must be a positive integer" in output.stderr, output.stderr
}

test test_trace_rejects_syscalls_outside_linux {
  guard system.uname()?.sysname != "Linux" else {
    test.skip("syscall tracing is supported on Linux")
    return
  }
  let output = run.capture --text "xsht" trace --syscalls tests/fixtures/runtime/cli-simple.xsh
  assert output.status.exited_with(2), output.stderr
  assert "`--syscalls` is only supported on Linux" in output.stderr, output.stderr
}

test test_raw_trace_preserves_argv_boundaries {
  let traced = run.capture --text "xsht" trace --raw tests/fixtures/runtime/run-trace-argv.xsh
  assert traced.status.exited_with(0), traced.stderr
  for fragment in ["kind=run.start", "b\"hello world\"", "b\"line\\nfeed\"", "b\"-dash\""] {
    assert fragment in traced.stderr, traced.stderr
  }
}

test test_trace_jsonl_is_on_stderr {
  let traced = run.capture --text "xsht" trace --trace-format jsonl tests/fixtures/runtime/cli-simple.xsh
  assert traced.status.exited_with(0), traced.stderr
  assert traced.stdout == "hello\n"
  let summaries = traced.stderr.lines() |> where { |line| "\"trace.summary\"" in line } |> count()
  assert summaries > 0, traced.stderr
  for field in ["\"function_calls\":", "\"hot_commands\":", "\"script_duration_us\":"] {
    assert field in traced.stderr, traced.stderr
  }
}

type HotCommand = {kind: Str, total_us: Int}
type HotCommandSummary = {hot_commands: List[HotCommand]}

test test_trace_jsonl_reports_hot_command_totals_in_microseconds {
  let traced = run.capture --text "xsht" trace --trace-format jsonl tests/fixtures/runtime/run-trace-argv.xsh
  assert traced.status.exited_with(0), traced.stderr
  let commands = json.decode(traced.stderr)?.require(HotCommandSummary)?.hot_commands
  let runs = commands |> where { |entry| entry.kind == "run" } |> collect()
  assert runs.len() == 1 and runs[0].total_us >= 0, traced.stderr
}

test test_trace_file_keeps_runtime_stderr_separate { |ctx|
  let root = test.temp_dir(ctx, name: "trace-file")?
  let file = fp"{root}/trace.txt"
  let traced = run.capture --text "xsht" trace --trace-file $file tests/fixtures/runtime/cli-simple.xsh
  assert traced.status.exited_with(0), traced.stderr
  assert traced.stdout == "hello\n"
  assert traced.stderr == ""
  let trace = file.read_text()?
  for fragment in ["trace summary", "script duration", "hot commands (top 10 by total µs)", "┌"] {
    assert fragment in trace, trace
  }

  assert "kind=script.enter" not in trace, trace
}

test test_trace_keeps_par_map_items_running_in_parallel { |ctx|
  let fixture = "tests/fixtures/runtime/par-map-rendezvous.xsh"
  let plain = run.capture --text "xsh" $fixture
  assert plain.status.exited_with(0), plain.stderr
  assert plain.stdout == "met 0 1\n", plain.stdout

  let root = test.temp_dir(ctx, name: "par-map-trace")?
  let file = fp"{root}/trace.jsonl"
  let traced = run.capture --text "xsht" trace --raw --trace-format jsonl --trace-file $file $fixture
  assert traced.status.exited_with(0), traced.stderr
  assert traced.stdout == "met 0 1\n", traced.stdout
  let trace = file.read_text()?
  for item in [0, 1] {
    assert f"\"item_index\":{item},\"stage\":\"par-map\"" in trace, trace
  }
  assert "\"parallel.job.start\"" in trace, trace
}

test test_trace_limit_keeps_the_first_events_and_reports_the_rest_as_dropped { |ctx|
  let fixture = "tests/fixtures/runtime/trace-many-calls.xsh"
  let root = test.temp_dir(ctx, name: "trace-limit")?
  let file = fp"{root}/trace.jsonl"
  let traced = run.capture --text "xsht" trace --trace-limit 50 --raw --trace-format jsonl --trace-file $file $fixture
  assert traced.status.exited_with(0), traced.stderr
  assert traced.stdout == "2001000\n", traced.stdout
  assert "trace incomplete: kept the first 50 events and dropped" in traced.stderr, traced.stderr
  let lines = file.read_lines()?
  assert lines.len() == 51, f"{lines.len()}"
  assert "\"type\":\"trace.incomplete\",\"limit\":50,\"stored_event_count\":50" in lines[50], lines[50]

  let complete = run.capture --text "xsht" trace --trace-format jsonl $fixture
  assert complete.status.exited_with(0), complete.stderr
  assert "trace.incomplete" not in complete.stderr, complete.stderr
}

test test_trace_rejects_a_zero_trace_limit {
  let output = run.capture --text "xsht" trace --trace-limit 0 tests/fixtures/runtime/cli-simple.xsh
  assert output.status.exited_with(2), output.stderr
  assert "`--trace-limit` must be a positive integer" in output.stderr, output.stderr
}

type ProfileRow = {kind: Str, name: Str, count: Int, total_us: Int, self_us: Int, outer_total_us: Int}
type ProfileSummary = {function_calls: List[ProfileRow]}

test test_trace_function_self_time_and_recursion {
  let traced = run.capture --text "xsht" trace --trace-format jsonl tests/fixtures/runtime/trace-profile.xsh
  assert traced.status.exited_with(0), traced.stderr
  let rows = json.decode(traced.stderr)?.require(ProfileSummary)?.function_calls
  let root = (rows |> where { |row| row.name == "root" } |> collect())[0]
  let recurse = (rows |> where { |row| row.name == "recurse" } |> collect())[0]
  let leaf = (rows |> where { |row| row.name == "leaf" } |> collect())[0]
  assert root.kind == "proc" and recurse.kind == "pure" and leaf.kind == "pure", traced.stderr
  assert recurse.count == 5 and leaf.count == 5, traced.stderr
  assert root.total_us == root.outer_total_us, traced.stderr
  assert recurse.total_us > recurse.outer_total_us, traced.stderr
  assert leaf.self_us == leaf.total_us, traced.stderr
  assert root.self_us + recurse.self_us + leaf.self_us == root.total_us, traced.stderr
  assert recurse.self_us + leaf.self_us == recurse.outer_total_us, traced.stderr
  assert rows[0].self_us >= rows[1].self_us and rows[1].self_us >= rows[2].self_us, traced.stderr
}

test test_trace_flamegraph_includes_function_self_frames {
  let traced = run.capture --text "xsht" trace --trace-format flamegraph tests/fixtures/runtime/trace-profile.xsh
  assert traced.status.exited_with(0), traced.stderr
  assert "script;proc:root " in traced.stderr, traced.stderr
  assert "script;proc:root;pure:recurse " in traced.stderr, traced.stderr
  assert "pure:recurse;pure:recurse" in traced.stderr, traced.stderr
  assert "pure:leaf " in traced.stderr, traced.stderr
  var total = 0
  var script_self = 0
  var root_inclusive = 0
  var root_self = 0
  var root_children = 0
  for line in traced.stderr.lines() {
    let parts = line.split(" ")
    assert parts.len() == 2, line
    let value = parts[1] as Int
    let stack = parts[0]
    assert stack == "script" or stack.starts_with("script;proc:root"), line
    total += value
    if stack == "script" { script_self += value }
    if stack.starts_with("script;proc:root") { root_inclusive += value }
    if stack == "script;proc:root" { root_self += value }
    if stack.starts_with("script;proc:root;") { root_children += value }
  }
  assert script_self > 0 and root_self > 0 and root_children > 0, traced.stderr
  assert root_inclusive == root_self + root_children, traced.stderr
  let script_inclusive = script_self + root_inclusive
  assert total == script_inclusive, traced.stderr
}

type InitializerProfileSite = {kind: Str, name: Str, calls: Int}
type InitializerProfileEdge = {caller: Int, callee: Int, calls: Int}
type InitializerProfile = {complete: Bool, sites: List[InitializerProfileSite], edges: List[InitializerProfileEdge]}
type InitializerTraceEvent = {kind: Str, name: Str?, event_id: Int, parent_event_id: Int?}

test test_dynamic_module_initializer_observation_keeps_parent_and_reuses_cache { |ctx|
  let root = test.temp_dir(ctx, name: "module-init-observation")?
  let report = fp"{root}/profile.json"
  let trace = fp"{root}/trace.jsonl"
  let fixture = "tests/fixtures/runtime/observed-module-main.xsh"
  let profiled = run.capture --text "xsht" profile --json $report $fixture
  assert profiled.status.exited_with(0), profiled.stderr
  let data = json.read(report)?.require(InitializerProfile)?
  assert data.complete
  var init = -1
  var calculate = -1
  for index in range(data.sites.len()) {
    let site = data.sites[index]
    if site.kind == "module-init" { init = index; assert site.calls == 1 }
    if site.kind == "pure" and site.name == "calculate" { calculate = index; assert site.calls == 1 }
  }
  assert init >= 0 and calculate >= 0
  assert (data.edges |> where { |edge| edge.caller == init and edge.callee == calculate and edge.calls == 1 } |> count()) == 1

  let traced = run.capture --text "xsht" trace --raw --trace-format jsonl --trace-file $trace $fixture
  assert traced.status.exited_with(0), traced.stderr
  var module_call = 0
  var calculate_count = 0
  for line in trace.read_lines()? {
    let event = json.decode(line)?.require(InitializerTraceEvent)?
    if event.kind == "module.call" and event.name == "module.load" and module_call == 0 { module_call = event.event_id }
    if event.kind == "pure.enter" and event.name == "calculate" {
      calculate_count += 1
      assert event.parent_event_id == module_call, line
    }
  }
  assert module_call > 0 and calculate_count == 1
}

test test_dynamic_module_initializer_observation_survives_failure_and_reload { |ctx|
  let root = test.temp_dir(ctx, name: "module-init-reload")?.resolve()?
  let plugin = fp"{root}/plugin.xsh"
  let script = fp"{root}/main.xsh"
  let profile = fp"{root}/profile.json"
  let trace = fp"{root}/trace.jsonl"
  plugin.write("##! Failing initializer.\npure calculate() -> Int { 1 / 0 }\n## Computed export.\nexport let value = calculate()\n")
  script.write(r"""let file = Path(args[0])
let _ = module.load(file)
let source = "##! Working initializer.\npure calculate() -> Int { 42 }\n## Computed export.\nexport let value = calculate()\n"
file.write(source)
let _ = module.load(file)?
let _ = module.load(file)?
file.write(source + "# reloaded\n")
let _ = module.load(file)?
""")
  let initial = plugin.read_text()?
  let profiled = run.capture --text "xsht" profile --json $profile $script -- $plugin
  assert profiled.status.exited_with(0), profiled.stderr
  let data = json.read(profile)?.require(InitializerProfile)?
  assert data.complete
  assert (data.sites |> where { |site| site.kind == "module-init" } |> map .calls |> sum()) == 3
  assert (data.sites |> where { |site| site.kind == "pure" and site.name == "calculate" } |> map .calls |> sum()) == 3
  plugin.write(initial)
  let traced = run.capture --text "xsht" trace --raw --trace-format jsonl --trace-file $trace $script -- $plugin
  assert traced.status.exited_with(0), traced.stderr
  var calls = 0
  var module_call = 0
  for line in trace.read_lines()? {
    let event = json.decode(line)?.require(InitializerTraceEvent)?
    if event.kind == "module.call" and event.name == "module.load" { module_call = event.event_id }
    if event.kind == "pure.enter" and event.name == "calculate" {
      calls += 1
      assert event.parent_event_id == module_call, line
    }
  }
  assert calls == 3
}

test test_dynamic_module_initializer_obeys_trace_limit { |ctx|
  let root = test.temp_dir(ctx, name: "module-init-trace-limit")?
  let trace = fp"{root}/trace.jsonl"
  let traced = run.capture --text "xsht" trace --trace-limit 3 --raw --trace-format jsonl --trace-file $trace tests/fixtures/runtime/observed-module-main.xsh
  assert traced.status.exited_with(0), traced.stderr
  let lines = trace.read_lines()?
  assert lines.len() == 4, f"{lines.len()}"
  assert "\"name\":\"calculate\"" in lines[2], lines[2]
  assert "\"type\":\"trace.incomplete\",\"limit\":3,\"stored_event_count\":3" in lines[3], lines[3]
}

type IndexedRouteTraceSpan = {
  file: Str,
  start_line: Int,
  start_column: Int,
  start_offset: Int,
  end_line: Int,
  end_column: Int,
  end_offset: Int,
}

type IndexedRouteTraceEvent = {
  kind: Str,
  name: Str?,
  api_id: Str?,
  event_id: Int,
  parent_event_id: Int?,
  depth: Int,
  source_span: IndexedRouteTraceSpan?,
  definition_span: IndexedRouteTraceSpan?,
  payload: Any,
  start_time_us: Int,
  duration_us: Int?,
}

# Keep every field except the magnitude of wall-clock timestamps and
# elapsed durations. A non-null duration remains non-null.
pure stable_indexed_trace_event(event: IndexedRouteTraceEvent) -> IndexedRouteTraceEvent {
  {
    kind: event.kind,
    name: event.name,
    api_id: event.api_id,
    event_id: event.event_id,
    parent_event_id: event.parent_event_id,
    depth: event.depth,
    source_span: event.source_span,
    definition_span: event.definition_span,
    payload: event.payload,
    start_time_us: 0,
    duration_us: if event.duration_us == null { null } else { 0 },
  }
}

type RegexObservationLocation = {start: Int, end: Int}
type RegexObservationSite = {kind: Str, name: Str, calls: Int, call_site_span: RegexObservationLocation?}
type RegexObservationProfile = {complete: Bool, sites: List[RegexObservationSite], edges: List[InitializerProfileEdge]}

test test_fast_regex_patterns_keep_trace_and_profile_sites { |ctx|
  let root = test.temp_dir(ctx, name: "regex-observation")?.resolve()?
  let script = fp"{root}/probe.xsh"
  let input = fp"{root}/lines.txt"
  let empty = fp"{root}/empty.txt"
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let source = r"""pure extract(text: Str) -> Str {
  var selected = "miss"
  if let [_, captured] = rx"^(a+)$".captures(text) {
    selected = captured
  }
  selected
}
proc selected_lines(path: Path) [fs, error, io] {
  for line in path.lines()? {
    if let [_, captured] = rx"^(a+)$".captures(line) {
      print $captured
    }
  }
}
print f"{extract("aa")}:{extract("b")}"
selected_lines(Path(args[0]))
selected_lines(Path(args[1]))
"""
  script.write(source)
  input.write("aa\nb\na\n")
  empty.write("")
  let expected_stdout = "aa:miss\naa\na\n"
  var normal: List[IndexedRouteTraceEvent] = []

  for forced in [false, true] {
    let trace = fp"{root}/trace-{forced}.jsonl"
    let report = fp"{root}/profile-{forced}.json"
    let stdout = fp"{root}/stdout-{forced}"
    let stderr = fp"{root}/stderr-{forced}"
    var environment: Map[Str, Bytes] = {HOME: root.bytes(), XSH_PREPARED_CACHE: b"off"}
    if forced { environment["XSH_INTERNAL_TEST_FORCE_FRAMES"] = b"1" }
    for arguments in [
      ["trace", "--raw", "--trace-format", "jsonl", "--trace-file", trace.display()],
      ["profile", "--quiet", "--json", report.display()],
    ] {
      let plan = process.command_argv(
        tool,
        [tool, @arguments, script, input, empty],
        cwd: root,
        stdout:,
        stderr:,
        env_clear: true,
        env: environment,
      )
      let status = process.run(plan)?
      assert status.exited_with(0), stderr.read_text()?
      assert stderr.read_text()? == ""
      assert stdout.read_text()? == expected_stdout
    }

    let events = [json.decode(line)?.require(IndexedRouteTraceEvent)? for line in trace.read_lines()?]
    for event in events {
      assert event.start_time_us >= 0 and (event.duration_us ?? 0) >= 0
    }

    let stable = [stable_indexed_trace_event(event) for event in events]
    let captures = [event for event in events if event.name == "Regex.captures"]
    assert captures.len() == 10, trace.read_text()?
    for index in range(5) {
      let call = captures[2 * index]
      let result = captures[2 * index + 1]
      let parent = events[(call.parent_event_id ?? 0) - 1]
      assert call.kind == "method.call" and result.kind == "method.result"
      assert call.api_id == "method.Regex.captures" and result.api_id == call.api_id
      assert result.parent_event_id == call.event_id and result.depth == call.depth
      assert parent.name == (if index < 2 { "extract" } else { "selected_lines" })
      let start = call.source_span?.start_offset ?? 0
      let end = call.source_span?.end_offset ?? 0
      let expected = if index < 2 { r"""rx"^(a+)$".captures(text)""" } else { r"""rx"^(a+)$".captures(line)""" }
      assert source[start..end] == expected and result.source_span == call.source_span
    }

    let profile = json.read(report)?.require(RegexObservationProfile)?
    assert profile.complete
    let counts = [site.calls for site in profile.sites if site.kind == "method" and site.name == "captures"]
    assert counts == [2, 3], report.read_text()?
    var observed_edges = 0
    for edge in profile.edges {
      let caller = profile.sites[edge.caller]
      let callee = profile.sites[edge.callee]
      if callee.kind == "method" and callee.name == "captures" {
        observed_edges += edge.calls
        let start = callee.call_site_span?.start ?? 0
        let end = callee.call_site_span?.end ?? 0
        if caller.name == "extract" {
          assert source[start..end] == r"""rx"^(a+)$".captures(text)""" and edge.calls == 1
        } else {
          assert caller.name == "selected_lines" and edge.calls == 3
          assert source[start..end] == r"""rx"^(a+)$".captures(line)"""
        }
      }
    }
    assert observed_edges == 5, report.read_text()?
    if forced {
      assert normal.len() == stable.len(), "trace event count"
      for index in range(stable.len()) {
        assert normal[index] == stable[index], f"stable trace event {index + 1}"
      }
    } else {
      normal = stable
    }
  }
}

type IndexedMapTraceFailure = {kind: Str, message: Str}

type IndexedMapTraceItem = {type: Str, stage: Str, item_index: Int, error: IndexedMapTraceFailure}

type IndexedMapTraceExit = {stage: Str, error: IndexedMapTraceFailure}

test test_scalar_map_trace_attributes_overflow_before_stage_exit { |ctx|
  let root = test.temp_dir(ctx, name: "scalar-map-overflow-trace")?.resolve()?
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  for fixture in [
    {
      name: "value-pipeline",
      source: r"""let source = [1, 9223372036854775807]
let values = source |> take(2) |> map . + 1 |> collect()
print f"{values.len()}"
""",
      item: 1,
      stages: [
        "collect",
        "map",
      ],
      stdout: "",
    },
    {
      name: "for-pipeline",
      source: r"""let source = [9223372036854775807]
for value in source |> map . + 1 { print $value }
""",
      item: 0,
      stages: [
        "map",
      ],
      stdout: "",
    },
    {
      name: "positive-demand",
      source: r"""let source = [1, 2]
let values = source |> take(2) |> map . + 1 |> collect()
print f"{values[0]}:{values[1]}"
""",
      item: -1,
      stages: [],
      stdout: "2:3\n",
    },
    {
      name: "zero-demand",
      source: r"""let source = [9223372036854775807]
let values = source |> map . + 1 |> take(0) |> collect()
print f"{values.len()}"
""",
      item: -1,
      stages: [],
      stdout: "0\n",
    },
  ] {
    let script = fp"{root}/{fixture.name}.xsh"
    script.write(fixture.source)
    var normal: List[IndexedRouteTraceEvent] = []
    var normal_diagnostic = ""
    for forced in [false, true] {
      let trace = fp"{root}/{fixture.name}-{forced}.jsonl"
      let stdout = fp"{root}/stdout"
      let stderr = fp"{root}/stderr"
      var environment: Map[Str, Bytes] = {HOME: root.bytes(), XSH_PREPARED_CACHE: b"off"}
      if forced { environment["XSH_INTERNAL_TEST_FORCE_FRAMES"] = b"1" }
      let plan = process.command_argv(
        tool,
        [tool, "trace", "--raw", "--trace-format", "jsonl", "--trace-file", trace, script],
        cwd: root,
        stdout:,
        stderr:,
        env_clear: true,
        env: environment,
      )
      let status = process.run(plan)?
      let diagnostic = stderr.read_text()?
      assert status.exited_with(if fixture.item >= 0 { 3 } else { 0 }), diagnostic
      assert stdout.read_text()? == fixture.stdout
      let events = [json.decode(line)?.require(IndexedRouteTraceEvent)? for line in trace.read_lines()?]
      let failures = [event for event in events if event.kind == "stream.item.error"]
      if fixture.item >= 0 {
        let expected = f"stream stage `map` item {fixture.item} failed: integer overflow"
        assert expected in diagnostic, diagnostic
        assert failures.len() == 1, trace.read_text()?
        let failure = failures[0]
        let parent = events[(failure.parent_event_id ?? 0) - 1]
        assert parent.kind == "stream.stage.enter" and parent.name == fixture.stages[0], trace.read_text()?
        assert failure.depth == parent.depth + 1
        assert failure.name == "map" and failure.duration_us == null
        let start = failure.source_span?.start_offset ?? 0
        let end = failure.source_span?.end_offset ?? 0
        assert fixture.source[start..end] == ". + 1"
        let payload = failure.payload.require(IndexedMapTraceItem)?
        assert payload.type == "stream.item" and payload.stage == "map" and payload.item_index == fixture.item
        assert payload.error.kind == "integer-overflow" and payload.error.message == "integer overflow"
        let exits = [
          event
          for event in events
          if event.kind == "stream.stage.exit" and (event.name == "collect" or event.name == "map")
        ]
        assert exits.len() == fixture.stages.len()
        for index in range(exits.len()) {
          let exit = exits[index]
          assert exit.name == fixture.stages[index] and exit.event_id > failure.event_id
          let exit_payload = exit.payload.require(IndexedMapTraceExit)?
          assert exit_payload.stage == fixture.stages[index]
          assert exit_payload.error.kind == "integer-overflow" and exit_payload.error.message == expected
        }
      } else {
        assert failures.is_empty() and diagnostic == ""
      }

      for event in events {
        assert event.start_time_us >= 0 and (event.duration_us ?? 0) >= 0
      }

      let stable = [stable_indexed_trace_event(event) for event in events]
      if forced {
        assert diagnostic == normal_diagnostic
        assert stable.len() == normal.len(), "trace event count"
        for index in range(stable.len()) {
          assert stable[index] == normal[index], f"stable trace event {index + 1}"
        }
      } else {
        normal = stable
        normal_diagnostic = diagnostic
      }
    }
  }
}
