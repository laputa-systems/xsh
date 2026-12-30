use performance.hybrid_memory

pure sample(peak_live: Int, alloc_bytes: Int = 2000000, alloc_count: Int = 500, cow_bytes: Int = 5000, peak_rss: Int = 900000000, sha: Str = "abc", status: Int = 0, bytes: Int = 4096) -> hybrid_memory.Memory {
  hybrid_memory.Memory(
    schema: 1, name: "sample", status:, output_bytes: bytes, output_sha256: sha,
    peak_rss_bytes: peak_rss, peak_live_bytes: peak_live, alloc_count:, alloc_bytes:, cow_events: 10, cow_bytes:, samples: 7, dropped: 0,
  )
}

pure only(failures: List[hybrid_memory.Failure], check: hybrid_memory.Check) -> Result[hybrid_memory.Failure, Error] {
  guard failures.len() == 1 else { fail f"expected one failure, got {failures.len()}" }
  guard failures[0].check == check else { fail f"expected {hybrid_memory.check_name(check)}, got {hybrid_memory.check_name(failures[0].check)}" }
  Ok(failures[0])
}

test test_memory_gate_accepts_within_tolerance_and_names_regressions {
  let baseline = sample(1000000)
  assert (hybrid_memory.compare(baseline, sample(1030000), 300, 800)?).is_empty()
  let over = only(hybrid_memory.compare(baseline, sample(1030001), 300, 800)?, .PeakLive)?
  assert over.value == 1030001
  let rss = only(hybrid_memory.compare(baseline, sample(1000000, peak_rss: 972000001), 300, 800)?, .PeakRss)?
  assert rss.expected == 972000000
  assert (hybrid_memory.compare(baseline, sample(1000000, peak_rss: 940000000), 300, 800)?).is_empty()
  let grown = only(hybrid_memory.compare(baseline, sample(1000000, alloc_bytes: 2000001), 0, 800)?, .AllocBytes)?
  assert grown.value == 2000001
  assert (only(hybrid_memory.compare(baseline, sample(1000000, cow_bytes: 6000), 0, 800)?, .CowBytes)?).value == 6000
  assert (only(hybrid_memory.compare(baseline, sample(1000000, alloc_count: 501), 0, 800)?, .AllocCount)?).value == 501
  let changed = only(hybrid_memory.compare(baseline, sample(1000000, sha: "abd"), 10000, 8000)?, .OutputSha256)?
  assert "abd" in changed.detail
  assert (only(hybrid_memory.compare(baseline, sample(1000000, bytes: 4095), 10000, 8000)?, .OutputBytes)?).value == 4095
  assert (only(hybrid_memory.compare(baseline, sample(1000000, status: 1), 10000, 8000)?, .ExitStatus)?).value == 1
}

test test_memory_gate_self_test_passes { |ctx|
  let script = ctx.file.parent().parent() / "performance" / "hybrid_memory.xsh"
  let out = run.capture --text $ctx.xsh_bin $script -- self-test
  assert out.status.shell_code()? == 0, out.stderr
  assert out.stdout.trim() == "self-test: ok"
}
