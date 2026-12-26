##! Replay the implementation proofs and record what the replay checked.
##!
##! Usage: record-implementation.xsh. Runs `extract.sh --check`, `check.sh` and `mutant.sh` of
##! `dev/verify/aeneas`, whose requirements it shares, and only when all three pass writes the digests, the
##! Lean, Mathlib and Aeneas pins and the measured resources of every `implementation_proofs` record in
##! `formal/coverage.json`. The claims themselves stay as written: review them when a pin changes.

use receipts

type Step = {output: Str, seconds: Int}

proc replayed(root: Path, script: Str, arguments: List[Str]) [fs, process, time, error, io] -> Result[Step] {
  let started = time.monotonic()?
  let command = fp"{root}/{receipts.HARNESS}/{script}"
  let replay = cd (root) { run.capture --text $command @arguments }?
  let output = replay.stdout + replay.stderr
  print $output
  if !replay.status.ok { fail f"{script} did not pass" }
  Ok(Step(output, (time.monotonic()? - started) / 1000000000))
}

proc main() [fs, process, time, error, io] {
  let root = process.script_path()?.resolve()?.parent().parent().parent()
  let coverage = fp"{root}/formal/coverage.json"
  let recorded = coverage.read_text()?
  let subject = receipts.refreshed(root, recorded)?
  let extraction = replayed(root, "extract.sh", ["--check"])?
  let check = replayed(root, "check.sh", [])?
  let mutants = replayed(root, "mutant.sh", [])?
  if coverage.read_text()? != recorded or receipts.refreshed(root, recorded)? != subject {
    fail "a recorded file changed during the replay"
  }
  let measured = receipts.with_resources(subject, receipts.resources(check.output, extraction.seconds, check.seconds, mutants.seconds)?)?
  let _ = coverage.write_atomic(measured)?
  print "recorded the implementation proofs in formal/coverage.json"
}
