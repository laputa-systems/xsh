use performance.corpus.pycompat

# The frozen paired view adapter (`dev/performance/corpus/check_views.sh --frozen`) and its
# signature probes, run against clones of this checkout, of the pinned XSH source and of the
# Laputa checkout that `XSH_LAPUTA_CORPUS` names, with fake `xsh` and `xsht` products. Each case
# rebuilds the accepted 1,040-edit views under this checkout's `.work/tmp` with the corpus
# scripts. Without `XSH_LAPUTA_CORPUS` every case is skipped.

const XSH_REVISION = "bda41cd5d339053a7c2cc5a833d134c5b7b3cf77"
const LAPUTA_REVISION = "ca658ce1da9d89c55209c25268dfdf687ff4fdc6"
const CHECKPOINT = "93617191c26012d89e6cfdc2a2fc0588ee69b865"
const SELECTOR = "core/tests/test-wc.xsh::test_wc_characters_and_invalid_bytes"
const COMMAND_LIMIT = 600 * 1s
const PROBE_LIMIT = 60 * 1s
const SKIP_REASON = "XSH_LAPUTA_CORPUS is unset; set it to a Laputa checkout to run the frozen view adapter"

const FAKE_XSHT = r"""#!/usr/bin/env bash
set -Eeuo pipefail
[[ ${XSH_BIN:-} == "$(dirname "$0")/xsh" ]]
[[ ${XSHT_BIN:-} == "$0" ]]
printf '%s\n' "$PWD $*" >>"$XSHT_CALLS"
if [[ $1 == check && ${2:-} == --compare-with ]]; then
  if [[ -n ${XSHT_MUTATE_SOURCE:-} ]]; then printf '\n' >>"$XSHT_MUTATE_SOURCE"; fi
  if [[ -n ${XSHT_MUTATE_PRODUCT:-} ]]; then printf '\n' >>"$XSHT_MUTATE_PRODUCT"; fi
  if [[ -n ${XSHT_MUTATE_VIEW:-} ]]; then printf '\n' >>"$XSHT_MUTATE_VIEW"; fi
  case ${XSHT_INTERFACE_MODE:-pass} in
    pass) printf 'xsht check interface qualification: 2 callable, 1 CLI\n'; exit 0 ;;
    nonzero) printf 'xsht check interface qualification: 2 callable, 1 CLI\n'; exit 23 ;;
    error) printf 'xsht check interface qualification: 2 callable, 1 CLI\n'; printf 'err[check.interface-compare] rejected\n' >&2; exit 0 ;;
    empty) printf 'xsht check interface qualification: 0 callable, 0 CLI\n'; exit 0 ;;
    missing) printf 'xsht check completed\n'; exit 0 ;;
    duplicate) printf 'xsht check interface qualification: 2 callable, 1 CLI\n'; printf 'xsht check interface qualification: 2 callable, 1 CLI\n'; exit 0 ;;
    malformed) printf 'xsht check interface qualification: many callable, 1 CLI\n'; exit 0 ;;
  esac
  exit 2
fi
if [[ $1 == check ]]; then
  count=$(($# - 1))
  printf 'xsht check: %s files in 0.01s (thread time by stage: check 0.001, lower 0.001)\n' "$count" >&2
  if [[ ${XSHT_REVEAL_TYPES:-} == 1 ]]; then
    for path in "${@:2}"; do
      notes=$(awk '/reveal_type\(/ { count++ } END { print count + 0 }' "$path")
      for ((index = 0; index < notes; index++)); do printf 'revealed type: probe\n' >&2; done
    done
  fi
  exit 0
fi
if [[ $1 == test && $2 == --exact ]]; then
  if [[ ${XSHT_MODE:-pass} == skip ]]; then
    printf 'running 1 tests\n%s ... ignored\ntest result: ok. 0 passed; 0 failed; 1 skipped\n' "$3"
  else
    printf 'running 1 tests\n%s ... ok 5ms\ntest result: ok. 1 passed; 0 failed; 0 skipped\n' "$3"
  fi
  exit 0
fi
exit 2
"""

type Fixture = {
  repo: Path,
  scratch: Path,
  compiler_source: Path,
  compiler_revision: Str,
  xsh_source: Path,
  laputa_source: Path,
  xsh: Path,
  xsht: Path,
  retained: Path,
  views: Path,
  calls: Path,
}

# What one adapter run changes from the passing defaults.
type Options = {
  mode: Str,
  interface_mode: Str,
  retained: Path?,
  views: Path?,
  xsh_hash: Str?,
  xsh_revision: Str?,
  mutate_source: Path?,
  mutate_product: Path?,
  mutate_view: Path?,
  umask: Str?,
}

type Outcome = {status: Int, stdout: Str, stderr: Str}

type Target = {project: Str, paths: List[Str]}

type Snapshot = {data: Bytes, mode: Int, size: Int, mtime_ns: Int, ctime_ns: Int, ino: Int, dev: Int}

pure defaults() -> Options {
  Options(
    mode: "pass",
    interface_mode: "pass",
    retained: null,
    views: null,
    xsh_hash: null,
    xsh_revision: null,
    mutate_source: null,
    mutate_product: null,
    mutate_view: null,
    umask: null,
  )
}

# The Laputa checkout that `XSH_LAPUTA_CORPUS` names, or null when the variable is unset or empty.
proc laputa_checkout() [env, fs, error] -> Result[Path?, Error] {
  let value = env.get_or("XSH_LAPUTA_CORPUS", "")?
  return Ok(null) when value.is_empty()

  let root = fp"{value}".resolve()?
  fail f"XSH_LAPUTA_CORPUS is not a directory: {root}" unless root.is_dir() ?? false
  Ok(root)
}

proc git_text(root: Path, ...args: List[Str]) [process, error] -> Result[Str, Error] {
  let done = run.capture --text git -C $root $args
  fail f"git {args.join(" ")} failed in {root}: {done.stderr}" unless done.status.ok
  Ok(done.stdout.trim())
}

proc clone_source(source: Path, destination: Path, revision: Str) [process, error] -> Result[Path, Error] {
  let cloned = run.capture --text git clone --shared --no-checkout $source $destination
  fail f"cannot clone {source}: {cloned.stderr}" unless cloned.status.ok
  let checked = run.capture --text git -C $destination checkout --detach $revision
  fail f"cannot check out {revision} in {destination}: {checked.stderr}" unless checked.status.ok
  Ok(destination)
}

proc corpus_script(ctx: TestContext, script: Str, ...args: List[Str]) [process, error] -> Result[Str, Error] {
  let entry = fp"{ctx.core_dir.parent()}/dev/performance/corpus/{script}"
  let done = run.capture --text $ctx.xsh_bin $entry -- $args
  fail f"{script} failed: {done.stderr}" unless done.status.ok
  Ok(done.stdout)
}

# Extracts `revision` of `source` with the modes the umask allows, as the adapter does, so that a
# run as root sees the same modes as any other.
proc extract(source: Path, revision: Str, destination: Path) [fs, process, error] {
  destination.mkdir()
  let done = run.capture --text bash -c "set -o pipefail; git -C \"$1\" archive \"$2\" | tar --no-same-permissions -x -C \"$3\"" bash $source $revision $destination
  fail f"cannot extract {revision} from {source}: {done.stderr}" unless done.status.ok
}

# The pinned original views, their accepted 1,040-edit reduction and copies of both under
# `views`, built as the Python tests built them.
proc prepare_views(ctx: TestContext, scratch: Path, xsh_source: Path, laputa_source: Path, retained: Path, views: Path) [fs, process, error] {
  let original = fp"{scratch}/prepared/original"
  let reduced = fp"{scratch}/prepared/reduced-1040"
  extract(xsh_source, XSH_REVISION, fp"{original}/xsh")
  extract(laputa_source, LAPUTA_REVISION, fp"{original}/laputa")
  let _ = corpus_script(ctx, "typing/cohort.xsh", original.display(), "--reduced", reduced.display(), "--retain", retained.display())?
  let _ = corpus_script(ctx, "typing/apply_witness_fixture.xsh", f"{original}/xsh", f"{reduced}/xsh")?
  let _ = corpus_script(ctx, "typing/validate.xsh", original.display(), reduced.display(), "--retain", retained.display())?
  views.mkdir()
  for {view, source} in [{view: "original", source: original}, {view: "reduced", source: reduced}] {
    for project in ["xsh", "laputa"] {
      let _ = fs.copy_tree(fp"{source}/{project}", fp"{views}/{view}/{project}")?
    }
  }
}

proc remove_scratch(scratch: Path) [fs] {
  let _ = scratch.remove()
}

proc fixture(ctx: TestContext, laputa: Path) [fs, env, process, error] -> Result[Fixture, Error] {
  # Each adapter run rebuilds both views and checks them twice.
  test.timeout(ctx, 900s)
  let repo = ctx.core_dir.parent()
  let scratch = pycompat.make_temp_dir(fp"{repo}/.work/tmp", "frozen-view-adapter-")?
  let compiler_source = clone_source(repo, fp"{scratch}/compiler", "HEAD")?
  let xsh_source = clone_source(repo, fp"{scratch}/xsh-source", XSH_REVISION)?
  let laputa_source = clone_source(laputa, fp"{scratch}/laputa-source", LAPUTA_REVISION)?
  let exclude_text = git_text(compiler_source, "rev-parse", "--git-path", "info/exclude")?
  let exclude = if exclude_text.starts_with("/") { fp"{exclude_text}" } else { fp"{compiler_source}/{exclude_text}" }
  exclude.write(exclude.read_text()? + "\n.work/\n")
  let products = fp"{compiler_source}/.work/frozen-view-adapter-products"
  products.mkdir()
  let xsh = fp"{products}/xsh"
  let xsht = fp"{products}/xsht"
  xsh.write("#!/usr/bin/env bash\nexit 0\n", mode: 0o755)
  xsht.write(FAKE_XSHT, mode: 0o755)
  let retained = fp"{scratch}/retained-1040.tsv"
  retained.write(git_text(repo, "show", f"{CHECKPOINT}:dev/" + "consolidation/typing-corpus/retained.tsv")? + "\n")
  let views = fp"{scratch}/views"
  prepare_views(ctx, scratch, xsh_source, laputa_source, retained, views)
  Ok(
    Fixture(
      repo:,
      scratch:,
      compiler_source:,
      compiler_revision: git_text(compiler_source, "rev-parse", "HEAD")?,
      xsh_source:,
      laputa_source:,
      xsh:,
      xsht:,
      retained:,
      views:,
      calls: fp"{scratch}/xsht-calls",
    ),
  )
}

# Runs the frozen adapter from the checkout with the fake products and `options`.
proc command(setup: Fixture, options: Options) [fs, env, process, time, error] -> Result[Outcome, Error] {
  let _ = setup.calls.remove()
  var environment = [
    f"XSHT_CALLS={setup.calls}",
    f"XSHT_MODE={options.mode}",
    f"XSHT_INTERFACE_MODE={options.interface_mode}",
  ]
  if let source = options.mutate_source {
    environment += [f"XSHT_MUTATE_SOURCE={source}"]
  }

  if let product = options.mutate_product {
    environment += [f"XSHT_MUTATE_PRODUCT={product}"]
  }

  if let view = options.mutate_view {
    environment += [f"XSHT_MUTATE_VIEW={view}"]
  }

  let arguments = [
    f"{setup.repo}/dev/performance/corpus/check_views.sh",
    "--frozen",
    setup.compiler_source.display(),
    setup.compiler_revision,
    setup.xsh_source.display(),
    options.xsh_revision ?? XSH_REVISION,
    setup.laputa_source.display(),
    LAPUTA_REVISION,
    setup.xsh.display(),
    setup.xsht.display(),
    options.xsh_hash ?? hash.sha256(setup.xsh.read_bytes()?).hex(),
    hash.sha256(setup.xsht.read_bytes()?).hex(),
    (options.retained ?? setup.retained).display(),
    (options.views ?? setup.views).display(),
    "--selector",
    "xsh",
    SELECTOR,
  ]
  let mask = options.umask ?? "022"
  let done = cd (setup.repo) {
    run.capture --text --timeout=COMMAND_LIMIT env $environment bash -c "umask \"$1\"; shift; exec bash \"$@\"" bash $mask $arguments
  }?
  Ok(Outcome(status: done.status.exit_code() ?? -1, stdout: done.stdout, stderr: done.stderr))
}

proc calls_text(setup: Fixture) [fs, error] -> Result[Str, Error] {
  setup.calls.read_text()
}

proc call_lines(setup: Fixture) [fs, error] -> Result[List[Str], Error] {
  let text = setup.calls.read_text()?
  Ok([line for line in text.split("\n") if ! line.is_empty()])
}

# The retained table without the row of `omit`, or with ` changed` appended to the reason of
# `change_reason`, written as `csv.DictWriter` wrote it.
proc write_retained_variant(setup: Fixture, destination: Path, omit: Int?, change_reason: Int?) [fs, error] {
  let text = setup.retained.read_text()?
  let header = pycompat.tsv_rows(text)?[0]
  var changed = false
  var lines = [pycompat.tsv_line(header)]
  for record in pycompat.tsv_records(text)? {
    let site = pycompat.py_int(pycompat.field(record, "site"))?
    continue when site == omit
    var fields = [record.get(name) ?? "" for name in header]
    if site == change_reason and ! changed {
      fields = [if header[index] == "reason" { fields[index] + " changed" } else { fields[index] } for index in range(header.len())]
      changed = true
    }

    lines += [pycompat.tsv_line(fields)]
  }

  destination.write(lines.join(""))
}

# The lowest retained site that the frozen witnesses do not classify as a proc contract.
proc nonproc_retained_site(ctx: TestContext, setup: Fixture) [fs, process, error] -> Result[Int, Error] {
  let witnesses = corpus_script(ctx, "frozen_witnesses.xsh", f"{setup.scratch}/prepared")?
  let proc_sites = [
    pycompat.field(row, "site")
    for row in pycompat.tsv_records(witnesses)?
    if pycompat.field(row, "classification") in ["proc-parameter-contract", "proc-return-contract"]
  ]
  var lowest = null
  for row in pycompat.tsv_records(setup.retained.read_text()?)? {
    let site = pycompat.py_int(pycompat.field(row, "site"))?
    continue when f"{site}" in proc_sites
    lowest = site when lowest == null or site < lowest
  }

  guard let found = lowest else { fail "every retained site is a proc contract" }
  Ok(found)
}

test test_reconstructs_the_accepted_1040_pair_and_requires_one_exact_pass { |ctx|
  guard let laputa = laputa_checkout()? else {
    test.skip(SKIP_REASON)
    return
  }

  let setup = fixture(ctx, laputa)?
  defer remove_scratch(setup.scratch)
  let result = command(setup, {...defaults(), umask: "077"})?
  assert result.status == 0, result.stdout + result.stderr
  let calls = call_lines(setup)?
  assert [call for call in calls if " check " in call and " --compare-with " not in call].len() == 4
  assert [call for call in calls if " test --exact " in call].len() == 2
  let xsh_roots = [
    "core/wc.xsh", "core/cut.xsh", "core/tr.xsh", "core/date.xsh", "core/lib/date_parse.xsh",
    "core/system-report.xsh", "dev/gates.xsh", "dev/internal.xsh", "dev/docker.xsh", "dev/main.xsh",
  ]
  let interface_calls = [call for call in calls if " check --compare-with " in call]
  let views = setup.views
  assert interface_calls == [
    f"{views}/reduced/xsh check --compare-with {views}/original/xsh --candidate-root {views}/reduced/xsh {xsh_roots.join(" ")}",
    f"{views}/reduced/laputa check --compare-with {views}/original/laputa --candidate-root {views}/reduced/laputa pm/plan_json.xsh",
  ], interface_calls.join("\n")
  assert "paired frozen corpus: 11 roots and 1 exact selectors passed in both views; interface qualification: 4 callable, 2 CLI" in result.stdout, result.stdout
}

proc snapshot(root: Path, targets: List[Target]) [fs, error] -> Result[Map[Snapshot], Error] {
  var found: Map[Snapshot] = {}
  for view in ["original", "reduced"] {
    for target in targets {
      for relative in target.paths {
        let file = fp"{root}/{view}/{target.project}/{relative}"
        let meta = fs.stat(file, follow_symlinks: true)?
        found[f"{view}/{target.project}/{relative}"] = Snapshot(
          data: file.read_bytes()?,
          mode: meta.mode,
          size: meta.size,
          mtime_ns: meta.mtime_ns,
          ctime_ns: meta.ctime_ns,
          ino: meta.ino,
          dev: meta.dev,
        )
      }
    }
  }

  Ok(found)
}

test test_signature_probes_run_on_copies_and_leave_input_stats_unchanged { |ctx|
  guard let laputa = laputa_checkout()? else {
    test.skip(SKIP_REASON)
    return
  }

  let setup = fixture(ctx, laputa)?
  defer remove_scratch(setup.scratch)
  let inputs = fp"{setup.scratch}/signature-inputs"
  let targets = [
    Target("xsh", ["core/wc.xsh", "core/sort.xsh", "core/awk.xsh"]),
    Target("laputa", ["pm/generation.xsh"]),
  ]
  for view in ["original", "reduced"] {
    for target in targets {
      for relative in target.paths {
        let destination = fp"{inputs}/{view}/{target.project}/{relative}"
        destination.parent().mkdir()
        destination.write(fp"{setup.views}/{view}/{target.project}/{relative}".read_bytes()?, mode: 0o664)
        destination.chmod(0o664)
      }
    }
  }

  let inventory = fp"{setup.scratch}/signature-inventory.tsv"
  var rows = ["project\tsource_commit\tpath\n"]
  for target in targets {
    let revision = if target.project == "xsh" { XSH_REVISION } else { LAPUTA_REVISION }
    for relative in target.paths {
      rows += [f"{target.project}\t{revision}\t{relative}\n"]
    }
  }

  inventory.write(rows.join(""))
  let before = snapshot(inputs, targets)?
  let probe_views = fp"{setup.scratch}/signature-probes"
  let entry = fp"{setup.repo}/dev/performance/corpus/append_probes.xsh"
  let prepared = cd (setup.repo) {
    run.capture --text --timeout=PROBE_LIMIT $ctx.xsh_bin $entry -- $inventory $XSH_REVISION $LAPUTA_REVISION $inputs $probe_views
  }?
  assert prepared.status.ok, prepared.stdout + prepared.stderr
  assert snapshot(inputs, targets)? == before
  for view in ["original", "reduced"] {
    for target in targets {
      let probe_root = fp"{probe_views}/{view}/{target.project}"
      for relative in target.paths {
        let probe_path = fp"{probe_root}/{relative}"
        let original = before.get(f"{view}/{target.project}/{relative}")?
        let meta = fs.stat(probe_path, follow_symlinks: true)?
        assert probe_path.read_bytes()? != original.data
        assert meta.mode == original.mode
        assert meta.mtime_ns != original.mtime_ns
      }

      let _ = setup.calls.remove()
      let checked = cd (probe_root) {
        run.capture --text --timeout=PROBE_LIMIT env f"XSH_BIN={setup.xsh}" f"XSHT_BIN={setup.xsht}" \
          f"XSHT_CALLS={setup.calls}" XSHT_REVEAL_TYPES=1 $setup.xsht check $target.paths
      }?
      assert checked.status.ok, checked.stdout + checked.stderr
      let expected_notes = if target.project == "xsh" { 4 } else { 2 }
      let notes = checked.stderr.split("revealed type:").len() - 1
      assert notes == expected_notes, checked.stderr
      assert call_lines(setup)? == [f"{probe_root} check {target.paths.join(" ")}"]
    }
  }

  assert snapshot(inputs, targets)? == before
}

test test_rejects_a_mutated_candidate_view_before_running_xsht { |ctx|
  guard let laputa = laputa_checkout()? else {
    test.skip(SKIP_REASON)
    return
  }

  let setup = fixture(ctx, laputa)?
  defer remove_scratch(setup.scratch)
  let file = fp"{setup.views}/reduced/xsh/core/wc.xsh"
  file.write(bytes.concat([file.read_bytes()?, b"\n"]))
  let result = command(setup, defaults())?
  assert result.status != 0, result.stdout + result.stderr
  assert ! (setup.calls.exists() ?? false)
}

test test_rejects_wrong_product_hash_and_wrong_view_root_before_running_xsht { |ctx|
  guard let laputa = laputa_checkout()? else {
    test.skip(SKIP_REASON)
    return
  }

  let setup = fixture(ctx, laputa)?
  defer remove_scratch(setup.scratch)
  let bad_product = command(setup, {...defaults(), xsh_hash: ["0" for _ in range(64)].join("")})?
  assert bad_product.status != 0
  assert ! (setup.calls.exists() ?? false)
  let bad_root = command(setup, {...defaults(), views: fp"{setup.scratch}/wrong-root"})?
  assert bad_root.status != 0
  assert ! (setup.calls.exists() ?? false)
}

test test_rejects_a_wrong_source_revision_before_running_xsht { |ctx|
  guard let laputa = laputa_checkout()? else {
    test.skip(SKIP_REASON)
    return
  }

  let setup = fixture(ctx, laputa)?
  defer remove_scratch(setup.scratch)
  let result = command(setup, {...defaults(), xsh_revision: "HEAD"})?
  assert result.status != 0
  assert ! (setup.calls.exists() ?? false)
}

test test_rejects_nonproc_erasure_and_retained_reason_change { |ctx|
  guard let laputa = laputa_checkout()? else {
    test.skip(SKIP_REASON)
    return
  }

  let setup = fixture(ctx, laputa)?
  defer remove_scratch(setup.scratch)
  let site = nonproc_retained_site(ctx, setup)?
  let erased = fp"{setup.scratch}/retained-nonproc-erasure.tsv"
  write_retained_variant(setup, erased, site, null)
  let first = command(setup, {...defaults(), retained: erased})?
  assert first.status != 0, first.stdout + first.stderr
  assert ! (setup.calls.exists() ?? false)

  let changed = fp"{setup.scratch}/retained-reason-change.tsv"
  write_retained_variant(setup, changed, null, site)
  let second = command(setup, {...defaults(), retained: changed})?
  assert second.status != 0, second.stdout + second.stderr
  assert ! (setup.calls.exists() ?? false)
}

test test_rejects_skipped_exact_test { |ctx|
  guard let laputa = laputa_checkout()? else {
    test.skip(SKIP_REASON)
    return
  }

  let setup = fixture(ctx, laputa)?
  defer remove_scratch(setup.scratch)
  let result = command(setup, {...defaults(), mode: "skip"})?
  assert result.status != 0, result.stdout + result.stderr
  assert setup.calls.exists() ?? false
  assert "test --exact" in calls_text(setup)?
}

test test_rejects_failed_empty_missing_duplicate_and_malformed_interface_results { |ctx|
  guard let laputa = laputa_checkout()? else {
    test.skip(SKIP_REASON)
    return
  }

  let setup = fixture(ctx, laputa)?
  defer remove_scratch(setup.scratch)
  for mode in ["nonzero", "error", "empty", "missing", "duplicate", "malformed"] {
    let result = command(setup, {...defaults(), interface_mode: mode})?
    assert result.status != 0, f"{mode}: {result.stdout}{result.stderr}"
    let interface_calls = [call for call in call_lines(setup)? if " check --compare-with " in call]
    assert interface_calls.len() == 1, mode
  }
}

test test_cleanup_runs_all_guards_after_success_and_preserves_primary_failure { |ctx|
  guard let laputa = laputa_checkout()? else {
    test.skip(SKIP_REASON)
    return
  }

  let setup = fixture(ctx, laputa)?
  defer remove_scratch(setup.scratch)
  let source = fp"{setup.compiler_source}/Cargo.toml"
  let product = setup.xsh
  let view = fp"{setup.views}/reduced/xsh/core/wc.xsh"
  let saved = [source.read_bytes()?, product.read_bytes()?, view.read_bytes()?]
  let mutated = Options(
    mode: "pass",
    interface_mode: "pass",
    retained: null,
    views: null,
    xsh_hash: null,
    xsh_revision: null,
    mutate_source: source,
    mutate_product: product,
    mutate_view: view,
    umask: null,
  )
  let expected = [
    "source checkout changed during frozen paired checking",
    "compiler product changed during frozen paired checking",
    "reduced xsh view changed during frozen paired checking",
  ]
  let first = command(setup, mutated)?
  assert first.status != 0, first.stdout + first.stderr
  for line in expected {
    assert line in first.stderr, first.stderr
  }

  source.write(saved[0])
  product.write(saved[1])
  view.write(saved[2])
  let second = command(setup, {...mutated, interface_mode: "nonzero"})?
  assert second.status == 23, second.stdout + second.stderr
  for line in expected {
    assert line in second.stderr, second.stderr
  }
}
