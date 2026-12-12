##! Applies the witness correction of `dev/tests/test-lifecycle.xsh` to views of the pinned XSH
##! source: a fake `flock` helper for the Docker cleanup test.
##!
##!     xsh dev/performance/corpus/typing/apply_witness_fixture.xsh -- ROOT...
##!
##! Each `ROOT/dev/tests/test-lifecycle.xsh` must hold the pinned original or the corrected
##! text; an original is rewritten. One line per root names the file and the SHA-256 digests of
##! the original and the corrected text.

use performance.corpus.pycompat

## The pinned revision whose `dev/tests/test-lifecycle.xsh` the correction applies to.
export const REVISION = "bda41cd5d339053a7c2cc5a833d134c5b7b3cf77"

## The corrected file, relative to a view root.
export const RELATIVE = "dev/tests/test-lifecycle.xsh"

const HELPER = """proc write_fake_flock(tools: Path) [fs, error] {
  fp"{tools}/flock".write(
    "#!/bin/sh\\nexec /usr/bin/flock \\"$@\\"\\n",
    mode: 0o755,
  )
}

"""

## The pinned original and its correction: `write_fake_flock` before `write_fake_lint_tools`,
## called in the Docker cleanup test after its tools directory is made.
export pure correct(original: Str) -> Result[Str, Error] {
  let anchor = "proc write_fake_lint_tools(\n"
  return Err(pycompat.ScriptError.Assertion("")) when original.split(anchor).len() != 2

  let corrected = original.replace(anchor, with: HELPER + anchor)
  guard let start = corrected.find("test test_docker_container_failure_runs_target_ownership_cleanup ") else {
    return Err(pycompat.ScriptError.Value("subsequence not found"))
  }

  let head = corrected.byte_slice(0, length: start)
  let tail = corrected.byte_slice(start)
  let mkdir = "  tools.mkdir()\n"
  guard let at = tail.find(mkdir) else { return Ok(corrected) }
  Ok(
    head + tail.byte_slice(0, length: at) + mkdir + "  write_fake_flock(tools)\n" + tail.byte_slice(at + mkdir.byte_len()),
  )
}

## Corrects the file under each root and returns one report line per root.
export proc apply_fixture(repo: Path, roots: List[Str]) [fs, process, env, io, error] -> Result[Unit, Error] {
  let shown = cd (repo) { run.capture --bytes git show f"{REVISION}:{RELATIVE}" }?
  if ! shown.status.ok {
    return Err(
      pycompat.ScriptError.Exit(
        f"subprocess.CalledProcessError: Command '['git', 'show', '{REVISION}:{RELATIVE}']' returned non-zero exit status {shown.status.exit_code() ?? 1}.",
      ),
    )
  }

  let original = shown.stdout
  let corrected = bytes.from_text(correct(original as Str)?)
  for root in roots {
    let file = pycompat.pathlib(f"{root}/{RELATIVE}")
    let actual = pycompat.read_as_given(fp"{file}")?
    return Err(pycompat.ScriptError.Assertion(file)) when actual != original and actual != corrected
    if actual != corrected {
      fp"{file}".write(corrected)
    }

    io.write_stdout(f"{file}\t{hash.sha256(original).hex()}\t{hash.sha256(corrected).hex()}\n")
  }
}

proc execute(roots: List[Str]) [fs, process, env, error, io] {
  apply_fixture(pycompat.script_root(5)?, roots)
}

proc main(...argv: List[Str]) [fs, process, env, error, io] {
  exit pycompat.finish(execute(argv))?
}
