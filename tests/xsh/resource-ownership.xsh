use tests.fixtures.runtime.resource_producers

const resource_response: NetResponse = {
  status: 200,
  reason: "OK",
  bytes: 2,
  headers: [],
  url: "https://example.test/resource",
  effective_url: "https://example.test/resource",
  redirect_count: 0,
  body: b"ok",
  truncated: false,
}

type ResourceRootHolder = {root: FsRoot?}
type ResourceChildHolder = {child: ProcessHandle?}
type ResourceJobHolder = {job: NetJob?}
type WorkerReturnedRoot = {root: FsRoot, path: Path}

error ResourceRootError = Owned(root: FsRoot) | Unavailable

proc resource_lock_available(ctx: TestContext, lock_path: Path) [fs, process, error] -> Result[Bool] {
  let output = test.expect(ctx, "print (fs.lock(Path(args[0]), nonblocking: true) is Ok(_))", status: 0, args: [lock_path])?
  output.stdout.trim() == "true"
}

proc resource_return_root() [fs, error] -> Result[FsRoot] {
  fs.tempdir()?
}

proc resource_return_tail_root() [fs, error] -> Result[FsRoot] {
  let root = fs.tempdir()?
  root
}

proc resource_return_match_root() [fs, process] -> FsRoot {
  let opened = fs.tempdir()
  if let Ok(root) = opened {
    root
  } else {
    exit 1
  }
}

pure resource_return_early_root(root: FsRoot, return_early: Bool) -> FsRoot {
  return root when return_early
  root
}

proc resource_borrow_root(root: FsRoot) [fs, error] {
  root.write(p"borrowed", "live")
}

proc resource_fail_with_root() [fs, error] -> Result[FsRoot, ResourceRootError] {
  if let Ok(root) = fs.tempdir() { fail .Owned(root:) } else { fail .Unavailable() }
}

test resource_lock_rejects_structural_and_json_forgery { |ctx|
  for source in [
    "let lock: FsLock = {id: 1, path: p\"nowhere\", shared: false}\n",
    "proc release(lock: FsLock) [fs] { fs.unlock(lock) }\nrelease({id: 1, path: p\"nowhere\", shared: false})\n",
  ] {
    test.expect(ctx, source, status: 2, stderr: ["check.type-mismatch"])?
  }

  let decoded: Any = json.decode("{\"id\":1,\"path\":\"nowhere\",\"shared\":false}")?
  assert decoded.require(FsLock) is Err(_)
}

test resource_lock_keeps_metadata_and_hides_identity { |ctx|
  let dir = test.temp_dir(ctx, name: "resource-metadata")?
  let lock_path = fp"{dir}/lock"
  let lock = fs.lock(lock_path, shared: true)?
  defer fs.unlock(lock)
  assert lock.path == lock_path
  assert lock.shared
  let erased: Any = lock
  assert json.encode(erased) is Err(_)

  for statement in [
    "let _ = lock.id",
    "let _ = json.encode(lock)",
    "var alias = lock\nalias.path = p\"forged\"",
    "var alias = lock\nalias.shared = false",
  ] {
    test.expect(ctx, f"proc inspect(lock: FsLock) {{ {statement} }}\n", status: 2)?
  }
}

test resource_temp_root_closes_after_its_defers { |ctx|
  test.mock(ctx, "net.start", {url: resource_response.url}, Ok(resource_response))
  var usable_in_defer = false
  var quiet_in_defer = false
  var cleanup_root_path = null
  var cleanup_child_pid = null
  let root_path = {
    let root = fs.tempdir()?
    let child = spawn run sleep 30 ?
    let job = net.start({method: "GET", url: resource_response.url})?
    defer {
      usable_in_defer = root.exists(p".") ?? false
      quiet_in_defer = ! (process.list()? |> any .pid == child.pid) and job.wait() is Err(_)
      let born_root = fs.tempdir()?
      cleanup_root_path = born_root.host_path()?
      let born_child = spawn run sleep 30 ?
      cleanup_child_pid = born_child.pid
    }
    root.host_path()?
  }
  assert usable_in_defer
  assert quiet_in_defer, "activities stop before a defer uses its capabilities"
  assert ! root_path.exists()?, "the creating scope must remove its temporary directory"
  assert ! cleanup_root_path.require(Path)?.exists()?, "capabilities created during cleanup are released"
  assert ! (process.list()? |> any .pid == cleanup_child_pid.require(Int)?), "cleanup-created activities stop"
}

test resource_lock_unlocks_after_its_defers { |ctx|
  let dir = test.temp_dir(ctx, name: "resource-lock-exit")?
  let lock_path = fp"{dir}/lock"
  let second_lock_path = fp"{dir}/second-lock"
  var held_in_defer = false
  let root_paths = collect {
    {
      let first_root = fs.tempdir()?
      yield first_root.host_path()?
      let lock = fs.lock(lock_path)?
      let second_root = fs.tempdir()?
      yield second_root.host_path()?
      let second_lock = fs.lock(second_lock_path)?
      defer {
        held_in_defer = first_root.exists(p".")? and second_root.exists(p".")? and
          ! resource_lock_available(ctx, lock_path)? and ! resource_lock_available(ctx, second_lock_path)?
      }
      assert ! resource_lock_available(ctx, lock_path)?
    }
  }
  assert held_in_defer
  for root_path in root_paths { assert ! root_path.exists()? }
  assert resource_lock_available(ctx, lock_path)?, "the creating scope must release its lock"
  assert resource_lock_available(ctx, second_lock_path)?, "interleaved capabilities all release"
}

test resource_middle_block_process_assignment_survives {
  var kept = null
  var holder: ResourceChildHolder = ResourceChildHolder(null)
  {
    let child = spawn run sleep 30 ?
    { kept = child }
    let field_child = spawn run sleep 30 ?
    { holder.child = field_child }
  }
  let child = kept.require(ProcessHandle)?
  defer child.cancel(kill_after: 0ms)
  let field_child = holder.child.require(ProcessHandle)?
  defer field_child.cancel(kill_after: 0ms)
  assert process.list()? |> any .pid == field_child.pid, "a field-only outward assignment retains its child"
  assert process.list()? |> any .pid == child.pid, "an outward assignment retains a middle-block child"
}

test resource_middle_block_job_assignment_survives { |ctx|
  test.mock(ctx, "net.start", {url: resource_response.url}, Ok(resource_response), times: 2)
  var kept = null
  var holder: ResourceJobHolder = ResourceJobHolder(null)
  {
    let job = net.start({method: "GET", url: resource_response.url})?
    { kept = job }
    let field_job = net.start({method: "GET", url: resource_response.url})?
    { holder.job = field_job }
  }
  let job = kept.require(NetJob)?
  assert holder.job.require(NetJob)?.wait()?.body == b"ok"
  assert job.wait()?.body == b"ok"
}

test resource_stats_container_retains_its_child {
  let summary = {
    let child = spawn run sleep 30 ?
    {blanks: 0, blobs: {child: child}, code: 0, comments: 0}
  }
  let child = summary.blobs.get("child")?
  defer child.cancel(kill_after: 0ms)
  assert process.list()? |> any .pid == child.pid, "a specialized record retains handles inside its map"
}

test resource_yield_transfers_children_and_roots { |ctx|
  for source in [resource_producers.children(), resource_producers.delegated_children(), resource_producers.listed_children()] {
    let children = source |> collect()
    for child in children {
      defer child.cancel(kill_after: 0ms)
      assert process.list()? |> any .pid == child.pid, "a completed producer must retain its emitted child"
    }
  }
  for source in [resource_producers.roots(), resource_producers.delegated_roots()] {
    let roots = source |> take(1)
    assert roots.len() == 1
    for root in roots {
      defer root.close()
      assert root.exists(p".")?, "stopping a producer must retain its emitted root"
    }
  }
  let dir = test.temp_dir(ctx, name: "resource-yield-locks")?
  let lock_path = fp"{dir}/lock"
  let locks = resource_producers.locks([lock_path, fp"{dir}/unused"]) |> take(1)
  assert locks.len() == 1
  assert ! resource_lock_available(ctx, lock_path)?, "a yielded lock stays held after producer cancellation"
  fs.unlock(locks[0])
  assert resource_lock_available(ctx, lock_path)?
  test.mock(ctx, "net.start", {url: resource_response.url}, Ok(resource_response), times: 2)
  let jobs = resource_producers.jobs(resource_response.url) |> collect()
  for job in jobs { assert job.wait()?.body == b"ok" }
  let rejected_cleanup = test.temp_path(ctx, name: "resource-rejected-row-cleanup")
  test.expect(
    ctx,
    r"""
type ChildRow = {child: ProcessHandle, count: UInt}
stream rows(count: Int, observed: Path) [fs, process, error] -> Stream[ChildRow] {
  let child = spawn run sleep 30 ?
  defer observed.write(f"{process.list()? |> any .pid == child.pid}")
  let row = {child: child, count: count}
  yield @[row]
}
cli main(observed: Path) {
  let _ = rows(-1, observed) |> collect()
}
""",
    status: 3,
    args: [rejected_cleanup],
  )?
  assert rejected_cleanup.read_text()?.trim() == "false", "a rejected row retains producer ownership for quiet cleanup"
  let failed = try { resource_producers.delegated_errors() |> collect() }
  if let Err(resource_producers.ChildError.Owned {child: child}) = failed {
    defer child.cancel(kill_after: 0ms)
    assert process.list()? |> any .pid == child.pid, "a delegated error retains its contained child"
  } else {
    test.fail("expected a delegated resource-bearing error")
  }

  test.expect(
    ctx,
    r"""error ChildError = Owned(child: ProcessHandle)
stream child() [process, error] -> Stream[Int] {
  let child = spawn run sleep 30 ?
  Err(ChildError.Owned(child: child))?
}
stream parent() [env, process, error] -> Stream[Int] {
  env ({XSH_RESOURCE_SCOPE: "inner"}) { yield @child() }?
}
let captured = try { parent() |> collect() }
print (captured is Err(_))
""",
    status: 3,
    stderr: ["cannot escape a context"],
  )?
}

test resource_root_return_block_break_and_borrow_survive {
  let returned = resource_return_root()?
  defer returned.close()
  resource_borrow_root(returned)
  assert returned.read_text(p"borrowed")? == "live"

  let early_returned = resource_return_early_root(fs.tempdir()?, true)
  defer early_returned.close()
  assert early_returned.exists(p".")?

  let bare_tail = resource_return_tail_root()?
  defer bare_tail.close()
  assert bare_tail.exists(p".")?

  let matched_tail = resource_return_match_root()
  defer matched_tail.close()
  assert matched_tail.exists(p".")?

  let block = { fs.tempdir()? }
  defer block.close()
  assert block.exists(p".")?

  let broken: FsRoot = loop {
    let root = fs.tempdir()?
    break root
  }
  defer broken.close()
  assert broken.exists(p".")?

  var holder: ResourceRootHolder = ResourceRootHolder(null)
  {
    let root = fs.tempdir()?
    { holder.root = root }
  }
  let assigned = holder.root.require(FsRoot)?
  defer assigned.close()
  assert assigned.exists(p".")?
}

test resource_factory_returned_stream_keeps_its_captured_root { |ctx|
  test.expect(
    ctx,
    r"""
stream root_exists(root: FsRoot) [fs, error] -> Stream[Bool] {
  yield root.exists(p".")?
}
proc make_root_stream() [fs, error] -> Result[Stream[Bool]] {
  let root = fs.tempdir()?
  defer { assert root.exists(p".")? }
  return Ok(root_exists(root))
}
assert (make_root_stream()? |> collect()) == [true]
""",
    status: 0,
  )?
}

test resource_factory_returned_stream_keeps_its_captured_process_handle { |ctx|
  test.expect(
    ctx,
    r"""
stream child_is_live(child: ProcessHandle) [process] -> Stream[Bool] {
  yield process.kill(child.pid, signal: "0") is Ok(_)
}
proc make_child_stream() [process, error] -> Result[Stream[Bool]] {
  let child = spawn run sleep 30 ?
  return Ok(child_is_live(child))
}
assert (make_child_stream()? |> collect()) == [true]
""",
    status: 0,
  )?
}

test resource_nested_producer_return_keeps_its_captured_root { |ctx|
  test.expect(
    ctx,
    r"""
stream root_exists(root: FsRoot) [fs, error] -> Stream[Bool] {
  yield root.exists(p".")?
}
proc make_root_stream() [fs, error] -> Result[Stream[Bool]] {
  let root = fs.tempdir()?
  return Ok(root_exists(root))
}
stream nested_return() [fs, error] -> Stream[Bool] {
  let inner = make_root_stream()?
  yield @inner
}
assert (nested_return() |> collect()) == [true]
""",
    status: 0,
  )?
}

test resource_nested_producer_cancellation_keeps_its_captured_root { |ctx|
  let marker = test.temp_path(ctx, name: "cancelled-root-stream")
  test.expect(
    ctx,
    f"""
stream root_exists_until_cancel(root: FsRoot, marker: Path) [fs, error] -> Stream[Bool] {{
  defer {{
    assert root.exists(p".")?
    marker.write_atomic("root-alive")?
  }}
  yield root.exists(p".")?
  yield false
}}
proc make_root_stream(marker: Path) [fs, error] -> Result[Stream[Bool]] {{
  let root = fs.tempdir()?
  return Ok(root_exists_until_cancel(root, marker))
}}
let values = make_root_stream(p"{marker}")? |> take(1) |> collect()
assert values == [true]
""",
    status: 0,
  )?
  assert marker.read_text()? == "root-alive"
}

test resource_yield_keeps_mixed_view_lists_and_prior_snapshots { |ctx|
  test.expect(
    ctx,
    r"""
stream inventories(slot: Int) [fs, error] -> Stream[List[Any]] {
  var items: List[Any] = []
  yield items
  var index = 0
  while index < 80 {
    let label: Any = f"  row {index}  ".trim()
    match index % 2 {
      0 => { items = items.push(label) }
      else => { items += [label] }
    }
    index += 1
  }
  yield items
  let root = fs.tempdir()?
  let closed = fs.tempdir()?
  closed.close()
  items[slot] = root
  items[1] = closed
  yield items
}
for slot in [0, 79] {
  let lists = inventories(slot).collect()?
  assert lists.len() == 3
  assert lists[0].len() == 0
  assert lists[1].len() == 80
  assert lists[1][slot].require(Str)? == f"row {slot}"
  assert lists[1][1].require(Str)? == "row 1"
  assert lists[2].len() == 80
  assert lists[2][2].require(Str)? == "row 2"
  let held = lists[2][slot].require(FsRoot)?
  let closed = lists[2][1].require(FsRoot)?
  assert closed.exists(p".") is Err(_)
  assert held.exists(p".")?
  let path = held.host_path()?
  held.close()
  assert ! path.exists()
}
print ok
""",
    status: 0,
  )?
}

test resource_outer_assignment_moves_root_out_of_nested_scope {
  var escaped = null
  {
    let root = fs.tempdir()?
    { escaped = root }
  }
  let root = escaped.require(FsRoot)?
  defer root.close()
  assert root.exists(p".")?
}

test resource_fail_payload_survives_match_arm {
  var escaped = null
  match resource_fail_with_root() {
    Ok(value) => { escaped = value }
    Err(failure) => {
      match failure {
        ResourceRootError.Owned {root} => escaped = root
        ResourceRootError.Unavailable => {}
      }
    }
  }
  let root = escaped.require(FsRoot)?
  defer root.close()
  assert root.exists(p".")?
}

test resource_worker_rejects_foreign_process_before_selecting_its_child {
  let parent = spawn run sleep 30 ?
  defer parent.cancel(kill_after: 0ms)
  let results = [1, 2] |> par-map(jobs: 2) { |_|
    let local = spawn run true ?
    defer local.cancel(kill_after: 0ms)
    let rejected_wait = wait parent is Err(_)
    let rejected_cancel = parent.cancel(kill_after: 0ms) is Err(_)
    let rejected_list = wait [parent] is Err(_)
    let rejected_any = process.wait_any([parent]) is Err(_)
    let rejected_ready = process.wait_ready([parent]) is Err(_)
    let rejected_timeout = process.wait_timeout([parent], 0ms) is Err(_)
    let local_status = wait local?
    rejected_wait and rejected_cancel and rejected_list and rejected_any and rejected_ready and rejected_timeout and local_status.ok
  }
  assert results == [true, true]
  assert process.list()? |> any .pid == parent.pid
}

test resource_worker_rejects_foreign_job_before_selecting_its_job { |ctx|
  test.mock(ctx, "net.start", {url: resource_response.url}, Ok(resource_response))
  let parent = net.start({method: "GET", url: resource_response.url})?
  let results = [1, 2] |> par-map(jobs: 2) { |_|
    test.mock(ctx, "net.start", {url: resource_response.url}, Ok(resource_response))
    let local = net.start({method: "GET", url: resource_response.url})?
    let rejected_wait = parent.wait() is Err(_)
    let rejected_cancel = parent.cancel() is Err(_)
    let response = local.wait()?
    rejected_wait and rejected_cancel and response.body == b"ok"
  }
  assert results == [true, true]
  assert parent.wait()?.body == b"ok"
}

test resource_worker_rejects_foreign_capabilities_before_table_access { |ctx|
  let dir = test.temp_dir(ctx, name: "resource-worker-capability")?
  let parent_lock = fs.lock(fp"{dir}/parent")?
  defer fs.unlock(parent_lock)
  let parent_root = fs.tempdir()?
  defer parent_root.close()
  let results = [1, 2] |> par-map(jobs: 2) { |item|
    let local_lock = fs.lock(fp"{dir}/worker-{item}")?
    defer fs.unlock(local_lock)
    let local_root = fs.tempdir()?
    defer local_root.close()
    let rejected_unlock = fs.unlock(parent_lock) is Err(_)
    let rejected_close = parent_root.close() is Err(_)
    let still_held = ! resource_lock_available(ctx, local_lock.path)?
    rejected_unlock and rejected_close and still_held and local_root.exists(p".")?
  }
  assert results == [true, true]
  assert ! resource_lock_available(ctx, parent_lock.path)?
  assert parent_root.exists(p".")?
}

test resource_worker_teardown_closes_its_roots_and_owned_children {
  let parent = resource_producers.numbers()
  let results = [1, 2] |> par-map(jobs: 2) { |_|
    let root = fs.tempdir()?
    let root_path = root.host_path()?
    let local = resource_producers.numbers()
    let child = spawn run sleep 30 ?
    assert (local |> collect()) == [7]
    {root, root_path, child}
  }
  for result in results {
    assert ! result.root_path.exists()?, "worker teardown removes its temporary directory"
    assert result.root.exists(p".") is Err(_), "a returned worker handle is not live in the caller"
    assert ! (process.list()? |> any .pid == result.child.pid), "worker teardown stops and reaps its child"
    assert result.child.cancel(signal: "TERM", kill_after: 0ms) is Err(_), "a returned worker child is not live in the caller"
  }
  assert (parent |> collect()) == [7]
}

# Two inputs force the parallel path that owns a separate worker root scope.
proc return_worker_root_from_nested_block() [fs, error] -> Result[WorkerReturnedRoot] {
  let _ = [0, 1] |> par-map(jobs: 4) { |item|
    if item == 0 {
      let root = fs.tempdir()?
      let root_path = root.host_path()?
      return {root, path: root_path}
    }
    item
  }
  fail "par-map callback return did not escape"
}

test resource_return_from_unowned_worker_block_is_closed_at_worker_teardown {
  let returned = return_worker_root_from_nested_block()?
  assert returned.root.exists(p".") is Err(_), "the returned handle is closed with its worker scope"
  assert ! returned.path.exists()?, "worker teardown removes the returned temporary root"
}

test resource_worker_rejects_foreign_script_stream { |ctx|
  test.expect(
    ctx,
    r"""
use tests.fixtures.runtime.resource_producers as resource_producers
let parent = resource_producers.numbers()
let _ = [1, 2] |> par-map(jobs: 2) { |_| parent |> collect() }
""",
    status: 3,
    stderr: ["stream-owner"],
  )?
}

test resource_worker_rejects_foreign_delegated_streams { |ctx|
  let dir = test.temp_dir(ctx, name: "foreign-delegated-streams")?
  fp"{dir}/entry".write("x")
  for {source, args} in [
    {
      source: r"""
stream numbers() -> Stream[Int] { yield 1 }
stream relay(source: Stream[Int]) -> Stream[Int] { yield @source }
assert (relay(numbers()) |> collect()) == [1]
let parent = numbers()
let results = [1, 2] |> par-map(jobs: 2) { |_| relay(parent) |> collect() } |> collect()
assert results.len() == 2
""",
      args: [],
    },
    {
      source: r"""
stream relay(source: Stream[FsEntry]) -> Stream[FsEntry] { yield @source }
let parent = fs.children(Path(args[0]), ordered: true)?
let results = [1, 2] |> par-map(jobs: 2) { |_| relay(parent) |> collect() } |> collect()
assert results.len() == 2
""",
      args: [dir],
    },
    {
      source: r"""
stream relay(source: Stream[FsEntry]) -> Stream[FsEntry] { yield @source }
let parent = fs.walk(Path(args[0]))?
let results = [1, 2] |> par-map(jobs: 2) { |_| relay(parent) |> collect() } |> collect()
assert results.len() == 2
""",
      args: [dir],
    },
  ] {
    test.expect(ctx, source, status: 3, stderr: ["stream-owner"], args:)?
  }
}

test resource_worker_rejects_foreign_materialized_and_live_streams { |ctx|
  let dir = test.temp_dir(ctx, name: "foreign-streams")?
  fp"{dir}/entry".write("x")
  for source in [
    "let parent = fs.children(Path(args[0]), ordered: true)?\nlet _ = [1, 2] |> par-map(jobs: 2) { |_| parent |> collect() }\n",
    "let parent = fs.walk(Path(args[0]))?\nlet _ = [1, 2] |> par-map(jobs: 2) { |_| parent |> collect() }\n",
  ] {
    test.expect(ctx, source, status: 3, stderr: ["stream-owner"], args: [dir])?
  }
}

test resource_worker_teardown_stops_its_owned_child {
  var worker_pids = []
  defer {
    for pid in worker_pids {
      let child_is_live = process.list()? |> any { |entry|
        entry.pid == pid and entry.status != "Z"
      }
      if child_is_live {
        let _ = process.kill(pid, signal: "KILL")
      }
    }
  }
  let children = [1, 2] |> par-map(jobs: 2) { |_|
    let child = spawn run sleep 30 ?
    child
  }
  for child in children {
    let pid = child.pid
    worker_pids += [pid]
    assert ! (process.list()? |> any .pid == pid), "worker teardown stops and reaps its child"
    assert child.cancel(signal: "TERM", kill_after: 0ms) is Err(_), "a returned worker handle is not live in the caller"
  }
}

test resource_fused_worker_teardown_stops_its_owned_child {
  var worker_pids = []
  defer {
    for pid in worker_pids {
      let child_is_live = process.list()? |> any { |entry|
        entry.pid == pid and entry.status != "Z"
      }
      if child_is_live {
        let _ = process.kill(pid, signal: "KILL")
      }
    }
  }
  let grouped = [1, 2] |> par-map(jobs: 2) { |_|
    let child = spawn run sleep 30 ?
    [{key: f"{child.pid}", value: 1}]
  } |> flat-map { |rows| rows } |> reduce-by(sum: true) { |row|
    {key: row.key, value: row.value}
  }
  assert grouped.len() == 2
  for key in grouped.keys() {
    let pid = key as Int
    worker_pids += [pid]
    assert ! (process.list()? |> any .pid == pid), "fused worker teardown stops and reaps its child"
    assert process.kill(pid, signal: "0") is Err(_), "fused worker PID is absent after teardown"
  }
}

test resource_use_after_release_is_checked_for_exact_locals { |ctx|
  for source in [
    "let root = fs.tempdir()?\nroot.close()\n{ let _ = root.exists(p\".\") }\n",
    "let lock = fs.lock(p\"resource-affine.lock\")?\nfs.unlock(lock)\nfs.unlock(lock)\n",
    "let child = spawn run true ?\nlet _ = wait child?\nlet _ = wait child\n",
    "let child = spawn run true ?\nlet _ = process.wait_any([child])?\nlet _ = child.pid\n",
    "let child = spawn run true ?\nlet _ = process.wait_ready([child])?\nlet _ = child.pid\n",
    "let job = net.start({method: \"GET\", url: \"https://example.test/resource\"})?\njob.cancel()\nlet _ = job.wait()\n",
    "let root = fs.tempdir()?\nassert root.close() == Ok()\nlet _ = root.exists(p\".\")\n",
    "proc make_root() [fs, error] -> Result[FsRoot] { fs.tempdir() }\nlet root = make_root()?\nroot.close()\nlet _ = root.exists(p\".\")\n",
  ] {
    test.expect(ctx, source, status: 2, stderr: ["check.use-after-release"])?
  }
}

test resource_untracked_release_reassignment_and_cancel_exception { |ctx|
  let output = test.expect(ctx, r"""
proc close_borrowed(root: FsRoot) [fs] { root.close() }
proc root_released(root: FsRoot) [fs] -> Bool { root.exists(p".") is Err(_) }
proc release_root_alias(root: FsRoot) [fs, error] -> Result[Bool] {
  let alias = root
  alias.close()?
  alias.exists(p".") is Err(_)
}
let borrowed = fs.tempdir()?
close_borrowed(borrowed)
assert root_released(borrowed)
let aliased = fs.tempdir()?
assert release_root_alias(aliased)?
var replaced = fs.tempdir()?
replaced.close()
replaced = fs.tempdir()?
assert replaced.exists(p".")?
let conditional = fs.tempdir()?
if true { conditional.close() }
assert root_released(conditional)
let field_source = fs.tempdir()?
let holder = {root: field_source}
let field_alias = holder.root
field_alias.close()?
assert field_alias.exists(p".") is Err(_)
let list_source = fs.tempdir()?
let roots = [list_source]
let element_alias = roots[0]
element_alias.close()?
assert element_alias.exists(p".") is Err(_)
let optional_source = fs.tempdir()?
let optional_root: FsRoot? = optional_source
let optional_alias = optional_root ?? optional_source
optional_alias.close()?
assert optional_alias.exists(p".") is Err(_)
let lazy_root = fs.tempdir()?
assert ! (false and lazy_root.close() is Err(_))
assert lazy_root.exists(p".")?
let loop_root = fs.tempdir()?
for _ in [1] { loop_root.close()? }
assert loop_root.exists(p".") is Err(_)
{
  let deferred_root = fs.tempdir()?
  defer deferred_root.close()?
  assert deferred_root.exists(p".")?
}
let shadowed = fs.tempdir()?
shadowed.close()?
{
  let shadowed = fs.tempdir()?
  assert shadowed.exists(p".")?
}
let child = spawn run true ?
let _ = wait child?
assert child.cancel(kill_after: 0ms) == Ok()
print "retained"
""", status: 0)?
  assert output.stdout == "retained\n", output.stderr
}

test resource_use_after_release_is_checked_within_expressions { |ctx|
  for source in [
    "let root = fs.tempdir()?\nlet _ = [root.close(), root.close()]\n",
    "let root = fs.tempdir()?\nlet _ = {closed: root.close(), reused: root.exists(p\".\")}\n",
    "let root = fs.tempdir()?\nlet _ = {closed: root.close(), root}\n",
    "let root = fs.tempdir()?\nlet _ = {closed: root.close() is Ok(_), reused: root.exists(p\".\")}\n",
    "let root = fs.tempdir()?\nlet _ = {closed: f\"{root.close() == Ok()}\".byte_len() >= 0, reused: root.exists(p\".\")}\n",
    "proc inspect(closed: Result[Unit], root: FsRoot) [fs] { root.exists(p\".\") }\nlet root = fs.tempdir()?\nlet _ = inspect(root.close(), root)\n",
    "proc inspect(root: FsRoot, closed: Result[Unit]) -> Result[Unit] { closed }\nlet root = fs.tempdir()?\nlet _ = inspect(closed: root.close(), root:)\n",
    "let root = fs.tempdir()?\nlet _ = {closed: root.close(), captured: [1] |> map { root.exists(p\".\") }}\n",
    "let child = spawn run true ?\nlet _ = [wait child, wait child]\n",
    "let child = spawn run true ?\nlet _ = {waited: wait child, pid: child.pid}\n",
    "let job = net.start({method: \"GET\", url: \"https://example.test/resource\"})?\nlet _ = [job.wait(), job.wait()]\n",
    "let lock = fs.lock(p\"resource-affine-expression.lock\")?\nlet _ = [fs.unlock(lock), fs.unlock(lock)]\n",
  ] {
    test.expect(ctx, source, status: 2, stderr: ["check.use-after-release"])?
  }
}

test resource_expression_release_preserves_evaluation_order { |ctx|
  test.expect(ctx, r"""
proc inspect(root: FsRoot, closed: Result[Unit]) -> Result[Unit] { closed }
let root = fs.tempdir()?
let _ = {borrowed: root.exists(p"."), closed: root.close()}
let captured = fs.tempdir()?
let _ = {captured: [1] |> map { captured.exists(p".") }, closed: captured.close()}
let argument = fs.tempdir()?
assert inspect(argument, argument.close()) == Ok()
let named = fs.tempdir()?
assert inspect(root: named, closed: named.close()) == Ok()
let receiver = spawn run true ?
let _ = receiver.cancel(signal: if receiver.pid > 0 { "TERM" } else { "TERM" }, kill_after: 0ms)
let child = spawn run true ?
let _ = {waited: wait child, cancelled: child.cancel(kill_after: 0ms)}
var replaced = fs.tempdir()?
let _ = [replaced.close()]
replaced = fs.tempdir()?
assert replaced.exists(p".")?
let shadowed = fs.tempdir()?
let _ = {closed: shadowed.close(), inner: { let shadowed = fs.tempdir()?; shadowed.exists(p".") }}
let conditional = fs.tempdir()?
let _ = {conditional: if false { conditional.close() } else { Ok() }, borrowed: conditional.exists(p".")}
let lazy = fs.tempdir()?
let _ = {skipped: false and lazy.close() is Err(_), borrowed: lazy.exists(p".")}
assert lazy.exists(p".")?
let comprehension = fs.tempdir()?
let _ = {skipped: [comprehension.close() for _ in []], borrowed: comprehension.exists(p".")}
let chain = fs.tempdir()?
let _ = {skipped: 0 > 1 and 1 > f"{chain.close() == Ok()}".byte_len(), borrowed: chain.exists(p".")}
assert chain.exists(p".")?
print "ordered"
""", status: 0, stdout: ["ordered"])?
}
