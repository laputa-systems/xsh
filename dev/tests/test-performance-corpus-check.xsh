##! Native port of dev/performance/corpus/test_check.py: the paired adapter
##! check.sh against fake compiler products. It needs XSH_LAPUTA_CORPUS, a
##! Laputa checkout, and skips with that reason when it is unset or not a Git
##! checkout. Each test builds its own shared clones of this checkout and of the
##! corpus under .work/tmp, so a mutation scenario cannot leak into the next.

const NATIVE_OUTPUT = "dev/performance/corpus/typing/native-output.stdout"
const SELECTOR = "core/tests/test-wc.xsh::test_wc_characters_and_invalid_bytes"

# The bash that stands in for the compiler's xsht, specialised by its mode.
const FAKE_XSHT = r"""#!/usr/bin/env bash
set -Eeuo pipefail
[[ ${XSH_BIN:-} == "$(dirname "$0")/xsh" ]]
[[ ${XSHT_BIN:-} == "$0" ]]
mode='MODE'
if [[ $1 == check ]]; then
  count=$(($# - 1))
  printf 'xsht check: %s files in 0.01s (thread time by stage: discover 0, load 0, check 0, lower 0)\n' "$count" >&2
  exit 0
fi
if [[ $1 == test && $2 == --exact ]]; then
  selector=$3
  if [[ $mode == zero ]]; then exit 0; fi
  if [[ $mode == wrong && $selector == core/tests/test-wc.xsh::* ]]; then selector=wrong::selector; fi
  if [[ $mode == captured && $selector == core/tests/test-wc.xsh::test_wc_characters_and_invalid_bytes ]]; then
    cat "$CAPTURED_NATIVE_OUTPUT"
  else
    printf 'running 1 tests\n%s ... ok 5ms\ntest result: ok. 1 passed; 0 failed; 0 skipped\n' "$selector"
  fi
  if [[ $mode == source-mutation ]]; then touch "$PWD/.adapter-source-mutation"; fi
  if [[ $mode == product-mutation ]]; then printf changed >> "$XSH_BIN"; fi
  exit 0
fi
exit 2
"""

type Fixture = {
  repo: Path,
  scratch: Path,
  laputa: Path,
  xsh_root: Path,
  laputa_root: Path,
  xsh_revision: Str,
  laputa_revision: Str,
}

type Products = {xsh: Path, xsht: Path}

type Run = {code: Int, stdout: Str, stderr: Str}

proc git(root: Path, args: List[Str]) [process, error] -> Result[Str, Error] {
  let result = run.capture --text git -C $root @args
  guard result.status.shell_code()? == 0 else { fail f"git {args.join(" ")} failed: {result.stderr}" }
  Ok(result.stdout.trim())
}

proc clone_source(source: Path, destination: Path) [process, error] {
  let cloned = run.capture --text git clone --shared --no-checkout $source $destination
  guard cloned.status.shell_code()? == 0 else { fail f"cannot clone {source}: {cloned.stderr}" }
  let _ = git(destination, ["checkout", "--detach", "HEAD"])?
}

# Names the Laputa checkout of this run, or skips the test with the reason it is unusable.
proc laputa_checkout() [fs, process, env, error] -> Result[Path, Error] {
  let corpus = env.get_or("XSH_LAPUTA_CORPUS", "")?
  if corpus == "" { test.skip("set XSH_LAPUTA_CORPUS to a Laputa checkout before running this test") }
  let laputa = fp"{corpus}".resolve()?
  if ! laputa.is_dir() { test.skip(f"XSH_LAPUTA_CORPUS is not a directory: {laputa}") }
  let probe = run.capture --text git -C $laputa rev-parse --show-toplevel
  if probe.status.shell_code()? != 0 { test.skip(f"XSH_LAPUTA_CORPUS is not a Git checkout: {laputa}") }
  Ok(laputa)
}

# Checks that scratch under .work/tmp is ignored, then clones both sources into it.
proc prepare(repo: Path, laputa: Path, scratch: Path) [fs, process, error] -> Result[Fixture, Error] {
  let exclude_text = git(repo, ["rev-parse", "--git-path", "info/exclude"])?
  let exclude = if exclude_text.starts_with("/") { fp"{exclude_text}" } else { fp"{repo}/{exclude_text}" }
  var patterns = [line.trim() for line in exclude.read_lines()?]
  guard ".work/" in patterns or "/.work/" in patterns else { fail f".work/ is not excluded in {exclude}" }
  let ignored = run.capture --text git -C $repo check-ignore -q --no-index .work/tmp/performance-corpus-test
  guard ignored.status.shell_code()? == 0 else { fail ".work/tmp is not ignored" }
  let xsh_root = fp"{scratch}/xsh"
  let laputa_root = fp"{scratch}/laputa"
  clone_source(repo, xsh_root)
  clone_source(laputa, laputa_root)
  Ok(
    Fixture(
      repo:,
      scratch:,
      laputa:,
      xsh_root:,
      laputa_root:,
      xsh_revision: git(xsh_root, ["rev-parse", "HEAD"])?,
      laputa_revision: git(laputa_root, ["rev-parse", "HEAD"])?,
    ),
  )
}

proc products(fixture: Fixture, mode: Str) [fs, error] -> Result[Products, Error] {
  let directory = fp"{fixture.scratch}/{mode}"
  directory.mkdir()
  let xsh = fp"{directory}/xsh"
  let xsht = fp"{directory}/xsht"
  xsh.write("#!/usr/bin/env bash\nexit 0\n", mode: 0o755)
  xsht.write(FAKE_XSHT.replace("MODE", with: mode), mode: 0o755)
  Ok(Products(xsh:, xsht:))
}

proc run_adapter(fixture: Fixture, mode: Str) [fs, process, env, error] -> Result[Run, Error] {
  let made = products(fixture, mode)?
  let adapter = fp"{fixture.repo}/dev/performance/corpus/check.sh"
  let overlay: Map[Str] = {
    CAPTURED_NATIVE_OUTPUT: f"{fixture.repo}/{NATIVE_OUTPUT}",
    XSH_BIN: "/stale/xsh",
    XSHT_BIN: "/stale/xsht",
  }
  let xsh_hash = made.xsh.read_bytes()?.sha256().hex()
  let xsht_hash = made.xsht.read_bytes()?.sha256().hex()
  let result = env (overlay) {
    cd (fixture.repo) {
      run.capture --text --timeout=600s bash $adapter $fixture.xsh_revision $fixture.laputa_revision $made.xsh \
        $made.xsht $xsh_hash $xsht_hash $fixture.xsh_root $fixture.laputa_root
    }?
  }?
  Run(code: result.status.shell_code()?, stdout: result.stdout, stderr: result.stderr)
}

# Names the checkout this test file lives in.
proc checkout_of(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  Ok(ctx.file.resolve()?.parent().parent().parent())
}

# Each scenario ports the Python test method it is named for.
proc accepts_captured_native_exact_output(fixture: Fixture) [fs, process, env, error] {
  let captured = fp"{fixture.repo}/{NATIVE_OUTPUT}".read_text()?
  assert f"{SELECTOR} ... ok " in captured
  let result = run_adapter(fixture, "captured")?
  assert result.code == 0, f"{result.stdout}{result.stderr}"
}

proc rejects_wrong_selector(fixture: Fixture) [fs, process, env, error] {
  let result = run_adapter(fixture, "wrong")?
  assert result.code != 0
}

proc rejects_zero_test_success(fixture: Fixture) [fs, process, env, error] {
  let result = run_adapter(fixture, "zero")?
  assert result.code != 0
}

proc rejects_source_mutation_during_run(fixture: Fixture) [fs, process, env, error] {
  let result = run_adapter(fixture, "source-mutation")?
  fp"{fixture.xsh_root}/.adapter-source-mutation".remove()
  assert result.code != 0
}

proc rejects_product_mutation_during_run(fixture: Fixture) [fs, process, env, error] {
  let result = run_adapter(fixture, "product-mutation")?
  assert result.code != 0
}

# The adapter keeps its scratch at one fixed path under .work/tmp, so the five
# scenarios of test_check.py share one pair of clones and run in order in one
# test: separate tests run concurrently and would overwrite each other's output.
test test_corpus_adapter { |ctx|
  test.timeout(ctx, 1800s)
  let laputa = laputa_checkout()?
  let repo = checkout_of(ctx)?
  fp"{repo}/.work/tmp".mkdir()
  let root = fs.tempdir_in(fp"{repo}/.work/tmp")?
  let fixture = prepare(repo, laputa, root.host_path()?)?
  accepts_captured_native_exact_output(fixture)
  rejects_wrong_selector(fixture)
  rejects_zero_test_success(fixture)
  rejects_source_mutation_during_run(fixture)
  rejects_product_mutation_during_run(fixture)
}
