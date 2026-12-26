use bench.codemode.harness_xsh.boundary
use bench.codemode.harness_xsh.evaluate
use bench.codemode.harness_xsh.tasks

test only_the_reviewed_splits_run_their_fixtures_on_the_host {
  let splits: List[tasks.Split] = [.Dev, .Held, .Session, .Pre, .Pre2, .Pre3, .Pre4]
  for split in splits {
    assert evaluate.host_fixtures(f"{split}"), f"{split}"
  }
  let written: tasks.Split = .Pre5
  assert !evaluate.host_fixtures(f"{written}")
  assert !evaluate.host_fixtures("pre6")
}

test a_contained_fixture_has_no_network_and_cannot_write_its_task {
  let command = boundary.fixture_command(
    "codemode-fixture-x", "setup", p"/t/pre5-x", "public", p"/r/work", p"/r/stdin", p"/b/harness", p"/b/fixture_host.py",
  )?
  let line = command.join(" ")
  for part in ["--network none", "--read-only", "--cap-drop ALL", "-v /t/pre5-x:/task:ro", "-v /b/harness:/codemode/harness:ro", "-v /r:/fixture/extra"] {
    assert part in line, line
  }
  assert command[-4..] == ["/task", "public", "/fixture/work", "/fixture/extra/stdin"], line
}
