#!/usr/bin/env -S xsh --
##! Replays luna_report.xsh over every run that has a golden report and fails on any byte that
##! differs from what Python's luna-report printed for that run.
##! Usage: CODEMODE_RUNS=/path/to/runs xsh bench/codemode/harness_xsh/replay.xsh
##! Each golden/RUN.txt is the stdout of `codemode luna-report --out RUNS/RUN`, which exited 0,
##! run from the harness revision the run's plan pins.

proc main() [env, fs, io, process, error] {
  let runs = e"CODEMODE_RUNS"?
  let here = process.script_path()?.resolve()?.parent()
  let xsh = applet.current_exe()?
  let report = fp"{here}/luna_report.xsh"
  var failed = 0
  tempdir scratch {
    for golden in here.glob("golden/*.txt")? {
      let name = golden.name()[..-4]
      let out = fp"{runs}/{name}"
      let result = run.capture --text $xsh $report -- --out $out
      let actual = fp"{scratch}/{name}.txt"
      actual.write(result.stdout)
      if result.status.ok and result.stdout == golden.read_text()? {
        print f"ok   {name}"
        continue
      }
      failed += 1
      print f"FAIL {name}: exit {result.status.exit_code() ?? -1}"
      eprint $result.stderr
      print (diff.unified(golden, actual)?.text)
    }
  }
  exit 1 when failed > 0
}
