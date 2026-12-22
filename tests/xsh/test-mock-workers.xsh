# A test's mock table, call log and remaining `times` counts belong to the
# test and every worker it starts: par-map workers (eager, work-list and fused)
# and spawned processes see the same table.

proc mock_response() -> Record {
  {
    status: 200,
    reason: "OK",
    bytes: 2,
    headers: [{name: "content-type", value: "text/plain"}],
    url: "https://example.test/",
    effective_url: "https://example.test/",
    redirect_count: 0,
    body: b"ok",
    truncated: false,
  }
}

test test_mock_reaches_par_map_workers { |ctx|
  test.mock(ctx, "net.request", {}, Ok(mock_response()), times: 2)
  let bodies = [1, 2] |> par-map(jobs: 2) { |_|
    net.request({url: "https://example.test/par-map"})?.body
  }
  assert bodies == [b"ok", b"ok"]
  assert test.calls(ctx, "net.request").len() == 2
}

test test_mock_times_counts_are_shared_with_par_map_workers { |ctx|
  test.mock(ctx, "net.request", {}, Ok(mock_response()), times: 3)
  assert net.request({url: "https://example.test/parent"})?.body == b"ok"
  let bodies = [1, 2] |> par-map(jobs: 2) { |_|
    net.request({url: "https://example.test/worker"})?.body
  }
  assert bodies == [b"ok", b"ok"]
  let exhausted = net.request({url: "https://example.test/exhausted"})
  test.error_kind(exhausted, "test-unmatched-mock")?
  assert test.calls(ctx, "net.request").len() == 4
}

test test_mock_reaches_par_map_work_list_workers { |ctx|
  test.mock(ctx, "net.request", {}, Ok(mock_response()), times: 2)
  let work = [1, 2].to_queue()
  var bodies: List[Bytes] = []
  for body in work |> par-map(jobs: 2) { |_|
    net.request({url: "https://example.test/work-list"})?.body
  } {
    bodies += [body?]
  }
  assert bodies.len() == 2
  assert test.calls(ctx, "net.request").len() == 2
}

test test_mock_reaches_fused_par_map_reduce_workers { |ctx|
  test.mock(ctx, "net.request", {}, Ok(mock_response()), times: 2)
  let counted = [1, 2] |> par-map(jobs: 2) { |_|
    if net.request({url: "https://example.test/fused"})?.status? == 200 { 1 } else { 0 }
  } |> reduce-by(sum: true) { |ok| {key: "ok", value: ok} }
  assert counted.get("ok")? == 2
  assert test.calls(ctx, "net.request").len() == 2
}

test test_mock_installed_in_par_map_worker_reaches_the_test { |ctx|
  let results = [1, 2] |> par-map(jobs: 2) { |item|
    test.mock(
      ctx,
      "dns.resolve_host",
      {},
      Ok([{name: "shared.test", family: "inet", addr: f"127.0.0.{item}"}]),
    )
    dns.resolve_host("shared.test")?[0].addr
  }
  assert results == ["127.0.0.1", "127.0.0.2"]
  assert test.calls(ctx, "dns.resolve_host").len() == 2
}

test test_spawned_process_keeps_test_mocks_available { |ctx|
  test.mock(ctx, "net.request", {}, Ok(mock_response()), times: 1)
  let child = spawn run true ?
  assert (wait child?).exited_with(0)
  assert net.request({url: "https://example.test/after-spawn"})?.body == b"ok"
  assert test.calls(ctx, "net.request").len() == 1
}
