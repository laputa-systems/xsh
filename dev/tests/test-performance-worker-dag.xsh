use performance.measure
use performance.worker_dag as dag

type Schedule = {launches: List[dag.LaunchRecord], traces: Map[dag.Trace]}

type GraphEntry = {name: Str, input: Str?}

type Echo = {policy: Str, worker: Str}

# Digests of what the former Python generator (`random.Random(48)`) wrote,
# taken once before it was deleted: the 34 closure sources joined in name
# order, the graph file, and the final task's receipt under each version,
# which chains through every other receipt and output.
const PYTHON_LIBRARY = "76ce61ad7d8afe3d2b11062c72568eefdb46a71eab49b22e9daa0187ed7f979b"
const PYTHON_GRAPH = "5dc5f31ca54b283e7cc49d42ace0cd81b89e698970ca62546488bd755955acad"
const PYTHON_RECEIPT_A = "b97e08ceb5fa204907de588c2a8d178e21424b04a4c751729bad79368349dd5a"
const PYTHON_RECEIPT_B = "f5026152ae901a848d771eb92904ac234205b447907969506379d9026f9bccc4"
const DRIVER = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd.whole.xshprep"
const WORKER = "wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww.whole.xshprep"

# The message of a failed check, or "" when it passed.
pure rejected(outcome: Result[dag.Peaks, Error]) -> Str {
  match outcome {
    Ok(_) => ""
    Err(error) => error.message
  }
}

pure leaf_rejected(outcome: Result[dag.FailedLeafResult, Error]) -> Str {
  match outcome {
    Ok(_) => ""
    Err(error) => error.message
  }
}

pure evidence_rejected(outcome: Result[dag.Evidence, Error]) -> Str {
  match outcome {
    Ok(_) => ""
    Err(error) => error.message
  }
}

# List-schedules unit tasks in graph order: launch at t, run from t+1 to t+9,
# reap at t+10.
pure schedule(tasks: List[Str], jobs: Int) -> Schedule {
  var finished: Map[Int] = {}
  var traces: Map[dag.Trace] = {}
  var clock = 0
  var pending = tasks
  let launches: List[dag.LaunchRecord] = collect {
    while ! pending.is_empty() {
      let candidates = [
        task
        for task in pending
        if dag.DEPS[task] |> all { |dep| dep not in tasks or (dep in finished.keys() and finished[dep] <= clock) }
      ]
      let ready = candidates |> take(jobs)
      for task in ready {
        yield dag.LaunchRecord(task:, spawned: clock, reaped: clock + 10, status: 0)
        traces[task] = dag.Trace(task:, start: clock + 1, end: clock + 9)
        finished[task] = clock + 10
      }

      pending = [task for task in pending if task not in ready]
      clock += 11
    }
  }
  Schedule(launches:, traces:)
}

pure observed_run(row_name = "source-preparation", jobs = 4, version = "A") -> Result[dag.Observed, Error] {
  let model = dag.oracle(version)?
  let row = dag.row_named(row_name)?
  let shape = schedule(dag.launched(row), jobs)
  let summary = dag.Summary(launches: shape.launches, current: row.current, failed: [], blocked: [])
  Ok(
    dag.Observed(status: 0, stderr: "", summary:, outputs: model.outputs, receipts: model.receipts, traces: shape.traces),
  )
}

pure check(
  observed: dag.Observed,
  row_name = "source-preparation",
  jobs = 4,
  version = "A",
) -> Result[dag.Peaks, Error] {
  let row = dag.row_named(row_name)?
  let full = dag.launched(row).len() == dag.TASKS.len()
  dag.verify(observed, version, jobs, dag.launched(row), row.current, jobs > 1 and full)
}

test test_complete_runs_pass_at_both_job_counts {
  assert check(observed_run(jobs: 1)?, jobs: 1)? == dag.Peaks(launched_peak: 1, running_peak: 1)
  assert check(observed_run()?)? == dag.Peaks(launched_peak: 4, running_peak: 4)
  assert check(observed_run("mixed-application")?, "mixed-application")?.running_peak == 1
  let _ = check(observed_run("application-hit")?, "application-hit")?
}

test test_rejects_a_missing_output {
  let observed = observed_run()?
  let damaged = {...observed, outputs: observed.outputs.remove("Q1")}
  assert "Q1: output" in rejected(check(damaged))
}

test test_rejects_a_wrong_receipt {
  let observed = observed_run()?
  var receipts = observed.receipts
  receipts["P2"] = dag.oracle("B")?.receipts["P2"]
  assert "P2: receipt" in rejected(check({...observed, receipts}))
}

test test_rejects_one_extra_worker {
  let observed = observed_run("mixed-application")?
  let shape = schedule(["L0", "L1", "P0", "Q0", "F"], 4)
  let summary = {...observed.summary, launches: shape.launches}
  let message = rejected(check({...observed, summary, traces: shape.traces}, "mixed-application"))
  assert message.starts_with("launched ")
}

test test_rejects_a_task_started_before_its_input_finished {
  let observed = observed_run(jobs: 1)?
  let reaped = [launch.reaped for launch in observed.summary.launches if launch.task == "L1"][0]
  let launches = [
    if launch.task == "P0" { {...launch, spawned: reaped - 5} } else { launch }
    for launch in observed.summary.launches
  ]
  var traces = observed.traces
  traces["P0"] = {...traces["P0"], start: reaped - 4}
  let damaged = {...observed, summary.launches: launches, traces: traces}
  assert "P0 started before its input L1" in rejected(check(damaged, jobs: 1))
}

test test_rejects_jobs_four_that_never_overlapped {
  assert "never ran two workers" in rejected(check(observed_run(jobs: 1)?, jobs: 4))
}

test test_rejects_more_live_workers_than_jobs {
  assert "4 workers live at once with jobs 1" in rejected(check(observed_run(jobs: 4)?, jobs: 1))
}

test test_rejects_a_failed_driver_and_the_wrong_version {
  let failed = {...observed_run()?, status: 1, stderr: "worker-dag: failed: L3"}
  assert "driver exit 1" in rejected(check(failed))
  assert "L0: output" in rejected(check(observed_run()?, version: "B"))
}

test test_edit_changes_every_output {
  let a = dag.oracle("A")?
  let b = dag.oracle("B")?
  for task in dag.TASKS {
    let a_lines = (a.outputs[task] as Str).split("\n")
    let b_lines = (b.outputs[task] as Str).split("\n")
    assert b_lines[0] == f"{task} B"
    assert a_lines[1..] != b_lines[1..]
  }
}

pure failed_leaf() -> Result[dag.Observed, Error] {
  let observed = observed_run()?
  let gone = ["L3", "P1", "Q0", "F"]
  let blocked = ["P1", "Q0", "F"]
  let launches = [
    if launch.task == "L3" { {...launch, status: 3} } else { launch }
    for launch in observed.summary.launches
    if launch.task not in blocked
  ]
  let summary = dag.Summary(launches:, current: [], failed: ["L3"], blocked:)
  Ok(
    dag.Observed(
      status: 1,
      stderr: "worker-dag: failed: L3; blocked: P1, Q0, F\n",
      summary:,
      outputs: {
        name: observed.outputs[name]
        for name in observed.outputs.keys()
        if name not in gone
      },
      receipts: {
        name: observed.receipts[name]
        for name in observed.receipts.keys()
        if name not in gone
      },
      traces: {
        name: observed.traces[name]
        for name in observed.traces.keys()
        if name not in gone
      },
    ),
  )
}

test test_accepts_blocked_dependents_and_completed_independent_work {
  assert dag.verify_failed_leaf(failed_leaf()?, [])?.blocked == ["F", "P1", "Q0"]
}

test test_rejects_missing_independent_work_a_stray_worker_and_an_unnamed_failure {
  let observed = failed_leaf()?
  assert "I: output" in leaf_rejected(dag.verify_failed_leaf({...observed, outputs: observed.outputs.remove("I")}, []))
  assert "outlived" in leaf_rejected(dag.verify_failed_leaf(observed, [4242]))
  assert "stderr" in leaf_rejected(dag.verify_failed_leaf({...observed, stderr: ""}, []))
}

pure entry(size: Int, inode: Int, mtime_ns: Int) -> measure.Entry {
  measure.Entry(size:, inode:, mtime_ns:)
}

pure primed() -> Map[measure.Entry] {
  var found: Map[measure.Entry] = {}
  found[DRIVER] = entry(100, 1, 5)
  found[WORKER] = entry(300, 2, 6)
  found
}

pure receipt(policy = "directory", lookup = "hit", store = "none") -> dag.RuntimeReceipt {
  dag.RuntimeReceipt(receipt: "xsh-prepared-cache", version: 1, policy:, entry: dag.RuntimeEntry(lookup:, store:))
}

test test_states_follow_the_directory {
  assert dag.cache_evidence("empty", {}, primed(), {})?.images_added == primed().keys()
  assert dag.cache_evidence("primed", primed(), primed(), {})?.bytes_after == 400
  var edited = primed()
  edited["eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee.whole.xshprep"] = entry(310, 3, 7)
  assert dag.cache_evidence("edited", primed(), edited, {})?.images_added.len() == 1
  assert dag.cache_evidence("off", {}, {}, {})?.runtime_receipt == null
}

test test_manifests_are_not_counted_as_images {
  var with_manifests = primed()
  with_manifests["mmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmm.manifest.xshprep"] = entry(50, 4, 9)
  with_manifests["nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn.manifest.xshprep"] = entry(50, 5, 9)
  assert dag.cache_evidence("empty", {}, with_manifests, {})?.images_before == 0
  assert dag.cache_evidence("empty", {}, with_manifests, {})?.images_added.len() == 2
  assert dag.cache_evidence("primed", with_manifests, with_manifests, {})?.images_before == 2
}

test test_proofs_are_not_counted_as_images {
  var with_proofs = primed()
  with_proofs["dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd.proof-whole.xshprep"] = entry(20, 4, 9)
  with_proofs["wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww.proof-whole.xshprep"] = entry(20, 5, 9)
  assert dag.cache_evidence("empty", {}, with_proofs, {})?.images_added.len() == 2
  assert dag.cache_evidence("primed", with_proofs, with_proofs, {})?.images_before == 2
}

test test_rejects_a_label_the_directory_contradicts {
  var replaced = primed()
  replaced[WORKER] = entry(300, 9, 8)
  assert "replaced" in evidence_rejected(dag.cache_evidence("primed", primed(), replaced, {}))
  var driver_only: Map[measure.Entry] = {}
  driver_only[DRIVER] = entry(100, 1, 5)
  assert "empty cache" in evidence_rejected(dag.cache_evidence("empty", {}, driver_only, {}))
  var leaked: Map[measure.Entry] = {}
  leaked["xsh"] = entry(0, 1, 1)
  assert "default cache" in evidence_rejected(dag.cache_evidence("off", {}, {}, leaked))
  var partial = primed()
  partial[".x.1.2.tmp"] = entry(1, 4, 4)
  assert "partial" in evidence_rejected(dag.cache_evidence("empty", {}, partial, {}))
}

test test_receipts_join_the_directory_evidence {
  let hits = [receipt(), receipt(), receipt()]
  let evidence = dag.cache_evidence("primed", primed(), primed(), {}, hits, 3)?
  assert evidence.runtime_receipt == dag.ReceiptSummary(3, {"hit/none": 3})
  assert evidence.evidence == "directory and runtime receipts"
  let stores = [receipt(lookup: "miss", store: "stored"), receipt(lookup: "miss", store: "stored"), receipt()]
  let empty = dag.cache_evidence("empty", {}, primed(), {}, stores, 3)?
  let mixed: Map[Int] = {"hit/none": 1, "miss/stored": 2}
  assert empty.runtime_receipt?.entries == mixed
  let disabled = receipt("off", "disabled")
  let off = dag.cache_evidence("off", {}, {}, {}, [disabled, disabled], 2)?
  let disabled_only: Map[Int] = {"disabled/none": 2}
  assert off.runtime_receipt?.entries == disabled_only
  assert "directory only" in dag.cache_evidence("off", {}, {}, {})?.evidence
}

test test_worker_dag_counts_all_ordered_preparations { |ctx|
  let file = fp"{ctx.temp_root}/selected.jsonl"
  file.write(r"""{"receipt":"xsh-prepared-cache","version":1,"policy":"directory","entry":{"lookup":"hit","store":"none"},"preparations":[{"kind":"interface","lookup":"miss","store":"stored"},{"kind":"command","lookup":"hit","store":"none"}]}
""")
  let receipts = dag.read_receipts(file)? ?? []
  assert receipts.len() == 1
  let outcome = dag.receipt_summary("empty", receipts, 1)?
  assert outcome == dag.ReceiptSummary(1, {"hit/none": 1, "miss/stored": 1})
  assert "contradict the primed cache" in evidence_rejected(dag.cache_evidence("primed", primed(), primed(), {}, receipts, 1))
}

test test_rejects_receipts_that_contradict_the_label {
  let miss = receipt(lookup: "miss", store: "stored")
  assert "contradict the primed cache" in evidence_rejected(
    dag.cache_evidence("primed", primed(), primed(), {}, [miss], 1),
  )
  assert "contradict the empty cache" in evidence_rejected(
    dag.cache_evidence("empty", {}, primed(), {}, [receipt()], 1),
  )
  let directory = receipt(lookup: "disabled")
  assert "policy directory under the off cache" in evidence_rejected(
    dag.cache_evidence("off", {}, {}, {}, [directory], 1),
  )
  let refused = receipt(lookup: "rejected", store: "stored")
  assert "reports rejected" in evidence_rejected(dag.cache_evidence("empty", {}, primed(), {}, [refused], 1))
  let store_failed = receipt(lookup: "miss", store: "store_failed")
  assert "store_failed" in evidence_rejected(dag.cache_evidence("empty", {}, primed(), {}, [store_failed], 1))
  assert "2 runtime receipts for 3" in evidence_rejected(
    dag.cache_evidence("primed", primed(), primed(), {}, [receipt(), receipt()], 3),
  )
}

test test_publishes_counts_completed_renames_per_image { |ctx|
  let trace = fp"{ctx.temp_root}/trace"
  trace.write_lines(
    [
      """11 renameat(3, ".a.whole.xshprep.11.5.tmp", 3, "a.whole.xshprep") = 0""",
      """12 renameat2(3, ".a.whole.xshprep.12.6.tmp", 3, "a.whole.xshprep", 0) = 0""",
      """13 renameat(3, ".a.whole.xshprep.13.7.tmp", 3, "a.whole.xshprep") = -1 EXDEV (x)""",
      """14 renameat(3, ".e.xshexe.14.8.tmp", 3, "e.xshexe") = 0""",
      """15 renameat(3, ".a.proof-whole.xshprep.15.9.tmp", 3, "a.proof-whole.xshprep") = 0""",
    ],
  )
  let expected: Map[List[Int]] = {"a.whole.xshprep": [11, 12]}
  assert dag.publishes(trace)? == expected
}

test test_the_row_policy_is_applied_whatever_the_caller_sets { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the row policy lists /proc"); return }
  let root = ctx.temp_root
  let xsh = fp"{root}/xsh"
  xsh.write(
    r"""#!/bin/sh
printf '{"policy": "%s", "worker": "%s"}' "${XSH_PREPARED_CACHE-unset}" "$4"
""",
    mode: 0o755,
  )
  fp"{root}/work".mkdir()
  for caller in ["", "/var/tmp/caller-prepared-cache"] {
    for policy in ["off", fp"{root}/cache".display()] {
      let done = env ({XSH_PREPARED_CACHE: caller}) {
        dag.launch_driver(xsh, fp"{root}/program", fp"{root}/work", 1, policy, fp"{root}/xdg", false)?
      }?
      assert json.decode(done.stdout)?.require(Echo)? == Echo(policy:, worker: xsh.display())
      assert done.max_rss_kib == null and done.instructions == null and done.stray.is_empty()
    }
  }
}

test test_a_primed_row_hits_every_primed_entry_without_rewriting_it { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: a sample lists /proc"); return }
  let fixtures = fp"{ctx.file.resolve()?.parent().parent()}/performance/worker_dag"
  let sample = dag.sample(fp"{ctx.temp_root}/prepared-hit", dag.row_named("prepared-hit")?, 1, ctx.xsh_bin, false, fixtures)?
  assert sample.cache.state == "primed" and sample.cache.images_before == 2 and sample.cache.images_added.is_empty()
  let summary = sample.cache.runtime_receipt ?? dag.ReceiptSummary(0, {})
  assert summary.processes == 1 + dag.TASKS.len() and (summary.entries.get("hit/none") ?? 0) == summary.processes, json.encode(summary)?
}

test test_closure_shape_and_inputs_are_fixed { |ctx|
  let modules = dag.closure_modules()
  assert modules.len() == 32
  assert modules == dag.closure_modules()
  let root = ctx.temp_root
  let fixtures = fp"{ctx.file.parent().parent()}/performance/worker_dag"
  dag.write_program(fp"{root}/program", "A", fixtures)
  dag.write_inputs(fp"{root}/work")
  assert (fs.children(fp"{root}/program/lib")? |> count()) == 34
  let graph = fp"{root}/work/graph.json".read_text()?
  let tasks = json.decode(graph)?.require(List[GraphEntry])
  assert [task.name for task in tasks?] == dag.TASKS
  assert [task for task in tasks? if task.input != null].len() == 9
  assert """export const VERSION = "A\"""" in fp"{root}/program/lib/version.xsh".read_text()?
  dag.edit_version(fp"{root}/program", "B")
  assert """export const VERSION = "B\"""" in fp"{root}/program/lib/version.xsh".read_text()?
}

test test_frozen_generator_matches_the_python_generator { |ctx|
  let root = ctx.temp_root
  dag.write_program(fp"{root}/program", "A", fp"{ctx.file.parent().parent()}/performance/worker_dag")
  let names = [child.name for child in fs.children(fp"{root}/program/lib")?] |> sort
  let library = [fp"{root}/program/lib/{name}".read_text()? for name in names].join("")
  assert dag.sha256(bytes.from_text(library)) == PYTHON_LIBRARY
  assert dag.sha256(bytes.from_text(dag.graph_text())) == PYTHON_GRAPH
  assert dag.sha256(dag.oracle("A")?.receipts["F"]) == PYTHON_RECEIPT_A
  assert dag.sha256(dag.oracle("B")?.receipts["F"]) == PYTHON_RECEIPT_B
}

test test_frozen_constants_keep_the_generator_invariants {
  let modules = dag.closure_modules()
  for spec in modules {
    assert spec.constants.len() == 6
    for pair in spec.constants {
      assert pair.len() == 2 and pair[0] >= 3 and pair[0] < 9973 and pair[1] >= 1 and pair[1] < 104729
    }
  }

  let names = [spec.name for spec in modules]
  assert set.from(names).len() == 32
  for spec in modules {
    assert spec.imports |> all { |name| name in names }
  }

  let sources = [dag.module_source(spec) for spec in modules]
  assert set.from(sources).len() == 32
  for task in dag.TASKS {
    if dag.DEPS[task].is_empty() {
      let items = dag.input_items(task)
      assert items.len() == 8 and (items |> all { |item| item >= 0 and item < dag.MOD })
    }
  }
}

test test_closure_of_and_rows {
  assert dag.closure_of("Q0") == ["L0", "L1", "L2", "L3", "P0", "P1", "Q0"]
  assert [row.name for row in dag.rows()] == [
    "source-preparation",
    "empty-shared-cache",
    "prepared-hit",
    "application-hit",
    "mixed-application",
    "edited-import",
  ]
  assert dag.launched(dag.row_named("mixed-application")?) == ["L0", "P0", "Q0", "F"]
  assert dag.row_version(dag.row_named("edited-import")?) == "B"
  assert dag.max_overlap([[0, 10], [10, 20], [5, 15]]) == 2
  assert dag.row_named("nope") is Err(_)
}
