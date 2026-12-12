# The practical corpus adapter (`dev/performance/corpus/check.sh`), run against clones of this
# checkout and of the Laputa checkout that `XSH_LAPUTA_CORPUS` names, with fake `xsh` and
# `xsht` products whose exact-test output each case chooses. Without `XSH_LAPUTA_CORPUS`
# every case is skipped.

const NATIVE_OUTPUT = "dev/performance/corpus/typing/native-output.stdout"

const FAKE_XSHT = r"""#!/usr/bin/env bash
set -Eeuo pipefail
[[ ${XSH_BIN:-} == "$(dirname "$0")/xsh" ]]
[[ ${XSHT_BIN:-} == "$0" ]]
mode=@MODE@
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

type Sources = {repo: Path, base: Path, xsh_root: Path, laputa_root: Path, xsh_revision: Str, laputa_revision: Str}

type Outcome = {status: Int, output: Str}

# The Laputa checkout that `XSH_LAPUTA_CORPUS` names, or null when the variable is unset or empty.
proc laputa_checkout() [env, fs, process, error] -> Result[Path?, Error] {
  let value = env.get_or("XSH_LAPUTA_CORPUS", "")?
  return Ok(null) when value.is_empty()

  let root = fp"{value}".resolve()?
  fail f"XSH_LAPUTA_CORPUS is not a directory: {root}" unless root.is_dir() ?? false
  let probe = run.capture --text git -C $root rev-parse --show-toplevel
  fail f"XSH_LAPUTA_CORPUS is not a Git checkout: {root}" unless probe.status.ok
  Ok(root)
}

proc git_text(root: Path, ...args: List[Str]) [process, error] -> Result[Str, Error] {
  let done = run.capture --text git -C $root $args
  fail f"git {args.join(" ")} failed in {root}: {done.stderr}" unless done.status.ok
  Ok(done.stdout.trim())
}

proc clone_source(source: Path, destination: Path) [process, error] {
  let cloned = run.capture --text git clone --shared --no-checkout $source $destination
  fail f"cannot clone {source}: {cloned.stderr}" unless cloned.status.ok
  let checked = run.capture --text git -C $destination checkout --detach HEAD
  fail f"cannot check out {destination}: {checked.stderr}" unless checked.status.ok
}

# Clones of this checkout and of the Laputa checkout, after the checks the adapter makes on
# `.work/` before it creates scratch.
proc sources(ctx: TestContext, name: Str, laputa: Path) [fs, process, error] -> Result[Sources, Error] {
  let repo = ctx.core_dir.parent()
  let exclude_text = git_text(repo, "rev-parse", "--git-path", "info/exclude")?
  let exclude = if exclude_text.starts_with("/") { fp"{exclude_text}" } else { fp"{repo}/{exclude_text}" }
  let patterns = [line.trim() for line in exclude.read_text()?.split("\n") if ! line.trim().is_empty() and ! line.trim().starts_with("#")]
  assert ".work/" in patterns or "/.work/" in patterns, f".work/ is not excluded in {exclude}"
  let ignored = run.capture --text git -C $repo check-ignore -q --no-index .work/tmp/performance-corpus-test
  assert ignored.status.ok, ".work/tmp is not ignored"

  let base = test.temp_dir(ctx, name:)?
  let xsh_root = fp"{base}/xsh"
  let laputa_root = fp"{base}/laputa"
  clone_source(repo, xsh_root)
  clone_source(laputa, laputa_root)
  Ok(
    Sources(
      repo:,
      base:,
      xsh_root:,
      laputa_root:,
      xsh_revision: git_text(xsh_root, "rev-parse", "HEAD")?,
      laputa_revision: git_text(laputa_root, "rev-parse", "HEAD")?,
    ),
  )
}

# Runs the adapter with fake products in `mode`, as the Python tests ran it: from the checkout,
# with stale `XSH_BIN` and `XSHT_BIN` that the adapter must replace, one run at a time.
proc run_adapter(setup: Sources, mode: Str) [fs, process, env, error] -> Result[Outcome, Error] {
  let products = fp"{setup.base}/{mode}"
  products.mkdir()
  let xsh = fp"{products}/xsh"
  let xsht = fp"{products}/xsht"
  xsh.write("#!/usr/bin/env bash\nexit 0\n", mode: 0o755)
  xsht.write(FAKE_XSHT.replace("@MODE@", with: f"'{mode}'"), mode: 0o755)
  let script = fp"{setup.repo}/dev/performance/corpus/check.sh"
  let xsh_sha = hash.sha256(xsh.read_bytes()?).hex()
  let xsht_sha = hash.sha256(xsht.read_bytes()?).hex()
  # The adapter keeps its scratch in one fixed directory of the checkout, so runs take turns.
  let lock = fp"{setup.repo}/.work/tmp/performance-corpus.test-lock"
  lock.parent().mkdir()
  let done = cd (setup.repo) {
    run.capture --text flock $lock env f"CAPTURED_NATIVE_OUTPUT={setup.repo}/{NATIVE_OUTPUT}" XSH_BIN=/stale/xsh XSHT_BIN=/stale/xsht \
      bash $script $setup.xsh_revision $setup.laputa_revision $xsh $xsht $xsh_sha $xsht_sha $setup.xsh_root $setup.laputa_root
  }?
  Ok(Outcome(done.status.exit_code() ?? -1, done.stdout + done.stderr))
}

proc case_outcome(ctx: TestContext, mode: Str) [env, fs, process, error] -> Result[Outcome?, Error] {
  guard let laputa = laputa_checkout()? else {
    test.skip("XSH_LAPUTA_CORPUS is unset; set it to a Laputa checkout to run the corpus adapter")
    return Ok(null)
  }

  let setup = sources(ctx, f"corpus-check-{mode}", laputa)?
  Ok(run_adapter(setup, mode)?)
}

test test_accepts_captured_native_exact_output { |ctx|
  let captured = fp"{ctx.core_dir.parent()}/{NATIVE_OUTPUT}".read_text()?
  assert "core/tests/test-wc.xsh::test_wc_characters_and_invalid_bytes ... ok " in captured
  guard let result = case_outcome(ctx, "captured")? else { return }
  assert result.status == 0, result.output
}

test test_rejects_wrong_selector { |ctx|
  guard let result = case_outcome(ctx, "wrong")? else { return }
  assert result.status != 0, result.output
}

test test_rejects_zero_test_success { |ctx|
  guard let result = case_outcome(ctx, "zero")? else { return }
  assert result.status != 0, result.output
}

test test_rejects_source_mutation_during_run { |ctx|
  guard let result = case_outcome(ctx, "source-mutation")? else { return }
  assert result.status != 0, result.output
}

test test_rejects_product_mutation_during_run { |ctx|
  guard let result = case_outcome(ctx, "product-mutation")? else { return }
  assert result.status != 0, result.output
}
