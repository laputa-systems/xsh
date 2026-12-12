# The host trace corpus (`formal/corpus/host/*.jsonl`) is what the runtime does
# now: `record.xsh --check` records every case again and fails on any
# difference. `lake exe host-trace-corpus` checks the same files against the
# Lean definitions in the formal job.

test test_host_trace_corpus_matches_the_runtime { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("the corpus is recorded on Linux, whose signal numbers it holds")
    return
  }
  let repo = fs.cwd()?
  let xsh = ctx.xsh_bin
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let recorder = fp"{repo}/formal/corpus/host/record.xsh"
  let output = run.capture --text $xsh $recorder --check --xsh $xsh --xsht $xsht
  assert output.status.exited_with(0), f"{output.stdout}{output.stderr}\nrecord again with: xsh formal/corpus/host/record.xsh"
}
