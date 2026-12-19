##! Times XSH builds for one codegen arm across the build scenarios of the
##! selective LTO comparison. Run it inside the caller's CPU reservation:
##!
##!     xsh dev/performance/build_matrix.xsh -- --arm ARM --work DIR --json OUT \
##!         [--scenario NAME]... [--forge FORGE] [--forge-backend BACKEND]
##!
##! Every scenario builds `-p xsh -p xsht` for `x86_64-unknown-linux-musl` in its
##! own clone of this checkout's HEAD under `--work`, so uncommitted changes
##! are not measured and the checkout is never edited. LLVM arms run Cargo with
##! kache disabled except in `fresh`; Forge arms run `--no-store` except in
##! `fresh`, which fills a private store under `--work`.
##!
##! - `clean`: an empty target directory.
##! - `noop`: the same build again, three times.
##! - `leaf`: after `noop`, a string edited in `xsht`.
##! - `core`: after `leaf`, a string edited in the runtime evaluator.
##! - `fresh`: one clone fills the cache, a second clone is timed.
##! - `concurrent`: two clean builds of two clones at once.
##!
##! Each sample appends one JSON line to `--json` with its wall and CPU
##! seconds (the build's whole process tree) and the one-minute load average
##! before and after it. The `clean` scenario also copies the products to
##! `DIR/products/ARM` and records their sizes. A failed build stops the run.

use performance.cli_options as options
use performance.measure

## One compared build configuration.
export type Arm = {name: Str, codegen: Str, profile: Str, overlay: Map[Str]}

## One timed sample.
export type Sample = {
  arm: Str,
  scenario: Str,
  sample: Int,
  wall_s: Float,
  cpu_s: Float,
  load_before: Float,
  load_after: Float,
  xsh_bytes: Int?,
  xsht_bytes: Int?,
}

type Edit = {file: Str, anchor: Str}

export const TARGET = "x86_64-unknown-linux-musl"
export const SCENARIOS = ["clean", "noop", "leaf", "core", "fresh", "concurrent"]

const leaf_edit = Edit(file: "crates/xsht/src/app.rs", anchor: "help metadata must cover every parsed command")
const core_edit = Edit(file: "src/runtime/eval.rs", anchor: "binding namespace lease overflow")
const build_timeout = 3h

## Crates that arm H keeps as Forge native objects while the rest of the
## program goes through Forge's whole-program optimization.
const forge_native_crates = "xsh_net,rustls,hickory_proto,h2,hyper,oxish_client,oxish_proto,graviola,xsh_archive,lzma_rust2,tar,idna"

## The arms this harness builds. H needs a Forge build with selective
## whole-program optimization, given as `--forge` and `--forge-backend`.
export pure arms() -> Map[Arm] {
  {
    A: Arm(name: "A", codegen: "llvm", profile: "verification", overlay: {}),
    B: Arm(name: "B", codegen: "llvm", profile: "release", overlay: {}),
    C: Arm(name: "C", codegen: "llvm", profile: "dist", overlay: {}),
    D: Arm(name: "D", codegen: "llvm", profile: "release", overlay: {CARGO_PROFILE_RELEASE_LTO: "false"}),
    E: Arm(name: "E", codegen: "llvm", profile: "selective", overlay: {}),
    F: Arm(name: "F", codegen: "forge", profile: "release", overlay: {FORGE_LTO: "0"}),
    G: Arm(name: "G", codegen: "forge", profile: "release", overlay: {FORGE_LTO: "1"}),
    H: Arm(name: "H", codegen: "forge", profile: "release", overlay: {FORGE_LTO: "1", FORGE_LTO_NATIVE: forge_native_crates}),
  }
}

proc load_average() -> Result[Float, Error] {
  let fields = p"/proc/loadavg".read_text()?.split(" ")
  Ok(fields[0] as Float)
}

pure build_argv(arm: Arm, forge: Str, store: Bool) -> List[Str] {
  let common = ["build", "--locked", "--profile", arm.profile, "--target", TARGET, "-p", "xsh", "-p", "xsht"]
  if arm.codegen == "forge" {
    let stored = if store { [] } else { ["--no-store"] }
    [forge, @common, @stored]
  } else {
    ["cargo", @common]
  }
}

pure build_overlay(arm: Arm, cached: Bool, store: Path, scratch: Path, backend: Str?) -> Map[Str] {
  var overlay: Map[Str] = {CARGO_TERM_COLOR: "never", TMPDIR: scratch.display()}
  for name in arm.overlay.keys() {
    overlay[name] = arm.overlay[name]
  }
  if arm.codegen == "forge" {
    overlay["KACHE_DISABLED"] = "1"
    overlay["FORGE_POWER"] = "max"
    overlay["FORGE_SCHEDULER"] = "0"
    overlay["FORGE_STORE"] = store.display()
    if let selected = backend {
      overlay["FORGE_BACKEND"] = selected
    }
  } else if ! cached {
    overlay["KACHE_DISABLED"] = "1"
  }
  overlay
}

proc clone(source: Path, revision: Str, destination: Path) -> Result[Unit, Error] {
  run git clone --quiet --shared --no-checkout $source $destination
  run git -C $destination checkout --quiet --detach $revision
}

proc timed(argv: List[Str], cwd: Path, overlay: Map[Str], scratch: Path) -> Result[measure.Launch, Error] {
  let done = measure.launch(argv, cwd, overlay, [], build_timeout, scratch)?
  if done.status != 0 {
    eprint (done.stderr.utf8() ?? "(stderr is not text)")
    fail f"build exited {done.status}: {argv.join(" ")}"
  }
  Ok(done)
}

proc sample_of(arm: Arm, scenario: Str, index: Int, done: measure.Launch, before: Float, sizes: List[Int?]) -> Result[Sample, Error] {
  Ok(Sample(
    arm: arm.name,
    scenario:,
    sample: index,
    wall_s: done.wall_ns.float() / 1000000000.0,
    cpu_s: (done.user_ns + done.system_ns).float() / 1000000000.0,
    load_before: before,
    load_after: load_average()?,
    xsh_bytes: sizes[0],
    xsht_bytes: sizes[1],
  ))
}

proc record(out: Path, row: Sample) -> Result[Unit, Error] {
  let line = json.encode(row)?
  let previous = if out.exists()? { out.read_text()? } else { "" }
  out.write_atomic(previous + line + "\n")?
  print $line
}

proc build_once(arm: Arm, scenario: Str, index: Int, tree: Path, forge: Str, backend: Str?, store: Path, cached: Bool, scratch: Path, out: Path) -> Result[Unit, Error] {
  let before = load_average()?
  let argv = build_argv(arm, forge, cached)
  let done = timed(argv, tree, build_overlay(arm, cached, store, scratch, backend), scratch)?
  record(out, sample_of(arm, scenario, index, done, before, [null, null])?)
}

proc products(arm: Arm, tree: Path, work: Path) -> Result[List[Int?], Error] {
  let built = tree / "target" / TARGET / arm.profile
  let kept = work / "products" / arm.name
  kept.mkdir(parents: true)?
  let sizes: List[Int?] = collect {
    for name in ["xsh", "xsht"] {
      let product = built / name
      product.copy(to: kept / name, overwrite: true)?
      yield (run.text stat -c %s $product).trim() as Int
    }
  }
  Ok(sizes)
}

proc toggle(tree: Path, edit: Edit) -> Result[Unit, Error] {
  let file = tree / edit.file
  let text = file.read_text()?
  guard text.split(edit.anchor).len() == 2 else { fail f"anchor is not unique in {edit.file}: {edit.anchor}" }
  file.write(text.replace(edit.anchor, with: edit.anchor + " (edited)"))?
}

proc concurrent(arm: Arm, forge: Str, backend: Str?, source: Path, revision: Str, work: Path, scratch: Path, out: Path) -> Result[Unit, Error] {
  let first = work / f"{arm.name}-concurrent-1"
  let second = work / f"{arm.name}-concurrent-2"
  clone(source, revision, first)?
  clone(source, revision, second)?
  let script = "a=$1; b=$2; shift 2; (cd \"$a\" && exec \"$@\") & p=$!; (cd \"$b\" && exec \"$@\") & q=$!; s=0; wait $p || s=1; wait $q || s=1; exit $s"
  let argv = ["sh", "-c", script, "sh", first.display(), second.display(), @build_argv(arm, forge, false)]
  let before = load_average()?
  let done = timed(argv, work, build_overlay(arm, false, work / "forge-store-unused", scratch, backend), scratch)?
  record(out, sample_of(arm, "concurrent", 1, done, before, [null, null])?)
  run rm -rf $first $second
}

proc scenario_run(arm: Arm, scenario: Str, forge: Str, backend: Str?, source: Path, revision: Str, work: Path, scratch: Path, out: Path) -> Result[Unit, Error] {
  let tree = work / f"{arm.name}-tree"
  let unused_store = work / "forge-store-unused"
  if scenario == "clean" {
    if tree.exists()? {
      run rm -rf $tree
    }
    clone(source, revision, tree)?
    let before = load_average()?
    let done = timed(build_argv(arm, forge, false), tree, build_overlay(arm, false, unused_store, scratch, backend), scratch)?
    record(out, sample_of(arm, "clean", 1, done, before, products(arm, tree, work)?)?)
  } else if scenario == "noop" {
    for index in range(3) {
      build_once(arm, "noop", index + 1, tree, forge, backend, unused_store, false, scratch, out)?
    }
  } else if scenario == "leaf" or scenario == "core" {
    let edit = if scenario == "leaf" { leaf_edit } else { core_edit }
    toggle(tree, edit)?
    build_once(arm, scenario, 1, tree, forge, backend, unused_store, false, scratch, out)?
  } else if scenario == "fresh" {
    let store = work / f"{arm.name}-forge-store"
    let seed = work / f"{arm.name}-fresh-seed"
    let measured = work / f"{arm.name}-fresh"
    clone(source, revision, seed)?
    clone(source, revision, measured)?
    build_once(arm, "fresh-fill", 1, seed, forge, backend, store, true, scratch, out)?
    build_once(arm, "fresh", 1, measured, forge, backend, store, true, scratch, out)?
    run rm -rf $seed $measured
  } else {
    concurrent(arm, forge, backend, source, revision, work, scratch, out)?
  }
}

proc main(...argv: List[Str]) [fs, process, env, time, io, error] {
  let specification = [
    options.choice("--arm", arms().keys()),
    options.single("--work", required: true),
    options.single("--json", required: true),
    options.choice("--scenario", SCENARIOS, kind: .Repeated),
    options.single("--forge"),
    options.single("--forge-backend"),
  ]
  let values = options.parse(specification, argv) ?? {}
  guard "--work" in values.keys() and "--json" in values.keys() and "--arm" in values.keys() else {
    eprint "usage: build_matrix.xsh --arm ARM --work DIR --json OUT [--scenario NAME]... [--forge FORGE] [--forge-backend BACKEND]"
    exit 2
  }
  let arm = arms().get(options.last(values, "--arm") ?? "")?
  let work = path.absolute(options.normalized(options.last(values, "--work") ?? ""))?
  let out = path.absolute(options.normalized(options.last(values, "--json") ?? ""))?
  let named = values.get("--scenario") ?? []
  let selected = if named.is_empty() { SCENARIOS } else { named }
  let forge = options.last(values, "--forge") ?? "forge"
  let backend = options.last(values, "--forge-backend")
  let source = process.script_path()?.resolve()?.parent().parent().parent()
  let revision = (run.text git -C $source rev-parse HEAD).trim()
  let scratch = work / "tmp"
  scratch.mkdir(parents: true)?
  for scenario in selected {
    scenario_run(arm, scenario, forge, backend, source, revision, work, scratch, out)?
  }
}
