##! Native port of dev/performance/corpus/test_check_views.py: the frozen paired
##! view adapter check_views.sh --frozen against fake compiler products. It needs
##! XSH_LAPUTA_CORPUS, a Laputa checkout holding the pinned revision, and a Linux
##! host: the accepted view digests were recorded with Linux symlink modes. The
##! checks share one reconstruction of the accepted 1,040-edit pair, which takes
##! minutes, so they run as the scenarios of one test in the order of the Python
##! test methods; each scenario names the method it ports.

use performance.corpus.tsv

const XSH_REVISION = "bda41cd5d339053a7c2cc5a833d134c5b7b3cf77"
const LAPUTA_REVISION = "ca658ce1da9d89c55209c25268dfdf687ff4fdc6"
const CHECKPOINT = "93617191c26012d89e6cfdc2a2fc0588ee69b865"
const RETAINED_PATH = "dev/" + "consolidation/typing-corpus/retained.tsv"
const SELECTOR = "core/tests/test-wc.xsh::test_wc_characters_and_invalid_bytes"
const MISSING_INTERFACE_MODES = ["nonzero", "error", "empty", "missing", "duplicate", "malformed"]
const GUARD_MESSAGES = [
  "source checkout changed during frozen paired checking",
  "compiler product changed during frozen paired checking",
  "reduced xsh view changed during frozen paired checking",
]

# The bash that stands in for the compiler's xsht: it records its calls and
# answers the check, interface and exact test requests of the adapter.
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

# The reconstruction that every scenario shares.
type Fixture = {
  repo: Path,
  tool: Path,
  compiler: Path,
  compiler_revision: Str,
  xsh_source: Path,
  laputa_source: Path,
  xsh: Path,
  xsht: Path,
  retained: Path,
  views: Path,
  scratch: Path,
  calls: Path,
  nonproc_site: Int,
}

# What one adapter run varies. Empty text leaves a mutation switch off.
type Variant = {
  mode: Str,
  interface_mode: Str,
  retained: Path,
  views: Path,
  xsh_hash: Str,
  xsh_revision: Str,
  mutate_source: Str,
  mutate_product: Str,
  mutate_view: Str,
  umask: Str,
}

type Run = {code: Int, stdout: Str, stderr: Str}

# What a probe input keeps that appending probes must not change.
type Snapshot = {content: Bytes, mode: Int, size: Int, mtime: Int, ctime: Int, ino: Int, dev: Int}

type ProbeTarget = {project: Str, paths: List[Str]}

proc git(root: Path, args: List[Str]) [process, error] -> Result[Str, Error] {
  let result = run.capture --text git -C $root @args
  guard result.status.shell_code()? == 0 else { fail f"git {args.join(" ")} failed: {result.stderr}" }
  Ok(result.stdout.trim())
}

proc clone_source(source: Path, destination: Path, revision: Str) [process, error] {
  let cloned = run.capture --text git clone --shared --no-checkout $source $destination
  guard cloned.status.shell_code()? == 0 else { fail f"cannot clone {source}: {cloned.stderr}" }
  let _ = git(destination, ["checkout", "--detach", revision])?
}

# Extracts the archive of a revision into a directory.
proc extract(source: Path, revision: Str, destination: Path) [fs, process, error] {
  destination.mkdir()
  let result = run.capture --text bash -o pipefail -c "git -C \"$1\" archive \"$2\" | tar -xf - -C \"$3\"" bash $source $revision $destination
  guard result.status.shell_code()? == 0 else { fail f"cannot archive {revision} of {source}: {result.stderr}" }
}

# Runs one tool of the corpus with the xsh of this test.
proc corpus_tool(fixture: Fixture, script: Str, args: List[Str]) [fs, process, env, error] -> Result[Run, Error] {
  let path = fp"{fixture.repo}/dev/performance/corpus/{script}.xsh"
  let result = env ({XSH_MODULE_PATH: f"{fixture.repo}/dev"}) {
    run.capture --text --timeout=1200s $fixture.tool $path -- @args
  }?
  Run(code: result.status.shell_code()?, stdout: result.stdout, stderr: result.stderr)
}

proc require_tool(fixture: Fixture, script: Str, args: List[Str]) [fs, process, env, error] {
  let result = corpus_tool(fixture, script, args)?
  guard result.code == 0 else { fail f"{script} failed: {result.stdout}{result.stderr}" }
}

# The site column of a witness table row, with the table's classification.
type Witness = {site: Int, classification: Str}

pure column(header: List[Str], name: Str) -> Int {
  [index for index in range(header.len()) if header[index] == name][0]
}

proc witnesses(table: Str) [error] -> Result[List[Witness], Error] {
  let rows = tsv.rows(table)?
  let site = column(rows[0], "site")
  let classification = column(rows[0], "classification")
  Ok([Witness(row[site].parse_int() ?? 0, row[classification]) for row in rows[1..]])
}

proc prepare(ctx: TestContext, repo: Path, laputa: Path, scratch: Path) [fs, process, env, error] -> Result[Fixture, Error] {
  let compiler = fp"{scratch}/compiler"
  let xsh_source = fp"{scratch}/xsh-source"
  let laputa_source = fp"{scratch}/laputa-source"
  clone_source(repo, compiler, "HEAD")
  clone_source(repo, xsh_source, XSH_REVISION)
  clone_source(laputa, laputa_source, LAPUTA_REVISION)
  let compiler_revision = git(compiler, ["rev-parse", "HEAD"])?
  let exclude = fp"{compiler}/.git/info/exclude"
  exclude.write(exclude.read_text()? + "\n.work/\n")
  let products = fp"{compiler}/.work/frozen-view-adapter-products"
  products.mkdir()
  let xsh = fp"{products}/xsh"
  let xsht = fp"{products}/xsht"
  xsh.write("#!/usr/bin/env bash\nexit 0\n", mode: 0o755)
  xsht.write(FAKE_XSHT, mode: 0o755)
  let retained = fp"{scratch}/retained-1040.tsv"
  retained.write(git(repo, ["show", f"{CHECKPOINT}:{RETAINED_PATH}"])? + "\n")
  let views = fp"{scratch}/views"
  let fixture = Fixture(
    repo:, tool: ctx.xsh_bin, compiler:, compiler_revision:, xsh_source:, laputa_source:, xsh:, xsht:, retained:,
    views:, scratch:, calls: fp"{scratch}/xsht-calls", nonproc_site: 0,
  )
  prepare_views(fixture)
  let table = corpus_tool(fixture, "frozen_witnesses", [f"{scratch}/prepared"])?
  guard table.code == 0 else { fail f"frozen witnesses failed: {table.stderr}" }
  let proc_sites = [
    entry.site for entry in witnesses(table.stdout)?
    if entry.classification in ["proc-parameter-contract", "proc-return-contract"]
  ]
  let retained_sites = [row[0].parse_int() ?? 0 for row in tsv.rows(retained.read_text()?)?[1..]] |> sort()
  let nonproc = [site for site in retained_sites if site not in proc_sites]
  Ok({...fixture, nonproc_site: nonproc[0]})
}

# Reconstructs the accepted pair, validates it, and copies the four views.
proc prepare_views(fixture: Fixture) [fs, process, env, error] {
  let prepared = fp"{fixture.scratch}/prepared"
  let original = fp"{prepared}/original"
  let reduced = fp"{prepared}/reduced-1040"
  extract(fixture.xsh_source, XSH_REVISION, fp"{original}/xsh")
  extract(fixture.laputa_source, LAPUTA_REVISION, fp"{original}/laputa")
  require_tool(fixture, "typing/cohort", [f"{original}", "--reduced", f"{reduced}", "--retain", f"{fixture.retained}"])
  require_tool(fixture, "typing/apply_witness_fixture", [f"{original}/xsh", f"{reduced}/xsh"])
  require_tool(fixture, "typing/validate", [f"{original}", f"{reduced}", "--retain", f"{fixture.retained}"])
  for view in [{name: "original", root: original}, {name: "reduced", root: reduced}] {
    for project in ["xsh", "laputa"] {
      let copied = fs.copy_tree(fp"{view.root}/{project}", fp"{fixture.views}/{view.name}/{project}", parents: true, follow_symlinks: false)?
    }
  }
}

pure baseline(fixture: Fixture) -> Variant {
  Variant(
    mode: "pass",
    interface_mode: "pass",
    retained: fixture.retained,
    views: fixture.views,
    xsh_hash: "",
    xsh_revision: XSH_REVISION,
    mutate_source: "",
    mutate_product: "",
    mutate_view: "",
    umask: "022",
  )
}

proc digest_of(path: Path) [fs, error] -> Result[Str, Error] {
  Ok(path.read_bytes()?.sha256().hex())
}

# Runs check_views.sh --frozen against the fake products.
proc command(fixture: Fixture, variant: Variant) [fs, process, env, error] -> Result[Run, Error] {
  fixture.calls.remove()
  let adapter = fp"{fixture.repo}/dev/performance/corpus/check_views.sh"
  let xsh_hash = if variant.xsh_hash == "" { digest_of(fixture.xsh)? } else { variant.xsh_hash }
  let overlay: Map[Str] = {
    XSH_TOOL: f"{fixture.tool}",
    XSHT_CALLS: f"{fixture.calls}",
    XSHT_MODE: variant.mode,
    XSHT_INTERFACE_MODE: variant.interface_mode,
    XSHT_MUTATE_SOURCE: variant.mutate_source,
    XSHT_MUTATE_PRODUCT: variant.mutate_product,
    XSHT_MUTATE_VIEW: variant.mutate_view,
  }
  let result = cd (fixture.repo) {
    env (overlay) {
      run.capture --text --timeout=1200s bash -c "umask \"$1\"; shift; exec bash \"$@\"" bash $variant.umask $adapter --frozen $fixture.compiler $fixture.compiler_revision $fixture.xsh_source $variant.xsh_revision $fixture.laputa_source $LAPUTA_REVISION $fixture.xsh $fixture.xsht $xsh_hash (digest_of(fixture.xsht)?) $variant.retained $variant.views --selector xsh $SELECTOR
    }?
  }?
  Run(code: result.status.shell_code()?, stdout: result.stdout, stderr: result.stderr)
}

pure call_lines(text: Str) -> List[Str] {
  [line for line in text.split("\n") if line != ""]
}

pure interface_calls(calls: List[Str]) -> List[Str] {
  [call for call in calls if " check --compare-with " in call]
}

# The retained table without a site or with one reason changed.
proc write_retained_variant(fixture: Fixture, destination: Path, omit: Int, change_reason: Int) [fs, error] {
  let rows = tsv.rows(fixture.retained.read_text()?)?
  var kept: List[List[Str]] = [rows[0]]
  var changed = false
  for row in rows[1..] {
    let site = row[0].parse_int() ?? -1
    continue when site == omit
    if site == change_reason and !changed {
      kept += [[row[0], row[1] + " changed"]]
      changed = true
    } else {
      kept += [row]
    }
  }
  destination.write(tsv.render(kept))
}

# test_reconstructs_the_accepted_1040_pair_and_requires_one_exact_pass
proc reconstructs_the_accepted_pair(fixture: Fixture) [fs, process, env, error] {
  let result = command(fixture, {...baseline(fixture), umask: "077"})?
  assert result.code == 0, f"{result.stdout}{result.stderr}"
  let calls = call_lines(fixture.calls.read_text()?)
  assert [call for call in calls if " check " in call and " --compare-with " not in call].len() == 4
  assert [call for call in calls if " test --exact " in call].len() == 2
  let roots = "core/wc.xsh core/cut.xsh core/tr.xsh core/date.xsh core/lib/date_parse.xsh core/system-report.xsh dev/gates.xsh dev/internal.xsh dev/docker.xsh dev/main.xsh"
  let views = fixture.views
  assert interface_calls(calls) == [
    f"{views}/reduced/xsh check --compare-with {views}/original/xsh --candidate-root {views}/reduced/xsh {roots}",
    f"{views}/reduced/laputa check --compare-with {views}/original/laputa --candidate-root {views}/reduced/laputa pm/plan_json.xsh",
  ]
  assert "paired frozen corpus: 11 roots and 1 exact selectors passed in both views; interface qualification: 4 callable, 2 CLI" in result.stdout
}

proc snapshot(root: Path, targets: List[ProbeTarget]) [fs, error] -> Result[Map[Snapshot], Error] {
  var found: Map[Snapshot] = {}
  for view in ["original", "reduced"] {
    for target in targets {
      for relative in target.paths {
        let path = fp"{root}/{view}/{target.project}/{relative}"
        let stat = fs.stat(path)?
        found[f"{view}|{target.project}|{relative}"] = Snapshot(
          content: path.read_bytes()?, mode: stat.mode, size: stat.size, mtime: stat.mtime_ns,
          ctime: stat.ctime_ns, ino: stat.ino, dev: stat.dev,
        )
      }
    }
  }
  Ok(found)
}

# test_signature_probes_run_on_copies_and_leave_input_stats_unchanged
proc signature_probes_run_on_copies(fixture: Fixture) [fs, process, env, error] {
  let inputs = fp"{fixture.scratch}/signature-inputs"
  let targets = [
    ProbeTarget("xsh", ["core/wc.xsh", "core/sort.xsh", "core/awk.xsh"]),
    ProbeTarget("laputa", ["pm/generation.xsh"]),
  ]
  for view in ["original", "reduced"] {
    for target in targets {
      for relative in target.paths {
        let destination = fp"{inputs}/{view}/{target.project}/{relative}"
        destination.parent().mkdir()
        fp"{fixture.views}/{view}/{target.project}/{relative}".copy(to: destination)
        destination.chmod(0o664)
      }
    }
  }
  var inventory: List[List[Str]] = [["project", "source_commit", "path"]]
  for target in targets {
    let revision = if target.project == "xsh" { XSH_REVISION } else { LAPUTA_REVISION }
    for relative in target.paths {
      inventory += [[target.project, revision, relative]]
    }
  }
  let table = fp"{fixture.scratch}/signature-inventory.tsv"
  table.write(tsv.render(inventory))
  let before = snapshot(inputs, targets)?
  let probes = fp"{fixture.scratch}/signature-probes"
  let prepared = corpus_tool(fixture, "append_probes", [f"{table}", XSH_REVISION, LAPUTA_REVISION, f"{inputs}", f"{probes}"])?
  assert prepared.code == 0, f"{prepared.stdout}{prepared.stderr}"
  assert snapshot(inputs, targets)? == before
  for view in ["original", "reduced"] {
    for target in targets {
      let probe_root = fp"{probes}/{view}/{target.project}"
      for relative in target.paths {
        let original = before[f"{view}|{target.project}|{relative}"]
        let stat = fs.stat(fp"{probe_root}/{relative}")?
        assert fp"{probe_root}/{relative}".read_bytes()? != original.content
        assert stat.mode == original.mode
        assert stat.mtime_ns != original.mtime
      }
      fixture.calls.remove()
      let overlay: Map[Str] = {
        XSH_BIN: f"{fixture.xsh}", XSHT_BIN: f"{fixture.xsht}", XSHT_CALLS: f"{fixture.calls}", XSHT_REVEAL_TYPES: "1",
      }
      let paths = target.paths
      let checked = cd (probe_root) {
        env (overlay) { run.capture --text --timeout=30s $fixture.xsht check @paths }?
      }?
      assert checked.status.shell_code()? == 0, f"{checked.stdout}{checked.stderr}"
      let expected_notes = if target.project == "xsh" { 4 } else { 2 }
      assert checked.stderr.split("revealed type:").len() - 1 == expected_notes
      assert call_lines(fixture.calls.read_text()?) == [f"{probe_root} check {paths.join(" ")}"]
    }
  }
  assert snapshot(inputs, targets)? == before
}

# test_rejects_a_mutated_candidate_view_before_running_xsht
proc rejects_a_mutated_candidate_view(fixture: Fixture) [fs, process, env, error] {
  let path = fp"{fixture.views}/reduced/xsh/core/wc.xsh"
  let original = path.read_bytes()?
  defer { path.write(original) }
  path.write(bytes.concat([original, b"\n"]))
  let result = command(fixture, baseline(fixture))?
  assert result.code != 0, f"{result.stdout}{result.stderr}"
  assert !fixture.calls.exists()?
}

# test_rejects_wrong_product_hash_and_wrong_view_root_before_running_xsht
proc rejects_wrong_product_hash_and_view_root(fixture: Fixture) [fs, process, env, error] {
  let bad_product = command(fixture, {...baseline(fixture), xsh_hash: "0000000000000000000000000000000000000000000000000000000000000000"})?
  assert bad_product.code != 0
  assert !fixture.calls.exists()?
  let bad_root = command(fixture, {...baseline(fixture), views: fp"{fixture.scratch}/wrong-root"})?
  assert bad_root.code != 0
  assert !fixture.calls.exists()?
}

# test_rejects_a_wrong_source_revision_before_running_xsht
proc rejects_a_wrong_source_revision(fixture: Fixture) [fs, process, env, error] {
  let result = command(fixture, {...baseline(fixture), xsh_revision: "HEAD"})?
  assert result.code != 0
  assert !fixture.calls.exists()?
}

# test_rejects_nonproc_erasure_and_retained_reason_change
proc rejects_nonproc_erasure_and_reason_change(fixture: Fixture) [fs, process, env, error] {
  let erased = fp"{fixture.scratch}/retained-nonproc-erasure.tsv"
  write_retained_variant(fixture, erased, fixture.nonproc_site, -1)
  let erasure = command(fixture, {...baseline(fixture), retained: erased})?
  assert erasure.code != 0, f"{erasure.stdout}{erasure.stderr}"
  assert !fixture.calls.exists()?
  let changed = fp"{fixture.scratch}/retained-reason-change.tsv"
  write_retained_variant(fixture, changed, -1, fixture.nonproc_site)
  let revision = command(fixture, {...baseline(fixture), retained: changed})?
  assert revision.code != 0, f"{revision.stdout}{revision.stderr}"
  assert !fixture.calls.exists()?
}

# test_rejects_skipped_exact_test
proc rejects_a_skipped_exact_test(fixture: Fixture) [fs, process, env, error] {
  let result = command(fixture, {...baseline(fixture), mode: "skip"})?
  assert result.code != 0, f"{result.stdout}{result.stderr}"
  assert fixture.calls.exists()?
  assert "test --exact" in fixture.calls.read_text()?
}

# test_rejects_failed_empty_missing_duplicate_and_malformed_interface_results
proc rejects_unusable_interface_results(fixture: Fixture) [fs, process, env, error] {
  for mode in MISSING_INTERFACE_MODES {
    let result = command(fixture, {...baseline(fixture), interface_mode: mode})?
    assert result.code != 0, f"{mode}: {result.stdout}{result.stderr}"
    assert interface_calls(call_lines(fixture.calls.read_text()?)).len() == 1, mode
  }
}

# test_cleanup_runs_all_guards_after_success_and_preserves_primary_failure
proc cleanup_runs_all_guards(fixture: Fixture) [fs, process, env, error] {
  let source = fp"{fixture.compiler}/Cargo.toml"
  let product = fixture.xsh
  let view = fp"{fixture.views}/reduced/xsh/core/wc.xsh"
  let originals = [{path: source, content: source.read_bytes()?}, {path: product, content: product.read_bytes()?}, {path: view, content: view.read_bytes()?}]
  defer {
    for original in originals {
      original.path.write(original.content)
    }
  }
  let mutated = {...baseline(fixture), mutate_source: f"{source}", mutate_product: f"{product}", mutate_view: f"{view}"}
  let success = command(fixture, mutated)?
  assert success.code != 0, f"{success.stdout}{success.stderr}"
  for expected in GUARD_MESSAGES {
    assert expected in success.stderr
  }
  for original in originals {
    original.path.write(original.content)
  }
  let failure = command(fixture, {...mutated, interface_mode: "nonzero"})?
  assert failure.code == 23, f"{failure.stdout}{failure.stderr}"
  for expected in GUARD_MESSAGES {
    assert expected in failure.stderr
  }
}

test test_frozen_view_adapter { |ctx|
  test.timeout(ctx, 3600s)
  let corpus = env.get_or("XSH_LAPUTA_CORPUS", "")?
  if corpus == "" { test.skip("set XSH_LAPUTA_CORPUS to a Laputa checkout before running this test") }
  let laputa = fp"{corpus}".resolve()?
  if !laputa.is_dir() { test.skip(f"XSH_LAPUTA_CORPUS is not a directory: {laputa}") }
  if system.uname()?.sysname != "Linux" { test.skip("the accepted view digests were recorded on Linux and do not hold for the symlink modes of this host") }
  let repo = ctx.file.resolve()?.parent().parent().parent()
  fp"{repo}/.work/tmp".mkdir()
  let root = fs.tempdir_in(fp"{repo}/.work/tmp")?
  let scratch = root.host_path()?
  let fixture = prepare(ctx, repo, laputa, scratch)?
  reconstructs_the_accepted_pair(fixture)
  signature_probes_run_on_copies(fixture)
  rejects_a_mutated_candidate_view(fixture)
  rejects_wrong_product_hash_and_view_root(fixture)
  rejects_a_wrong_source_revision(fixture)
  rejects_nonproc_erasure_and_reason_change(fixture)
  rejects_a_skipped_exact_test(fixture)
  rejects_unusable_interface_results(fixture)
  cleanup_runs_all_guards(fixture)
}
