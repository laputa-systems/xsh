##! Exercise only exact source-owned native-kit release helper fixtures.

use ci_container as ci
use ci_image
use transport_host as transport

const TARGET = "x86_64-unknown-linux-musl"
const SOURCE_REVISION = "ae72580b780d02ad7d6c05fcd5540d3208703732"
const SOURCE_TREE = "d903739ee66103f5780820851c64dff173ec1568"
const INSTALLER_REVISION = "83de3dcef95196aa90ced1ea041a0f56108113cb"
const TRANSPORT_REVISION = "c15befa75a744f5b6f6e3b48de2b0691a8894096"
const DEV_MODULES = "/xsh-ci-checkout/dev:/xsh-ci-checkout/dev/ci-native-kit-qualification"
const TEST_FILE = "dev/tests/test-native-kit-release.xsh"
const TEST_NAMES = [
  "test_stage_exact_revision_bound_names_and_independent_inventory",
  "test_stage_rejects_identity_schema_and_member_pin_disagreement",
  "test_stage_rejects_corrupt_missing_and_extra_handoff_files",
  "test_stage_refuses_existing_destination_without_replacing_it",
  "test_staged_verification_detects_transport_changes",
  "test_identical_handoffs_produce_the_same_portable_receipt",
  "test_verified_stage_appends_only_kit_assets_and_refuses_existing_or_wrong_pins",
  "test_release_cli_refuses_wrong_transported_receipt_digest_before_copy",
]
const OWNED = [
  "dev/ci-native-kit-qualification/host-control.xsh",
  "dev/ci-native-kit-qualification/isolated-ratchets.xsh",
  "dev/ci-native-kit-qualification/ratchets-host.xsh",
  "dev/ci-native-kit-qualification/stage-kit.xsh",
  "dev/ci-native-kit-qualification/transport_host.xsh",
  "dev/native_kit_release_publish.xsh",
  "dev/release_native_kit.xsh",
  "dev/tests/test-native-kit-release.xsh",
]

proc checked(argv: List[Str]) [process, error, io] {
  print f"+ {argv.join(" ")}"
  let command = argv.require(NonEmpty[Str])?
  let status = run.status @command ?
  guard status.ok else { fail f"qualification command failed: {argv.join(" ")}" }
}

proc identity(source: Path) [process, fs, time, env, error, io] {
  let head = transport.checked(["git", "-C", source.display(), "rev-parse", "HEAD"])?
  let tree = transport.checked(["git", "-C", source.display(), "rev-parse", "HEAD^{tree}"])?
  let status = transport.checked(["git", "-C", source.display(), "status", "--porcelain", "--untracked-files=all"])?
  guard head.stdout.utf8()?.trim() == SOURCE_REVISION and tree.stdout.utf8()?.trim() == SOURCE_TREE and status.stdout.is_empty() else {
    fail "release helper fixture source identity differs"
  }
}

proc pinned_checkout(path: Path, revision: Str) [process, time, fs, env, error, io] {
  let head = transport.checked(["git", "-C", path.display(), "rev-parse", "HEAD"])?
  let status = transport.checked(["git", "-C", path.display(), "status", "--porcelain", "--untracked-files=all"])?
  guard head.stdout.utf8()?.trim() == revision and status.stdout.is_empty() else { fail "Buildlib checkout identity differs" }
}

proc host(source: Path, driver: Path, installer: Path, transport_source: Path) [fs, process, env, time, error, io] {
  identity(source)
  pinned_checkout(installer, INSTALLER_REVISION)
  pinned_checkout(transport_source, TRANSPORT_REVISION)
  let caller = e"GITHUB_SHA"?
  guard rx"^[0-9a-f]{40}$".matches(caller) else { fail "invalid qualification caller Git identity" }
  pinned_checkout(driver, caller)
  let machine = system.uname()?
  guard machine.sysname == "Linux" and machine.machine == "x86_64" else { fail "expected Linux x86_64 host" }
  let store = fp"{e"FORGE_STORE"?}"
  store.mkdir()
  let image = ci_image.pinned_image(source)?
  let settings = [line.trim() for line in fp"{source}/.github/forge.env".read_lines()? if line.trim() != "" and !line.trim().starts_with("#")]
  let inputs = ci.HostInputs(root: source, store: store, forge: process.which("forge")?.resolve()?.parent().parent(), settings: settings,
    python: process.which("python3")?.parent().parent(), xsh: applet.current_exe()?.resolve()?, image: image, test_part: "native", test_shard: "1/1")
  let uid = transport.checked(["id", "-u"])?.stdout.utf8()?.trim()
  let gid = transport.checked(["id", "-g"])?.stdout.utf8()?.trim()
  guard rx"^[1-9][0-9]*$".matches(uid) and rx"^[0-9]+$".matches(gid) else { fail "unexpected runner owner" }
  let base = ci.host_argv(ci.Lint, inputs, ci.X86_64)
  guard base[-5..] == [image, ci.CONTAINER_XSH, "dev/ci_container.xsh", "--", "--lint-container"] and "--privileged" not in base else {
    fail "canonical read-only qualification container argument layout changed"
  }
  checked(["docker", "pull", "--platform", "linux/amd64", image])
  let actual_platform = transport.checked(["docker", "image", "inspect", "--format", "{{.Os}}/{{.Architecture}}", image])?
  guard actual_platform.stdout.utf8()?.trim() == "linux/amd64" else { fail "pinned image architecture differs" }
  let argv = [@base[..-5], "-v", f"{driver}:/qualification-driver:ro",
    "-v", f"{installer}:/installer-checkout:ro",
    "-v", f"{transport_source}:/transport-checkout:ro",
    "-e", f"XSH_MODULE_PATH={DEV_MODULES}",
    "-e", f"XSH_SOURCE_REVISION={SOURCE_REVISION}", "-e", "GIT_OPTIONAL_LOCKS=0",
    "-e", "GIT_CONFIG_COUNT=1", "-e", "GIT_CONFIG_KEY_0=safe.directory", "-e", f"GIT_CONFIG_VALUE_0={ci.CONTAINER_ROOT}",
    "-e", f"HELPER_UID={uid}", "-e", f"HELPER_GID={gid}", "-e", f"HELPER_CALLER={caller}", "-e", f"HELPER_IMAGE={image}",
    image, ci.CONTAINER_XSH, "/qualification-driver/release-helper-qualification.xsh", "--", "container"]
  checked(argv)
  identity(source)
  pinned_checkout(installer, INSTALLER_REVISION)
  pinned_checkout(transport_source, TRANSPORT_REVISION)
  pinned_checkout(driver, caller)
}

type Event = {schema: Int, run_id: Str, event: Str}
type Start = {selected: List[Str], workers: Int}
type CaseStart = {case_id: Str, worker: Int, start_offset_ns: Int}
type Case = {case_id: Str, outcome: Str, duration_ns: Int}
type Summary = {status: Int, selected: Int, completed: Int}

proc check_events(path: Path, expected: List[Str]) {
  var started = false
  var finished = false
  var run_id = ""
  var workers = 0
  var admissions: List[Str] = []
  var actual: List[Str] = []
  for line in path.read_lines()? {
    let row = json.decode(line)?
    let event = row.require(Event)?
    guard !finished and event.schema == 1 and event.run_id != "" else { fail "invalid native test event identity" }
    if !started {
      guard event.event == "run_started" else { fail "missing native test start" }
      let begin = row.require(Start)?
      guard begin.workers > 0 and (begin.selected |> sort |> collect()) == (expected |> sort |> collect()) else { fail "native test start inventory differs" }
      run_id = event.run_id
      workers = begin.workers
      started = true
      continue
    }
    guard event.run_id == run_id else { fail "native test run identity changed" }
    match event.event {
      "case_started" => {
        let admission = row.require(CaseStart)?
        guard admission.case_id in expected and admission.case_id not in admissions and admission.worker >= 0 and admission.worker < workers and admission.start_offset_ns >= 0 else {
          fail "native test appeared in an unexpected or duplicate start event"
        }
        admissions += [admission.case_id]
      }
      "case_finished" => {
        let case = row.require(Case)?
        guard case.outcome == "passed" and case.duration_ns >= 0 and case.case_id in admissions and case.case_id not in actual else {
          fail f"native test did not pass exactly once: {case.case_id}"
        }
        actual += [case.case_id]
      }
      "run_finished" => {
        let summary = row.require(Summary)?
        guard summary.status == 0 and summary.selected == expected.len() and summary.completed == expected.len() else {
          fail "native test summary differs"
        }
        finished = true
      }
      else => { fail f"unknown native test event: {event.event}" }
    }
  }
  guard started and finished and (admissions |> sort |> collect()) == (expected |> sort |> collect()) and
    (actual |> sort |> collect()) == (expected |> sort |> collect()) else {
    fail "native test inventory is incomplete"
  }
}

proc inside() [fs, process, env, time, error, io] {
  let root = fs.cwd()?
  identity(root)
  let caller = e"HELPER_CALLER"?
  let image = e"HELPER_IMAGE"?
  guard rx"^[0-9a-f]{40}$".matches(caller) and image == ci_image.pinned_image(root)? else { fail "container caller or image identity differs" }
  let commands = ci.container_commands(ci.Lint, ci.X86_64)
  guard commands.len() >= 2 and commands[0] == ["cp", "-RP", "/opt/forge-install", "/opt/forge"] and
    commands[1] == ["/opt/forge/bin/forge", "build", "--release", "--target", TARGET, "-p", "xsh", "--bin", "xsh", "-p", "xsht", "--bin", "xsht"] else {
    fail "canonical compiler recipe changed"
  }
  checked(commands[0])
  checked(commands[1])
  let xsh = fp"{root}/target/{TARGET}/release/xsh"
  let xsht = fp"{root}/target/{TARGET}/release/xsht"
  let parent = fp"{root}/.work"
  if !parent.exists() { parent.mkdir() }
  let work = fp"{parent}/native-kit-release-helpers"
  guard !work.exists(follow_symlinks: false) else { fail "helper test output already exists" }
  work.mkdir()
  let uid = e"HELPER_UID"?
  let gid = e"HELPER_GID"?
  guard rx"^[1-9][0-9]*$".matches(uid) and rx"^[0-9]+$".matches(gid) else { fail "invalid native test owner" }
  checked(["chown", f"{uid}:{gid}", work.display()])
  work.chmod(0o700)
  let as_host = ["setpriv", f"--reuid={uid}", f"--regid={gid}", "--clear-groups"]
  let home = fp"{work}/home"
  let tmp = fp"{work}/tmp"
  let cache = fp"{home}/.cache"
  checked([@as_host, "/bin/mkdir", "-p", home.display(), tmp.display(), cache.display()])
  checked([@as_host, "/bin/chmod", "u=rwx,go=,g-s", home.display(), tmp.display(), cache.display()])
  checked([@as_host, "/bin/touch", fp"{work}/xsht-config.ini".display()])
  let ids = [f"{TEST_FILE}::{name}" for name in TEST_NAMES]
  let filters = collect { for id in ids { yield @["--exact-id", id] } }
  # The dev modules import formal inventory exports used by its checker and tests.
  let lint_scope = ["dev", "formal/scripts", "formal/tests/scripts"]
  env ({HOME: home.display(), TMPDIR: tmp.display(), XDG_CACHE_HOME: cache.display()}) {
    # Ordinary discovery of the five dev helpers is a hard check. Explicit
    # moved proof-helper paths still need their pinned dependency context;
    # preserve the default explicit-path observations separately.
    env ({XSH_MODULE_PATH: ""}) {
      for action in ["check", "lint"] {
        let scope = if action == "lint" { lint_scope } else { ["dev/ci-native-kit-qualification"] }
        let result = transport.launch([@as_host, xsht.display(), action, @scope])?
        fp"{work}/default-project-{action}.stdout".write(result.stdout)
        fp"{work}/default-project-{action}.stderr".write(result.stderr)
        fp"{work}/default-project-{action}.status".write(f"{result.status}\n")
        print result.stdout.utf8()?
        print result.stderr.utf8()?
        guard result.status == 0 else { fail f"ordinary dev helper {action} failed" }
        if action == "check" {
          let summary = result.stderr.utf8()?.lines() |> where .starts_with("xsht check: 5 files in ") |> collect()
          guard summary.len() == 1 else { fail "ordinary dev helper discovery differs" }
        }
      }
      for row in [
        {name: "install", path: "experiments/native-kit/install-kit.xsh"},
        {name: "inventory", path: "experiments/native-kit/fetch-inventory.xsh"},
      ] {
        let result = transport.launch([@as_host, xsht.display(), "check", row.path])?
        fp"{work}/default-context-{row.name}.stdout".write(result.stdout)
        fp"{work}/default-context-{row.name}.stderr".write(result.stderr)
        fp"{work}/default-context-{row.name}.status".write(f"{result.status}\n")
        print f"default project context ({row.name}) status: {result.status}"
      }
    }
    env ({XSH_MODULE_PATH: DEV_MODULES, XSH_TEST_XSH_BIN: xsh.display()}) {
      checked([@as_host, xsht.display(), "check", @OWNED])
      checked([@as_host, xsht.display(), "lint", @lint_scope, @OWNED])
      checked([@as_host, xsh.display(), "dev/ci-native-kit-qualification/ratchets-host.xsh", "--", "check-imports", xsht.display(),
        "/installer-checkout", "/transport-checkout", fp"{work}/dependency-checks".display()])
      let list = transport.checked([@as_host, xsht.display(), "test", "--list-json", @filters])?
      let discovered = json.decode(list.stdout.utf8()?)?.require(List[Str])?
      guard (discovered |> sort |> collect()) == (ids |> sort |> collect()) else { fail "exact eight fixture IDs not discovered" }
      fp"{work}/list.json".write(list.stdout)
      let events = fp"{work}/events.jsonl"
      checked([@as_host, xsht.display(), "test", "--events-jsonl", events.display(), @filters])
      check_events(events, ids)
    }
  }
  fp"{work}/identity.txt".write(f"source_revision={SOURCE_REVISION}\nsource_tree={SOURCE_TREE}\ncaller_revision={caller}\nimage={image}\ninstaller_revision={INSTALLER_REVISION}\ntransport_revision={TRANSPORT_REVISION}\nxsh_sha256={hash.sha256(xsh)?.hex()}\nxsht_sha256={hash.sha256(xsht)?.hex()}\npassed={ids.len()}\n")
  checked(["chown", "-R", f"{uid}:{gid}", work.display()])
  identity(root)
  print "release helper source check, lint, and all eight exact fixtures passed"
}

proc main(...args: List[Str]) {
  if args == ["container"] {
    inside()
  } else {
    guard args.len() == 5 and args[0] == "host" else { fail "expected host SOURCE DRIVER INSTALLER TRANSPORT or container" }
    host(fp"{args[1]}".resolve()?, fp"{args[2]}".resolve()?, fp"{args[3]}".resolve()?, fp"{args[4]}".resolve()?)
  }
}
