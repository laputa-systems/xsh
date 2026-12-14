##! Writes the corrected lifecycle test fixture into frozen source views:
##!
##!     xsh dev/performance/corpus/typing/apply_witness_fixture.xsh -- VIEW...
##!
##! Each `VIEW` holds `dev/tests/test-lifecycle.xsh` as it was at the frozen
##! XSH revision. The tool adds a fake `flock` writer and a call to it in the
##! Docker cleanup test, replaces the file when it is still the original, and
##! leaves a file that already holds the correction. It prints each path with the
##! SHA-256 of the original and of the corrected file, and exits 1 when a file
##! is neither. This is the port of `apply_witness_fixture.py`.

# The file of the view that the fixture corrects.
const RELATIVE = "dev/tests/test-lifecycle.xsh"

# The XSH revision whose copy of the file is the original.
const REVISION = "bda41cd5d339053a7c2cc5a833d134c5b7b3cf77"

# The writer of the fake `flock` that is inserted before the lint tools writer.
const HELPER = r"""proc write_fake_flock(tools: Path) [fs, error] {
  fp"{tools}/flock".write(
    "#!/bin/sh\nexec /usr/bin/flock \"$@\"\n",
    mode: 0o755,
  )
}

"""

const ANCHOR = "proc write_fake_lint_tools(\n"
const TEST = "test test_docker_container_failure_runs_target_ownership_cleanup "
const MKDIR = "  tools.mkdir()\n"

# The text on both sides of a first occurrence.
type Split = {before: Str, after: Str}

# The original fixture file and the corrected one.
type Fixture = {original: Str, corrected: Str}

# The text before the first occurrence of `needle`, the text after it, or null.
pure split_first(text: Str, needle: Str) -> Split? {
  guard let at = text.find(needle) else { return null }
  Split(before: text.byte_slice(0, length: at), after: text.byte_slice(at + needle.byte_len()))
}

# The original file at the frozen revision, and its corrected form.
proc fixture(repo: Path) [process, env, error] -> Result[Fixture, Error] {
  let object = f"{REVISION}:{RELATIVE}"
  let original = run.text git -C $repo show $object
  guard original.split(ANCHOR).len() == 2 else { fail f"{RELATIVE} does not hold exactly one {ANCHOR.trim()}" }
  let anchored = original.replace(ANCHOR, with: HELPER + ANCHOR)
  guard let marked = split_first(anchored, TEST) else { fail f"{RELATIVE} has no {TEST.trim()}" }
  let rest = marked.after
  let corrected = if let parts = split_first(rest, MKDIR) {
    marked.before + TEST + parts.before + MKDIR + "  write_fake_flock(tools)\n" + parts.after
  } else {
    anchored
  }
  Fixture(original:, corrected:)
}

proc apply(repo: Path, views: List[Str]) [fs, process, env, io, error] {
  let both = fixture(repo)?
  let original_digest = bytes.from_text(both.original).sha256().hex()
  let corrected_digest = bytes.from_text(both.corrected).sha256().hex()
  for view in views {
    let path = fp"{fp"{view}".normalize()}/{RELATIVE}"
    let actual = path.read_text()?
    guard actual == both.original or actual == both.corrected else { fail f"{path}" }
    if actual != both.corrected {
      path.write(both.corrected)
    }
    print f"{path}\t{original_digest}\t{corrected_digest}"
  }
}

let repo = process.script_path()?.resolve()?.parent().parent().parent().parent().parent()
let finished = try { apply(repo, args)? }
if let Err(failure) = finished {
  eprint f"apply_witness_fixture.xsh: {failure.message}"
  exit 1
}
