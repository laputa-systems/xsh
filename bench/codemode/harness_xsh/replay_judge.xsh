#!/usr/bin/env -S xsh --
##! Re-judges every run that has a judge-golden/RUN.txt with rejudge.xsh and fails unless rejudge.xsh
##! exits 0 and its summary, up to the list of entries that differ only in xsht check's timings, equals
##! the golden file byte for byte.
##! Usage: CODEMODE_RUNS=/path/to/runs CODEMODE_TOOLCHAINS=/path/to/toolchains xsh bench/codemode/harness_xsh/replay_judge.xsh
##! Each run is judged with the directory under CODEMODE_TOOLCHAINS whose xsh and xsht have the SHA-256
##! the run's plan pins, and its re-judge is written to RUNS/port-judge-replay-RUN-MILLIS.

const TIMING_SECTION = "differing only in the timings of xsht check's summary line: "

type Pins = {xsh: Str, xsht: Str}

type PlanPins = {toolchain_expected: Pins}

proc pinned_toolchain(toolchains: Path, pins: Pins) [fs, error] -> Result[Path, Error] {
  for entry in fs.children(toolchains)? {
    continue unless entry.kind == "dir"
    let xsh = fp"{entry.path}/xsh"
    let xsht = fp"{entry.path}/xsht"
    continue unless xsh.exists() and xsht.exists()
    return Ok(entry.path) when hash.sha256(xsh)?.hex() == pins.xsh and hash.sha256(xsht)?.hex() == pins.xsht
  }
  fail f"no toolchain under {toolchains} has the pinned xsh {pins.xsh}"
}

proc main() [env, fs, io, process, time, error] {
  let runs = e"CODEMODE_RUNS"?
  let toolchains = fp"{e"CODEMODE_TOOLCHAINS"?}"
  let here = process.script_path()?.resolve()?.parent()
  let xsh = applet.current_exe()?
  let rejudge = fp"{here}/rejudge.xsh"
  var failed = 0
  for golden in here.glob("judge-golden/*.txt")? {
    let name = golden.name()[..-4]
    let records = fp"{runs}/{name}"
    let pins = json.read(fp"{records}/luna-plan.json")?.require(PlanPins)?.toolchain_expected
    let toolchain = pinned_toolchain(toolchains, pins)?
    let out = fp"{runs}/port-judge-replay-{name}-{time.now()}"
    let result = run.capture --text $xsh $rejudge -- --run $records --out $out --toolchain $toolchain
    let cut = result.stdout.find(TIMING_SECTION) ?? result.stdout.byte_len()
    let summary = result.stdout.byte_slice(0, length: cut)
    let timing = result.stdout.byte_slice(cut, length: result.stdout.byte_len() - cut).lines()
    let timing_count = if timing.is_empty() { "none" } else { timing[0].replace(TIMING_SECTION, with: "") }
    if result.status.ok and summary == golden.read_text()? {
      print f"ok   {name} ({timing_count} entries differ only in xsht check timings; listed in {out}/summary.txt)"
    } else {
      failed += 1
      print f"FAIL {name}: exit {result.status.exit_code() ?? -1}"
      eprint $result.stderr
      tempdir scratch {
        let actual = fp"{scratch}/{name}.txt"
        actual.write(summary)
        print (diff.unified(golden, actual)?.text)
      }
    }
    out.mkdir()
    fp"{out}/summary.txt".write(result.stdout)
  }
  exit 1 when failed > 0
}
