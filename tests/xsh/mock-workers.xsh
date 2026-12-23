# Keep argv[0] fixed, even on CI images with multicall applets. The child
# proves the mocked status reached its real script argument by exiting with
# a code derived from it.
const MOCK_SPAWN_CHILD = b"assert args.len() == 1\nlet status = args[0] as Int\nexit status - 180\n"

pure mock_worker_response(status_code = 200) -> NetResponse {
  {
    status: status_code,
    reason: "OK",
    bytes: 2,
    headers: [{name: "content-type", value: "text/plain"}],
    url: "https://example.invalid/",
    effective_url: "https://example.invalid/",
    redirect_count: 0,
    body: b"ok",
    truncated: false,
  }
}

# Worker probes intentionally omit method. All unmocked requests here
# fail local validation instead of reaching the network.
test test_workers_share_mock_budget_and_calls { |ctx|
  test.mock(ctx, "net.request", {}, Ok(mock_worker_response()), times: 4)
  for jobs in [1, 2] {
    let statuses = [1, 2] |> par-map(jobs:) { |n|
      net.request({url: f"https://example.invalid/{jobs}/{n}"})?.status
    } |> collect()
    assert statuses == [200, 200]
  }
  assert test.calls(ctx, "net.request").len() == 4
  let exhausted = net.request({url: "https://example.invalid/exhausted"})
  test.error_kind(exhausted, "test-unmatched-mock")
  let calls = test.calls(ctx, "net.request")
  assert calls.len() == 5
  let urls = [call.args.url.require(Str)? for call in calls] |> sort()
  assert urls == [
    "https://example.invalid/1/1",
    "https://example.invalid/1/2",
    "https://example.invalid/2/1",
    "https://example.invalid/2/2",
    "https://example.invalid/exhausted",
  ]
}

test test_workers_under_another_case_start_without_mocks { |ctx|
  assert test.calls(ctx).is_empty()
  let unregistered = net.request({method: "GET", url: "ftp://example.invalid/unregistered"})
  test.error_kind(unregistered, "net-scheme")
  assert test.calls(ctx).is_empty()
}

test test_spawn_arguments_use_the_callers_mock_registry { |ctx|
  let source = test.temp_file(ctx, name: "mock-spawn.xsh", contents: MOCK_SPAWN_CHILD)?
  let xsh = ctx.xsh_bin
  test.mock(ctx, "net.request", {}, Ok(mock_worker_response()))
  let child = spawn process.command_argv(
    xsh,
    [xsh, source, "--", f"{net.request({url: "https://example.invalid/spawn-argument"})?.status}"],
  )?
  assert (wait child?).exited_with(20)
  let calls = test.calls(ctx, "net.request")
  assert calls.len() == 1
  assert calls[0].args.url.require(Str)? == "https://example.invalid/spawn-argument"
}

test test_only_one_parallel_item_consumes_a_single_mock { |ctx|
  test.mock(ctx, "net.request", {}, Ok(mock_worker_response()))
  let results = [1, 2] |> par-map(jobs: 2, settle: true) { |n|
    net.request({url: f"https://example.invalid/race/{n}"})?.status
  }
  assert [value for value in results if value == Ok(200)].len() == 1
  for result in results {
    if let Err(failure) = result {
      test.error_kind(Err(failure), "test-unmatched-mock")
    }
  }
  assert test.calls(ctx, "net.request").len() == 2
}

test test_parallel_spawns_use_the_same_mock_registry { |ctx|
  let source = test.temp_file(ctx, name: "mock-parallel-spawn.xsh", contents: MOCK_SPAWN_CHILD)?
  let xsh = ctx.xsh_bin
  for n in [1, 2] {
    test.mock(
      ctx, "net.request", {url: f"https://example.invalid/worker-spawn/{n}"},
      Ok(mock_worker_response(200 + n)),
    )
  }
  let outcomes = [1, 2] |> par-map(jobs: 2) { |n|
    let child = spawn process.command_argv(
      xsh,
      [xsh, source, "--", f"{net.request({url: f"https://example.invalid/worker-spawn/{n}"})?.status}"],
    )?
    (wait child?).exited_with(20 + n)
  } |> collect()
  assert outcomes == [true, true]
  let calls = test.calls(ctx, "net.request")
  let urls = [call.args.url.require(Str)? for call in calls] |> sort()
  assert urls == [
    "https://example.invalid/worker-spawn/1",
    "https://example.invalid/worker-spawn/2",
  ]
}

type MockInitializer = module {
  export pure initial_status() -> Int
}

proc check_mock_module_initializer(ctx: TestContext, expected: Int) {
  let input_url = "https://example.invalid/module-init"
  let unmatched_url = "ftp://example.invalid/module-unmatched"
  let plugin_path = fp"{ctx.file.parent()}/../fixtures/runtime/mock-worker-init.xsh"
  assert test.calls(ctx).is_empty()
  test.mock(ctx, "net.request", {url: input_url}, Ok(mock_worker_response(expected)))

  let first = module.load(plugin_path)?.require(MockInitializer)?
  assert first.initial_status() == expected
  let repeated = module.load(plugin_path)?.require(MockInitializer)?
  assert repeated.initial_status() == expected

  let log = test.calls(ctx, "net.request")
  assert log.len() == 1
  assert log[0].args.url.require(Str)? == input_url
  let unmatched = net.request({method: "GET", url: unmatched_url})
  test.error_kind(unmatched, "test-unmatched-mock")
  let final_log = test.calls(ctx, "net.request")
  assert final_log.len() == 2
  assert final_log[0].args.url.require(Str)? == input_url
  assert final_log[1].args.url.require(Str)? == unmatched_url
}

test test_dynamic_module_initializer_first_case { |ctx|
  check_mock_module_initializer(ctx, 201)
}

test test_dynamic_module_initializer_second_case { |ctx|
  check_mock_module_initializer(ctx, 202)
}
