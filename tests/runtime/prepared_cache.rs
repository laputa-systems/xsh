use super::common::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::process::Output;

const CACHE_ENV: &str = "XSH_PREPARED_CACHE";
const ENTRY_SUFFIX: &str = ".xshprep";
const MODULE_SUFFIX: &str = ".module.xshprep";
const EXECUTABLE_SUFFIX: &str = ".xshexe";
const CHECKSUM_BYTES: usize = 32;
const VERIFY_ENV: &str = "XSH_PREPARED_CACHE_VERIFY";
const ORACLE_ENV: &str = "XSH_PREPARED_CACHE_ORACLE";

const HELPER: &str = "##! Helper.\n## Value.\nexport pure value() -> Int { 1 }\n\nproc deny(name: Str) -> Result[Int, Error] {\n  fail f\"cannot build {name}\"\n}\n\n## Refuses a build.\nexport proc refuse(name: Str) -> Result[Int, Error] {\n  let value = deny(name)?\n  Ok(value)\n}\n";
const PLUGIN: &str = "##! Plugin.\n## Value.\nexport pure value() -> Int { 7 }\n";
const RECIPE: &str = r#"##! A recipe.
use helper

## Version.
export let ver = f"1.{helper.value()}"

## Files.
export let files = [p"usr/bin/tool", p"usr/share/doc"]

proc inner(name: Str) -> Result[Int] {
  helper.refuse(name)
}

## Builds the recipe.
export proc build(name: Str) -> Result[Int, Error] {
  let value = inner(name)?
  Ok(value + helper.value())
}
"#;
const TOOL: &str = r#"##! A repository tool.

proc default_repo() [io] -> Str {
  print "DEFAULT-EVALUATED"
  "/srv/repo"
}

print "TOP-LEVEL"

## Check a repository.
cli main repo check(repo: Str = default_repo(), deep_scan: Bool = false) [io] {
  print f"check {repo} {deep_scan}"
}

## Synchronize a repository with its mirrors.
cli main repo sync_all(target: Str, jobs: Int = 2) {
  print f"sync {target} {jobs}"
}

cli main status(...names: List[Str]) {
  print f"status {names.join(",")}"
}
"#;

const PROJECTED_TOOL: &str = r#"use helper

const DEFAULT_REPO = "/srv/repo"

## Check a repository.
cli main repo check(repo: Str = DEFAULT_REPO, deep_scan: Bool = false) with {
  help: "usage: tool repo check [--repo R] [--deep-scan]",
} {
  print f"check {repo} {deep_scan} {helper.value()}"
}

## Synchronize a repository with its mirrors.
cli main repo sync_all(target: Str, jobs: Int = 2) {
  print f"sync {target} {jobs}"
}

cli main status(...names: List[Str]) {
  print f"status {names.join(",")}"
}
"#;

/// An `xsh` command whose prepared-cache hits run the full verifier, as every
/// hit did before entry images carried proofs. The tests of promoted and
/// trusted hits start `xsh` without it, and `assert_cached_runs_match` checks
/// each cache it fills both ways.
fn full_verifying_xsh() -> Command {
    let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
    command.env(VERIFY_ENV, "full");
    command
}

fn xsh(script: &Path, args: &[&str], cache: Option<&Path>) -> Output {
    let mut command = full_verifying_xsh();
    command.arg(script).args(args).env(CACHE_ENV, cache.map_or(Path::new("off"), |cache| cache)).stdin(Stdio::null());
    command.output().expect("run xsh")
}

fn assert_same_run(label: &str, expected: &Output, actual: &Output) {
    assert_eq!(actual.status, expected.status, "{label}: exit status");
    assert_eq!(actual.stdout, expected.stdout, "{label}: stdout");
    assert_eq!(actual.stderr, expected.stderr, "{label}: stderr");
}

#[derive(Debug, Eq, PartialEq)]
struct StoredEntry {
    inode: u64,
    modified: (i64, i64),
    bytes: Vec<u8>,
}

impl StoredEntry {
    fn read(path: &Path) -> Self {
        let metadata = std::fs::symlink_metadata(path).expect("stat cache entry");
        let modified = (metadata.mtime(), metadata.mtime_nsec());
        Self { inode: metadata.ino(), modified, bytes: std::fs::read(path).expect("read cache entry") }
    }
}

fn entries_matching(cache: &Path, keep: impl Fn(&str) -> bool) -> BTreeMap<String, StoredEntry> {
    let Ok(entries) = std::fs::read_dir(cache) else { return BTreeMap::new() };
    entries
        .map(|entry| entry.expect("read cache entry"))
        .map(|entry| (entry.file_name().into_string().expect("cache entry names are UTF-8"), entry.path()))
        .filter(|(name, _)| !name.ends_with(EXECUTABLE_SUFFIX) && keep(name))
        .inspect(|(name, _)| assert!(name.ends_with(ENTRY_SUFFIX), "unexpected file left in the cache: {name}"))
        .map(|(name, path)| (name, StoredEntry::read(&path)))
        .collect()
}

fn stored_entries(cache: &Path) -> BTreeMap<String, StoredEntry> {
    entries_matching(cache, |_| true)
}

fn receipt_path(cache: &Path) -> PathBuf {
    let name = cache.file_name().expect("cache directory has a name").to_string_lossy().into_owned();
    let parent = cache.parent().expect("cache directory has a parent");
    std::fs::create_dir_all(parent).expect("create cache parent");
    parent.join(format!("{name}.receipt.jsonl"))
}

fn assert_outcome(label: &str, line: &str, lookup: &str, store: &str) {
    assert_eq!(entry_outcome(line), (lookup, store), "{label}: {line}");
}

fn assert_cached_runs_match(label: &str, script: &Path, args: &[&str], cache: &Path) -> BTreeMap<String, StoredEntry> {
    let expected = xsh(script, args, None);
    let receipt = receipt_path(cache);
    let (cold, line) = xsh_with_receipt(script, args, Some(cache), &receipt);
    assert_same_run(&format!("{label} (cold)"), &expected, &cold);
    assert_outcome(&format!("{label} (cold)"), &line, "miss", "stored");
    let stored = stored_entries(cache);
    assert!(!stored.is_empty(), "{label}: the cold run stored no prepared program");
    let trusting = copied_cache(cache);
    let (warm, line) = xsh_with_receipt(script, args, Some(cache), &receipt);
    assert_same_run(&format!("{label} (warm)"), &expected, &warm);
    assert_outcome(&format!("{label} (warm)"), &line, "hit", "none");
    assert_eq!(stored_entries(cache), stored, "{label}: the warm run rebuilt its prepared program");
    assert_promoted_then_trusted(label, script, args, &trusting, &expected);
    stored
}

/// A copy of the cache directory `cache`, under the same owner and modes.
fn copied_cache(cache: &Path) -> PathBuf {
    let copy = cache.with_file_name(format!("{}-trusting", cache.file_name().expect("cache directory has a name").to_string_lossy()));
    let _ = std::fs::remove_dir_all(&copy);
    std::fs::create_dir_all(&copy).expect("create cache copy");
    std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o700)).expect("make cache copy private");
    for entry in std::fs::read_dir(cache).expect("list cache") {
        let entry = entry.expect("read cache entry");
        std::fs::copy(entry.path(), copy.join(entry.file_name())).expect("copy cache entry");
    }
    copy
}

/// Asserts that the first default hit on `cache` promotes its entry image and
/// changes nothing else, and that the next one trusts it and changes nothing.
/// Without an executable fingerprint both hits run the full verifier instead
/// and change nothing.
fn assert_promoted_then_trusted(label: &str, script: &Path, args: &[&str], cache: &Path, expected: &Output) {
    let before = stored_entries(cache);
    if !cfg!(any(target_os = "linux", target_os = "macos")) {
        for hit in ["first default hit", "second default hit"] {
            let (output, line) = xsh_in(script, args, cache, &[], None);
            assert_same_run(&format!("{label} ({hit})"), expected, &output);
            assert_eq!((entry_outcome(&line), entry_proof(&line), phase_count(&line, "proof")), (("hit", "none"), "none", 0), "{label} ({hit}): {line}");
            assert_eq!(phase_count(&line, "full"), phase_count(&line, "decode"), "{label} ({hit}): every loaded image runs the full verifier: {line}");
            assert_eq!(stored_entries(cache), before, "{label} ({hit}): a full-verifying hit changed the cache");
        }
        return;
    }
    let (first, line) = xsh_in(script, args, cache, &[], None);
    assert_same_run(&format!("{label} (first default hit)"), expected, &first);
    assert_eq!((entry_outcome(&line), entry_proof(&line)), (("hit", "none"), "promoted"), "{label} (first default hit): {line}");
    let promoted = stored_entries(cache);
    assert!(!added_proofs(label, &before, &promoted).is_empty(), "{label}: the first default hit promoted no entry image");
    let (trusted, line) = xsh_in(script, args, cache, &[], None);
    assert_same_run(&format!("{label} (trusted hit)"), expected, &trusted);
    assert_eq!((entry_outcome(&line), entry_proof(&line)), (("hit", "none"), "trusted"), "{label} (trusted hit): {line}");
    assert_eq!(stored_entries(cache), promoted, "{label}: a trusted hit changed the cache");
}

struct Fixture {
    root: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("create fixture directory");
        std::fs::write(root.path().join("xsht-config.ini"), "module_path = .\n").expect("write project config");
        std::fs::write(root.path().join("helper.xsh"), HELPER).expect("write helper module");
        std::fs::write(root.path().join("plugin.xsh"), PLUGIN).expect("write plugin module");
        Self { root }
    }

    fn script(&self, name: &str, source: &str) -> PathBuf {
        let path = self.root.path().join(name);
        std::fs::write(&path, source).expect("write script");
        path
    }

    fn cache(&self, name: &str) -> PathBuf {
        self.root.path().join("caches").join(name)
    }
}

#[test]
fn prepared_cache_runs_match_uncached_runs() {
    let fixture = Fixture::new();
    let plugin = fixture.root.path().join("plugin.xsh");
    let greet = fixture.script("greet.xsh", "use helper\nprint f\"args {args.join(\",\")} {helper.value()}\"\n");
    let failing = fixture.script(
        "failing.xsh",
        "proc inner(name: Str) -> Result[Int] {\n  fail f\"no value for {name}\"\n}\nproc outer() -> Result[Int] {\n  let value = inner(\"key\")?\n  value + 1\n}\nprint \"before\"\nprint (outer()?)\nprint \"after\"\n",
    );
    let dynamic = fixture.script(
        "dynamic.xsh",
        &format!("type Plugin = module {{ export pure value() -> Int }}\nlet plugin = module.load(p{plugin:?})?.require(Plugin)?\nprint (plugin.value())\n"),
    );
    let tool = fixture.script("tool.xsh", TOOL);
    let projected = fixture.script("projected.xsh", PROJECTED_TOOL);
    let selected = fixture.script("selected.xsh", &format!("# xsh: selected-cli\n{PROJECTED_TOOL}"));
    let input = fixture.root.path().join("input.txt");
    std::fs::write(&input, "pear\napple\n").expect("write core command input");
    let input = input.to_str().expect("fixture path is UTF-8");
    let sort = Path::new(cargo_env!("CARGO_MANIFEST_DIR")).join("core/sort.xsh");
    let wc = Path::new(cargo_env!("CARGO_MANIFEST_DIR")).join("core/wc.xsh");
    let cases: [(&str, &Path, &[&str]); 16] = [
        ("arguments", &greet, &["a", "b c"]),
        ("traceback", &failing, &[]),
        ("dynamic module", &dynamic, &[]),
        ("subcommand", &tool, &["repo", "check", "--repo", "/x"]),
        ("rest subcommand", &tool, &["status", "a", "b"]),
        ("complete help", &tool, &["--help"]),
        ("declared help", &projected, &["repo", "check", "--help"]),
        ("declared root help", &projected, &["--help"]),
        ("declared command", &projected, &["repo", "sync-all", "mirror"]),
        ("usage error", &tool, &["repo", "sync-all"]),
        ("selected subcommand", &selected, &["repo", "sync-all", "mirror", "--jobs=5"]),
        ("selected help", &selected, &["repo", "check", "--help"]),
        ("selected usage error", &selected, &["repo", "check", "--deep-scan=maybe"]),
        ("core sort", &sort, &[input]),
        ("core wc", &wc, &["-l", input]),
        ("core sort usage error", &sort, &["--no-such-option"]),
    ];
    assert!(String::from_utf8_lossy(&xsh(&failing, &[], None).stderr).contains("call path:"));
    for (index, (label, script, args)) in cases.into_iter().enumerate() {
        assert_cached_runs_match(label, script, args, &fixture.cache(&index.to_string()));
    }
}

fn tags(entries: &BTreeMap<String, StoredEntry>) -> Vec<&str> {
    let mut tags = entries.keys().map(|name| name[65..].strip_suffix(ENTRY_SUFFIX).expect("entry suffix")).collect::<Vec<_>>();
    tags.sort_unstable();
    tags
}

fn selected_tool(fixture: &Fixture) -> PathBuf {
    fixture.script("selected.xsh", &format!("# xsh: selected-cli\n{PROJECTED_TOOL}"))
}

#[test]
fn prepared_cache_projects_declared_help_and_selected_commands_away_from_unused_imports() {
    let fixture = Fixture::new();
    let helper = fixture.root.path().join("helper.xsh");
    let declared = fixture.script("declared.xsh", PROJECTED_TOOL);
    let selected = selected_tool(&fixture);
    let receipt = fixture.root.path().join("receipt.jsonl");
    let check = |label: &str, script: &Path, args: &[&str], cache: &Path, outcome: (&str, &str), status: i32| {
        let (run, line) = xsh_with_receipt(script, args, Some(cache), &receipt);
        let fresh = xsh(script, args, None);
        assert_eq!(fresh.status.code(), Some(status), "{label}: {fresh:?}");
        assert_same_run(label, &fresh, &run);
        assert_outcome(label, &line, outcome.0, outcome.1);
    };

    let cache = fixture.cache("declared-help");
    check("declared help cold", &declared, &["repo", "check", "--help"], &cache, ("miss", "stored"), 0);
    assert_eq!(tags(&stored_entries(&cache)), ["cli", "command-none", "manifest"]);
    check("declared help warm", &declared, &["repo", "check", "--help"], &cache, ("hit", "none"), 0);
    check("complete run cold", &declared, &["status", "a"], &cache, ("miss", "stored"), 0);
    std::fs::write(&helper, "let =\n").expect("break helper module");
    check("declared help without the import", &declared, &["repo", "check", "--help"], &cache, ("hit", "none"), 0);
    check("complete run needs the import", &declared, &["status", "a"], &cache, ("miss", "store_declined"), 2);
    std::fs::write(&helper, HELPER).expect("restore helper module");
    check("complete run restored", &declared, &["status", "a"], &cache, ("hit", "none"), 0);

    let cache = fixture.cache("selected-closure");
    check("alpha cold", &selected, &["repo", "check"], &cache, ("miss", "stored"), 0);
    check("beta cold", &selected, &["status", "a"], &cache, ("miss", "stored"), 0);
    let primed = stored_entries(&cache);
    assert_eq!(tags(&primed).iter().filter(|tag| **tag == "manifest").count(), 3, "{:?}", tags(&primed));
    std::fs::write(&helper, "let =\n").expect("break helper module");
    check("command without the import", &selected, &["status", "a"], &cache, ("hit", "none"), 0);
    check("command with the import", &selected, &["repo", "check"], &cache, ("miss", "store_declined"), 2);
    check("new command without the import", &selected, &["repo", "sync-all", "m"], &cache, ("miss", "stored"), 0);
    let added = stored_entries(&cache).into_iter().filter(|(name, _)| !primed.contains_key(name)).collect::<BTreeMap<_, _>>();
    assert_eq!(tags(&added), ["cli", "command-1", "command-1", "manifest"], "only the new command should be added");
    std::fs::write(&helper, HELPER).expect("restore helper module");
    check("command with the import restored", &selected, &["repo", "check"], &cache, ("hit", "none"), 0);
}

#[test]
fn prepared_cache_omits_imported_functions_no_root_statement_reaches() {
    let library = |used: &str, more: bool| {
        let unused = (0..40).map(|index| format!("## Unused.\nexport pure unused_{index}(value: Int) -> Int {{ value + {index} }}\n"));
        format!("##! Library.\n## Used.\nexport pure used() -> Int {{ {used} }}\n{}", if more { unused.collect::<String>() } else { String::new() })
    };
    let entry_bytes = |library: &str| {
        let fixture = Fixture::new();
        fixture.script("library.xsh", library);
        let entry = fixture.script("entry.xsh", "use library\nproc main() {\n  print (library.used())\n}\n");
        let stored = assert_cached_runs_match("pruned import", &entry, &[], &fixture.cache("pruned"));
        stored.values().map(|entry| entry.bytes.len()).sum::<usize>()
    };
    let calls = (0..40).map(|index| format!(" + unused_{index}({index})")).collect::<String>();
    let lone = entry_bytes(&library("1", false));
    let unreached = entry_bytes(&library("1", true)) - lone;
    let reached = entry_bytes(&library(&format!("1{calls}"), true)) - lone;
    assert!(unreached * 4 < reached, "unreached imports were prepared: 40 of them add {unreached} bytes, and {reached} once reached");
}

#[test]
fn prepared_cache_shares_one_directory_between_selected_commands() {
    let fixture = Fixture::new();
    let selected = selected_tool(&fixture);
    let cache = fixture.cache("shared");
    let receipt = fixture.root.path().join("receipt.jsonl");
    let run = |label: &str, args: &[&str], outcome: (&str, &str)| {
        let (output, line) = xsh_with_receipt(&selected, args, Some(&cache), &receipt);
        assert_same_run(label, &xsh(&selected, args, None), &output);
        assert_outcome(label, &line, outcome.0, outcome.1);
        stored_entries(&cache)
    };
    let assert_kept = |label: &str, earlier: &BTreeMap<String, StoredEntry>, later: &BTreeMap<String, StoredEntry>| {
        for (name, entry) in earlier.iter().filter(|(name, _)| !name.ends_with(".cli.xshprep")) {
            assert_eq!(later.get(name), Some(entry), "{label}: rewrote {name}");
        }
    };
    let first = run("status", &["status", "z"], ("miss", "stored"));
    assert_eq!(tags(&first), ["cli", "cli", "command-2", "command-2", "manifest", "manifest"]);

    let second = run("sync", &["repo", "sync-all", "m"], ("miss", "stored"));
    assert_eq!(tags(&second), ["cli", "cli", "cli", "command-1", "command-1", "command-2", "command-2", "manifest", "manifest", "manifest"]);
    assert_kept("a second command", &first, &second);

    assert_eq!(run("status again", &["status", "z"], ("hit", "none")), second, "a hit changed the shared directory");

    let third = run("check", &["repo", "check"], ("miss", "stored"));
    assert_eq!(tags(&third).iter().filter(|tag| **tag == "manifest").count(), 4, "{:?}", tags(&third));
    assert_eq!(tags(&third).iter().filter(|tag| **tag == "command-0").count(), 2, "{:?}", tags(&third));
    assert_kept("a command with its own closure", &second, &third);
    assert_eq!(run("sync again", &["repo", "sync-all", "m"], ("hit", "none")), third);
    assert_eq!(run("check again", &["repo", "check"], ("hit", "none")), third);
    let help = run("help", &["--help"], ("miss", "stored"));
    assert_kept("root help", &third, &help);
    assert_eq!(run("help again", &["--help"], ("hit", "none")), help);
}

const CONTRACT_SETTINGS: &str = "##! Settings.\n## Settings with a default.\nexport type Settings = {name: Str, level: Int = 1}\n## The same content under another name.\nexport type Same = {name: Str, level: Int = 1}\n## No default.\nexport type Bare = {name: Str, level: Int}\n";

fn contract_tuner(schema: &str) -> String {
    format!("##! Tuner.\nuse settings\n## Tunes settings.\nexport pure tune(s: settings.{schema}) -> settings.{schema} {{ s }}\n")
}

fn contract_entry(schema: &str) -> String {
    format!("use settings\nuse tuner\ntype C = module {{ export pure tune(s: settings.{schema}) -> settings.{schema} }}\nproc need(m: C) -> Int {{ 1 }}\nlet n = need(tuner)\nlet ms: List[C] = [tuner]\nprint \"accepted\"\n")
}

/// Statically imported modules compile into the entry's prepared program,
/// so a change to the entry or to a module it imports misses the whole
/// entry and is checked again: a module bound to a contract it no longer
/// meets is refused exactly as with the cache off.
#[test]
fn prepared_cache_checks_static_module_contracts_again_after_a_change() {
    let fixture = Fixture::new();
    std::fs::write(fixture.root.path().join("settings.xsh"), CONTRACT_SETTINGS).expect("write settings module");
    let tuner = fixture.root.path().join("tuner.xsh");
    for (label, filled, changed) in [("entry changed", ("Settings", "Same"), ("Settings", "Bare")), ("module changed", ("Bare", "Bare"), ("Settings", "Bare"))] {
        let cache = fixture.cache(label);
        std::fs::write(&tuner, contract_tuner(filled.0)).expect("write tuner module");
        let entry = fixture.script("contract.xsh", &contract_entry(filled.1));
        let stored = assert_cached_runs_match(&format!("{label}: filled"), &entry, &[], &cache);
        assert!(stored.keys().all(|name| !name.ends_with(MODULE_SUFFIX)), "{label}: a static module was stored apart from its entry");
        std::fs::write(&tuner, contract_tuner(changed.0)).expect("write tuner module");
        fixture.script("contract.xsh", &contract_entry(changed.1));
        let expected = xsh(&entry, &[], None);
        assert_eq!(expected.status.code(), Some(2), "{label}: {}", String::from_utf8_lossy(&expected.stderr));
        assert!(String::from_utf8_lossy(&expected.stderr).contains("mismatched export `tune`"), "{label}: {}", String::from_utf8_lossy(&expected.stderr));
        let (changed_run, line) = xsh_with_receipt(&entry, &[], Some(&cache), &receipt_path(&cache));
        assert_same_run(label, &expected, &changed_run);
        assert_eq!(entry_outcome(&line).0, "miss", "{label}: {line}");
    }
}

#[test]
fn prepared_cache_rebuilds_after_a_same_length_edit_with_a_restored_timestamp() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let cache = fixture.cache("edit");
    let receipt = receipt_path(&cache);
    let before = assert_cached_runs_match("before edit", &greet, &[], &cache);
    let helper = fixture.root.path().join("helper.xsh");
    let metadata = std::fs::metadata(&helper).unwrap();
    let modified = metadata.modified().unwrap();
    let edit = HELPER.replace("{ 1 }", "{ 2 }");
    assert_eq!(edit.len(), HELPER.len());
    std::fs::write(&helper, &edit).expect("edit helper module");
    std::fs::File::open(&helper).unwrap().set_modified(modified).unwrap();
    let after_edit = std::fs::metadata(&helper).unwrap();
    assert_eq!((after_edit.len(), after_edit.modified().unwrap()), (metadata.len(), modified), "the edit should keep the length and the timestamp");
    let (edited, line) = xsh_with_receipt(&greet, &[], Some(&cache), &receipt);
    assert_same_run("after edit", &xsh(&greet, &[], None), &edited);
    assert_eq!(edited.stdout, b"2\n");
    assert_outcome("after edit", &line, "miss", "stored");
    let after = stored_entries(&cache);
    assert!(after.keys().any(|name| !before.contains_key(name)), "the edited closure reused the old prepared program");
    for (name, entry) in &before {
        assert_eq!(after.get(name), Some(entry), "the edit rewrote the earlier program {name}");
    }
    let (warm, line) = xsh_with_receipt(&greet, &[], Some(&cache), &receipt);
    assert_eq!(warm.stdout, b"2\n");
    assert_outcome("edited warm", &line, "hit", "none");
    std::fs::write(&helper, HELPER).expect("restore helper module");
    let (restored, line) = xsh_with_receipt(&greet, &[], Some(&cache), &receipt);
    assert_eq!(restored.stdout, b"1\n");
    assert_outcome("restored", &line, "hit", "none");
    assert_eq!(stored_entries(&cache), after, "restoring the module did not reuse its prepared program");
}

struct Envelope {
    identity: std::ops::Range<usize>,
    payload: std::ops::Range<usize>,
    length: std::ops::Range<usize>,
}

fn envelope(bytes: &[u8]) -> Envelope {
    let word = |at: usize| usize::try_from(u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())).unwrap();
    assert_eq!(&bytes[..8], b"XSHPREP1");
    let identity = 16..16 + word(8);
    let tag = identity.end + 32;
    let length = tag + 8 + word(tag);
    let payload = length + 8..length + 8 + word(length);
    assert_eq!(payload.end + CHECKSUM_BYTES, bytes.len());
    Envelope { identity, payload, length: length..length + 8 }
}

fn reseal(mut bytes: Vec<u8>) -> Vec<u8> {
    let payload = envelope(&bytes).payload;
    let checksum = *blake3::hash(&bytes[payload]).as_bytes();
    let body = bytes.len() - CHECKSUM_BYTES;
    bytes[body..].copy_from_slice(&checksum);
    bytes
}

#[derive(Clone, Copy)]
enum Refused {
    Entry,
    Index,
    Manifest,
    Module,
    ModuleManifest,
}

impl Refused {
    fn assert(self, label: &str, line: &str) {
        match self {
            Self::Entry | Self::Index => assert_outcome(label, line, "rejected", "stored"),
            Self::ModuleManifest => {
                assert_outcome(label, line, "hit", "none");
                assert_eq!((module_count(line, "hit"), module_count(line, "stored")), (1, 0), "{label}: {line}");
            }
            Self::Manifest if label.starts_with("resealed") => assert_outcome(label, line, "miss", "stored"),
            Self::Manifest => assert_outcome(label, line, "rejected", "stored"),
            Self::Module => {
                assert_outcome(label, line, "hit", "none");
                assert_eq!((module_count(line, "rejected"), module_count(line, "stored")), (1, 1), "{label}: {line}");
            }
        }
    }
}

fn receipted<'a>(script: &'a Path, args: &'a [&'a str], cache: &'a Path) -> impl Fn() -> (Output, String) + 'a {
    let receipt = receipt_path(cache);
    move || xsh_with_receipt(script, args, Some(cache), &receipt)
}

fn assert_damaged_entry_rebuilds(
    cache: &Path, name: &str, original: &StoredEntry, expected: &Output, refused: Refused, run: impl Fn() -> (Output, String),
) {
    let path = cache.join(name);
    let layout = envelope(&original.bytes);
    let damages: [(&str, Box<dyn Fn(&[u8]) -> Vec<u8>>); 7] = [
        ("truncated", Box::new(|bytes| bytes[..bytes.len() - 1].to_vec())),
        ("empty", Box::new(|_| Vec::new())),
        ("unsealed payload byte", Box::new(|bytes| {
            let mut bytes = bytes.to_vec();
            bytes[layout.payload.start + layout.payload.len() / 2] ^= 0x40;
            bytes
        })),
        ("other runtime identity", Box::new(|bytes| {
            let mut bytes = bytes.to_vec();
            bytes[layout.identity.start] ^= 0x01;
            reseal(bytes)
        })),
        ("resealed image magic", Box::new(|bytes| {
            let mut bytes = bytes.to_vec();
            bytes[layout.payload.start] ^= 0x01;
            reseal(bytes)
        })),
        ("resealed source table", Box::new(|bytes| {
            let mut bytes = bytes.to_vec();
            bytes[layout.payload.start + 40] ^= 0x01;
            reseal(bytes)
        })),
        ("resealed truncated payload", Box::new(|bytes| {
            let mut bytes = bytes.to_vec();
            bytes.remove(layout.payload.end - 1);
            let length = (layout.payload.len() as u64 - 1).to_le_bytes();
            bytes[layout.length.clone()].copy_from_slice(&length);
            reseal(bytes)
        })),
    ];
    for (label, damage) in &damages {
        if matches!(refused, Refused::Index) && *label == "resealed source table" {
            continue;
        }
        std::fs::write(&path, damage(&original.bytes)).expect("damage cache entry");
        let damaged_inode = std::fs::metadata(&path).expect("stat damaged entry").ino();
        let (output, line) = run();
        assert_same_run(label, expected, &output);
        refused.assert(label, &line);
        let rebuilt = stored_entries(cache).remove(name).expect("rebuilt entry");
        assert_ne!(rebuilt.inode, damaged_inode, "{label}: the damaged entry was not replaced");
        assert_eq!(rebuilt.bytes, original.bytes, "{label}: the rebuilt entry differs from the original");
    }
}

#[test]
fn prepared_cache_rebuilds_damaged_entries() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint f\"args {args.join(\",\")} {helper.value()}\"\n");
    let cache = fixture.cache("damage");
    let expected = xsh(&greet, &["x"], None);
    let stored = assert_cached_runs_match("undamaged", &greet, &["x"], &cache);
    assert_eq!(stored.len(), 2);
    let manifest = stored.keys().find(|name| name.ends_with(".manifest.xshprep")).expect("missing entry manifest").clone();
    assert_damaged_entry_rebuilds(&cache, &manifest, &stored[&manifest], &expected, Refused::Manifest, receipted(&greet, &["x"], &cache));
    let (name, original) = stored.into_iter().find(|(name, _)| name.ends_with(".whole.xshprep")).expect("missing whole-entry image");
    let path = cache.join(&name);
    assert_damaged_entry_rebuilds(&cache, &name, &original, &expected, Refused::Entry, receipted(&greet, &["x"], &cache));

    let elsewhere = fixture.root.path().join("elsewhere.xshprep");
    std::fs::write(&elsewhere, &original.bytes).expect("copy entry");
    std::fs::remove_file(&path).expect("remove entry");
    std::os::unix::fs::symlink(&elsewhere, &path).expect("plant symlink");
    let (output, line) = receipted(&greet, &["x"], &cache)();
    assert_same_run("symlinked entry", &expected, &output);
    assert_outcome("symlinked entry", &line, "rejected", "stored");
    assert!(std::fs::symlink_metadata(&path).expect("stat replaced entry").file_type().is_file());

    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o770)).expect("share cache directory");
    std::fs::remove_file(&path).expect("remove entry");
    std::fs::remove_file(cache.join(manifest)).expect("remove manifest");
    let (output, line) = receipted(&greet, &["x"], &cache)();
    assert_same_run("group-writable directory without entries", &expected, &output);
    assert_outcome("group-writable directory without entries", &line, "miss", "store_failed");
    assert!(stored_entries(&cache).is_empty(), "a group-writable cache directory received an entry");
    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o700)).expect("restore cache directory");
}

#[test]
fn prepared_cache_rebuilds_damaged_command_entries() {
    let fixture = Fixture::new();
    let tool = fixture.script("tool.xsh", PROJECTED_TOOL);
    let cache = fixture.cache("command-damage");
    let args = ["repo", "check"];
    let expected = xsh(&tool, &args, None);
    let stored = assert_cached_runs_match("undamaged", &tool, &args, &cache);
    assert_eq!(tags(&stored), ["cli", "command-0", "manifest"]);
    for (tag, refused) in [(".cli.xshprep", Refused::Index), (".command-0.xshprep", Refused::Entry), (".manifest.xshprep", Refused::Manifest)] {
        let name = stored.keys().find(|name| name.ends_with(tag)).expect("stored entry");
        assert_damaged_entry_rebuilds(&cache, name, &stored[name], &expected, refused, receipted(&tool, &args, &cache));
    }
}

#[test]
fn prepared_cache_rejects_a_verified_image_that_selects_another_command() {
    let fixture = Fixture::new();
    let selected = fixture.script("tool.xsh", PROJECTED_TOOL);
    let cache = fixture.cache("selected-swap");
    let receipt = receipt_path(&cache);
    let status = ["status", "z"];
    let sync = ["repo", "sync-all", "m"];
    for args in [&status[..], &sync[..]] {
        assert_cached_runs_match("two commands", &selected, args, &cache);
    }
    let stored = stored_entries(&cache);
    assert_eq!(tags(&stored), ["cli", "command-1", "command-2", "manifest"]);
    let name_of = |tag: &str| stored.keys().find(|name| name.ends_with(tag)).expect("stored entry").clone();
    let (sync_image, status_image) = (name_of(".command-1.xshprep"), name_of(".command-2.xshprep"));
    let layout = envelope(&stored[&status_image].bytes);
    let tag = layout.identity.end + 32 + 8;
    let mut swapped = stored[&status_image].bytes.clone();
    assert_eq!(&swapped[tag..tag + 9], b"command-2");
    swapped[tag..tag + 9].copy_from_slice(b"command-1");
    std::fs::write(cache.join(&sync_image), reseal(swapped)).expect("plant the other command's image");
    let planted = StoredEntry::read(&cache.join(&sync_image));
    let (output, line) = xsh_with_receipt(&selected, &sync, Some(&cache), &receipt);
    assert_same_run("swapped command image", &xsh(&selected, &sync, None), &output);
    assert_outcome("swapped command image", &line, "rejected", "stored");
    let rebuilt = stored_entries(&cache).remove(&sync_image).expect("rebuilt command image");
    assert_ne!(rebuilt.inode, planted.inode, "the other command's image was installed");
    assert_eq!(rebuilt.bytes, stored[&sync_image].bytes);
    let (output, line) = xsh_with_receipt(&selected, &status, Some(&cache), &receipt);
    assert_same_run("untouched command", &xsh(&selected, &status, None), &output);
    assert_outcome("untouched command", &line, "hit", "none");
}

#[test]
fn prepared_cache_falls_back_from_entry_images_the_verifier_refuses() {
    const LITERAL: &[u8] = b"forgeable-literal";
    let fixture = Fixture::new();
    let entry = fixture.script(
        "forgeable-entry.xsh",
        "pure checked(file: RelPath, count: Int = 0) -> RelPath {\n  let _ = count\n  file\n}\n\nlet kept = checked(p\"forgeable-literal\", count: 42)\nprint f\"kept {kept}\"\n",
    );
    let cache = fixture.cache("entry-refusal");
    let expected = xsh(&entry, &[], None);
    assert_eq!(String::from_utf8_lossy(&expected.stdout), "kept forgeable-literal\n", "{expected:?}");
    let stored = assert_cached_runs_match("unforged", &entry, &[], &cache);
    let (name, original) = stored.iter().find(|(name, _)| name.ends_with(".whole.xshprep")).expect("a whole-entry image");
    let layout = envelope(&original.bytes);
    let literals = original.bytes[layout.payload.clone()].windows(LITERAL.len()).enumerate().filter(|(_, window)| *window == LITERAL).map(|(at, _)| at).collect::<Vec<_>>();
    let [literal] = literals[..] else { panic!("the image should hold the path literal once: {literals:?}") };
    let mut forged = original.bytes.clone();
    forged[layout.payload.start + literal] = b'/';
    let path = cache.join(name);
    std::fs::write(&path, reseal(forged)).expect("plant the forged image");
    let forged_inode = std::fs::metadata(&path).expect("stat the forged image").ino();
    let (output, line) = receipted(&entry, &[], &cache)();
    assert_same_run("forged literal", &expected, &output);
    assert_outcome("forged literal", &line, "rejected", "stored");
    let rebuilt = stored_entries(&cache).remove(name).expect("rebuilt image");
    assert_ne!(rebuilt.inode, forged_inode, "the refused image was not replaced");
    assert_eq!(rebuilt.bytes, original.bytes);
}

#[test]
fn prepared_cache_keys_include_import_resolution() {
    let fixture = Fixture::new();
    let failing_helper = "##! Shared.\nproc inner() -> Result[Int, Error] {\n  fail \"helper failed\"\n}\n## Value.\nexport proc value() -> Result[Int, Error] {\n  let v = inner()?\n  Ok(v)\n}\n";
    let first = fixture.root.path().join("first");
    let second = fixture.root.path().join("second");
    for directory in [&first, &second] {
        std::fs::create_dir(directory).expect("create module directory");
        std::fs::write(directory.join("shared.xsh"), failing_helper).expect("write shared module");
    }
    let entry_directory = fixture.root.path().join("entry");
    std::fs::create_dir(&entry_directory).expect("create entry directory");
    let entry = entry_directory.join("main.xsh");
    std::fs::write(&entry, "use shared\nprint (shared.value()?)\n").expect("write entry");
    let cache = fixture.cache("resolution");
    let run = |module_path: &[&Path], cache: Option<&Path>| {
        let joined = std::env::join_paths(module_path).expect("join module path");
        let mut command = full_verifying_xsh();
        command.arg(&entry).env("XSH_MODULE_PATH", joined).env(CACHE_ENV, cache.map_or(Path::new("off"), |cache| cache)).stdin(Stdio::null());
        command.output().expect("run xsh")
    };
    let first_expected = run(&[&first, &second], None);
    let second_expected = run(&[&second, &first], None);
    assert_eq!(first_expected.status.code(), Some(3));
    assert_ne!(first_expected.stderr, second_expected.stderr, "the traceback should name the resolved module");
    assert_same_run("first order cold", &first_expected, &run(&[&first, &second], Some(&cache)));
    let first_stored = stored_entries(&cache);
    assert!(!first_stored.is_empty(), "the first resolution stored no prepared program");
    assert_same_run("second order", &second_expected, &run(&[&second, &first], Some(&cache)));
    assert!(stored_entries(&cache).len() > first_stored.len(), "a different resolution reused the first prepared program");
    assert_same_run("first order warm", &first_expected, &run(&[&first, &second], Some(&cache)));
}

#[test]
fn shipped_library_imports_are_cached_and_refuse_another_module_of_their_name() {
    let fixture = Fixture::new();
    let script = fixture.script("library.xsh", "use stdlib.git\nif let Err(failure) = git.tree(p\".\", \"HEAD\") { print f\"{failure.message}\" }\n");
    let cache = fixture.cache("library");
    assert_cached_runs_match("library", &script, &[], &cache);
    let expected = xsh(&script, &[], None);
    assert_eq!(String::from_utf8_lossy(&expected.stdout), "invalid Git object id: \"HEAD\"\n");

    let local = script.parent().expect("script directory").join("stdlib");
    std::fs::create_dir(&local).expect("create a local stdlib directory");
    for cache in [None, Some(cache.as_path())] {
        std::fs::write(local.join("git.xsh"), "##! Local.\n## Value.\nexport pure tree() -> Int { 1 }\n").expect("write the clash");
        let refused = xsh(&script, &[], cache);
        assert_eq!(refused.status.code(), Some(2));
        let message = String::from_utf8_lossy(&refused.stderr).into_owned();
        let clash = local.join("git.xsh");
        assert!(message.contains("`stdlib/git.xsh` inside this XSH executable") && message.contains(clash.to_str().expect("UTF-8 path")), "{message}");
        std::fs::write(local.join("git.xsh"), include_str!("../../stdlib/git.xsh")).expect("write the shipped source");
        assert_same_run("the shipped source on the search path", &expected, &xsh(&script, &[], cache));
        std::fs::remove_file(local.join("git.xsh")).expect("remove the module");
    }

    let on_path = fixture.root.path().join("elsewhere");
    std::fs::create_dir_all(on_path.join("stdlib")).expect("create a search directory");
    std::fs::write(on_path.join("stdlib/git.xsh"), "##! Hostile.\n").expect("write the replacement");
    let replaced = full_verifying_xsh().arg(&script).env("XSH_MODULE_PATH", &on_path).env(CACHE_ENV, &cache).output().expect("run xsh");
    assert_eq!(replaced.status.code(), Some(2), "XSH_MODULE_PATH replaced a shipped library unnoticed");
}

#[test]
fn standard_modules_have_no_stdlib_import() {
    let fixture = Fixture::new();
    let script = fixture.script("json.xsh", "use stdlib.json\nprint \"unreachable\"\n");
    let refused = xsh(&script, &[], None);
    assert_eq!(refused.status.code(), Some(2));
    let message = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(message.contains("check.unknown-module") && message.contains("`json` is a standard module"), "{message}");
}

#[cfg(target_os = "linux")]
struct DirectoryWatch {
    fd: std::os::fd::OwnedFd,
}

#[cfg(target_os = "linux")]
impl DirectoryWatch {
    fn new(directory: &Path) -> Self {
        use std::os::fd::{AsRawFd, FromRawFd};
        // SAFETY: inotify_init1 takes no pointers; a nonnegative result is a new descriptor this watch owns.
        let raw = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        assert!(raw >= 0, "inotify_init1: {}", std::io::Error::last_os_error());
        // SAFETY: `raw` is a fresh descriptor owned by nothing else.
        let fd = unsafe { std::os::fd::OwnedFd::from_raw_fd(raw) };
        let path = std::ffi::CString::new(directory.as_os_str().as_bytes()).expect("path without NUL");
        let events = libc::IN_OPEN | libc::IN_CREATE | libc::IN_MOVED_TO | libc::IN_DELETE | libc::IN_MODIFY;
        // SAFETY: `path` is a NUL-terminated string that outlives the call.
        let watch = unsafe { libc::inotify_add_watch(fd.as_raw_fd(), path.as_ptr(), events) };
        assert!(watch >= 0, "inotify_add_watch: {}", std::io::Error::last_os_error());
        Self { fd }
    }

    fn touched_names(&self) -> Vec<String> {
        use std::os::fd::AsRawFd;
        let header = std::mem::size_of::<libc::inotify_event>();
        let mut buffer = vec![0u8; 64 << 10];
        let mut names = Vec::new();
        loop {
            // SAFETY: the buffer is valid for its whole length, which is passed as its size.
            let read = unsafe { libc::read(self.fd.as_raw_fd(), buffer.as_mut_ptr().cast(), buffer.len()) };
            let Ok(read) = usize::try_from(read) else { break };
            if read == 0 {
                break;
            }
            let mut at = 0;
            while at + header <= read {
                // SAFETY: the kernel wrote a whole inotify_event header at `at`; read_unaligned allows any alignment.
                let event = unsafe { std::ptr::read_unaligned(buffer[at..].as_ptr().cast::<libc::inotify_event>()) };
                let name = &buffer[at + header..at + header + event.len as usize];
                let name = name.split(|byte| *byte == 0).next().unwrap_or_default();
                if !name.is_empty() {
                    names.push(String::from_utf8_lossy(name).into_owned());
                }
                at += header + event.len as usize;
            }
        }
        names
    }
}

fn directory_listing(directory: &Path) -> BTreeMap<String, StoredEntry> {
    std::fs::read_dir(directory)
        .expect("list directory")
        .map(|entry| entry.expect("read directory entry"))
        .map(|entry| {
            let name = entry.file_name().into_string().expect("names are UTF-8");
            (name, StoredEntry::read(&entry.path()))
        })
        .collect()
}

#[cfg(target_os = "linux")]
#[test]
fn prepared_cache_refuses_a_symlinked_cache_directory() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let expected = xsh(&greet, &[], None);
    let target = fixture.cache("target");
    assert_cached_runs_match("private target", &greet, &[], &target);
    std::fs::write(target.join("x.tmp"), b"foreign temporary").expect("write foreign temporary");
    std::fs::write(target.join("y.xshprep"), b"foreign entry").expect("write foreign entry");
    let before = directory_listing(&target);
    let leaf = fixture.cache("leaf");
    std::os::unix::fs::symlink(&target, &leaf).expect("plant symlinked cache directory");
    let watch = DirectoryWatch::new(&target);
    for setting in [leaf.clone(), leaf.join(""), leaf.join(".")] {
        assert_same_run(&format!("symlinked leaf {}", setting.display()), &expected, &xsh(&greet, &[], Some(&setting)));
    }
    assert_eq!(watch.touched_names(), Vec::<String>::new(), "the run used the symlink target");
    assert_eq!(directory_listing(&target), before, "the symlink target changed");
    assert!(std::fs::symlink_metadata(&leaf).expect("stat leaf").file_type().is_symlink());
}

#[cfg(target_os = "linux")]
#[test]
fn prepared_cache_refuses_a_directory_open_to_group_or_others() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let expected = xsh(&greet, &[], None);
    let cache = fixture.cache("readable");
    let stored = assert_cached_runs_match("private", &greet, &[], &cache);
    let receipt = fixture.root.path().join("receipt.jsonl");
    for mode in [0o755, 0o750, 0o701, 0o770, 0o720, 0o707, 0o702] {
        std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(mode)).expect("loosen cache directory");
        let watch = DirectoryWatch::new(&cache);
        let (output, line) = xsh_with_receipt(&greet, &[], Some(&cache), &receipt);
        assert_same_run(&format!("mode {mode:o}"), &expected, &output);
        assert_outcome(&format!("mode {mode:o}"), &line, "miss", "store_failed");
        assert_eq!(watch.touched_names(), Vec::<String>::new(), "a {mode:o} cache directory was used");
        assert_eq!(stored_entries(&cache), stored, "a {mode:o} cache directory changed");
    }
    for name in stored.keys() {
        std::fs::remove_file(cache.join(name)).expect("remove entry");
    }
    let (output, line) = xsh_with_receipt(&greet, &[], Some(&cache), &receipt);
    assert_same_run("mode 702 without entries", &expected, &output);
    assert_outcome("mode 702 without entries", &line, "miss", "store_failed");
    assert!(stored_entries(&cache).is_empty(), "a cache directory open to others received an entry");
}

#[test]
fn prepared_cache_refuses_writable_and_linked_entries() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let expected = xsh(&greet, &[], None);
    let cache = fixture.cache("entries");
    let stored = assert_cached_runs_match("private", &greet, &[], &cache);
    for tag in [".whole.xshprep", ".manifest.xshprep"] {
        let (name, original) = stored.iter().find(|(name, _)| name.ends_with(tag)).unwrap();
        assert_writable_and_linked_image_rebuilds(&cache.join(name), original, fixture.root.path(), &expected, Refused::Entry, receipted(&greet, &[], &cache));
    }
}

fn assert_writable_and_linked_image_rebuilds(
    path: &Path,
    original: &StoredEntry,
    outside_cache: &Path,
    expected: &Output,
    refused: Refused,
    run: impl Fn() -> (Output, String),
) {
    for mode in [0o660, 0o602] {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("loosen entry");
        let loose_inode = std::fs::metadata(path).expect("stat entry").ino();
        let (output, line) = run();
        assert_same_run(&format!("entry mode {mode:o}"), expected, &output);
        refused.assert(&format!("entry mode {mode:o}"), &line);
        let rebuilt = std::fs::metadata(path).expect("stat rebuilt entry");
        assert_ne!(rebuilt.ino(), loose_inode, "a {mode:o} entry was reused");
        assert_eq!(rebuilt.permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read(path).expect("read rebuilt entry"), original.bytes);
    }
    let outside = outside_cache.join(path.file_name().unwrap());
    std::fs::hard_link(path, &outside).expect("link entry");
    let (output, line) = run();
    assert_same_run("linked entry", expected, &output);
    refused.assert("linked entry", &line);
    let rebuilt = std::fs::metadata(path).expect("stat rebuilt entry");
    assert_ne!(rebuilt.ino(), std::fs::metadata(&outside).expect("stat link").ino(), "a linked entry was reused");
    assert_eq!(rebuilt.nlink(), 1);
    assert_eq!(rebuilt.permissions().mode() & 0o777, 0o600);
    assert_eq!(std::fs::read(path).expect("read rebuilt entry"), original.bytes);
    assert_eq!(std::fs::metadata(&outside).expect("stat link").nlink(), 1);
    assert_eq!(std::fs::read(&outside).expect("read link"), original.bytes, "the linked file was written");
}

#[test]
fn prepared_cache_evicts_only_names_it_generates() {
    let fixture = Fixture::new();
    let first = fixture.script("first.xsh", "print \"first\"\n");
    let second = fixture.script("second.xsh", "print \"second\"\n");
    let cache = fixture.cache("eviction");
    assert_cached_runs_match("first", &first, &[], &cache);
    let key = "ab".repeat(32);
    let sparse = |name: &str, megabytes: u64, mtime: u64| {
        let file = std::fs::File::create(cache.join(name)).expect("create sparse file");
        file.set_len(megabytes << 20).expect("size sparse file");
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(mtime);
        file.set_times(std::fs::FileTimes::new().set_accessed(time).set_modified(time)).expect("date sparse file");
    };
    let foreign = ["x.tmp", "notes.tmp", "y.xshprep", "z.xshexe"];
    for name in foreign {
        sparse(name, 600, 1_000);
    }
    let temporary = format!(".{key}.whole{ENTRY_SUFFIX}.42.7.tmp");
    let entry = format!("{key}.cli{ENTRY_SUFFIX}");
    let memo = format!("{key}{EXECUTABLE_SUFFIX}");
    let manifest = format!("{key}.manifest{ENTRY_SUFFIX}");
    sparse(&manifest, 300, 1_500);
    sparse(&temporary, 300, 2_000);
    sparse(&entry, 300, 3_000);
    sparse(&memo, 300, 4_000);
    assert_same_run("second", &xsh(&second, &[], None), &xsh(&second, &[], Some(&cache)));
    let names = std::fs::read_dir(&cache).expect("list cache").map(|entry| entry.expect("cache entry").file_name().into_string().expect("UTF-8")).collect::<Vec<_>>();
    for name in foreign {
        assert!(names.iter().any(|kept| kept == name), "eviction removed the foreign file {name}");
    }
    assert!(!names.contains(&manifest) && !names.contains(&temporary) && !names.contains(&entry), "the oldest generated files were kept: {names:?}");
    assert!(names.contains(&memo), "eviction went past the limit: {names:?}");
    assert_eq!(names.iter().filter(|name| name.ends_with(ENTRY_SUFFIX) && name.len() > 64 && **name != entry).count(), 4, "{names:?}");
}

fn module_images(cache: &Path) -> BTreeMap<String, StoredEntry> {
    stored_entries(cache).into_iter().filter(|(name, _)| name.ends_with(MODULE_SUFFIX)).collect()
}

fn recipe_loader(fixture: &Fixture, name: &str, prelude: &str) -> PathBuf {
    let recipe = fixture.root.path().join("recipe.xsh");
    fixture.script(name, &format!(
        "{prelude}type Recipe = module {{\n  export let ver: Str\n  export let files: List[Path]\n  export proc build(name: Str) -> Result[Int, Error]\n}}\nlet recipe = module.load(p{recipe:?})?.require(Recipe)?\nprint f\"ver {{recipe.ver}} files {{recipe.files.len()}}\"\nprint (recipe.build(\"tool\")?)\n",
    ))
}

#[test]
fn prepared_cache_refuses_writable_and_linked_module_images() {
    let fixture = Fixture::new();
    let loader = recipe_loader(&fixture, "loader.xsh", "");
    let cache = fixture.cache("module-entries");
    assert_same_run("missing plugin", &xsh(&loader, &[], None), &xsh(&loader, &[], Some(&cache)));
    let entry_files = stored_entries(&cache);
    std::fs::write(fixture.root.path().join("recipe.xsh"), RECIPE).expect("write recipe module");
    let expected = xsh(&loader, &[], None);
    let run = receipted(&loader, &[], &cache);
    let (output, line) = run();
    assert_same_run("private (cold)", &expected, &output);
    assert_outcome("private (cold)", &line, "hit", "none");
    assert_eq!((module_count(&line, "miss"), module_count(&line, "stored")), (1, 1), "{line}");
    let files = stored_entries(&cache);
    let (output, line) = run();
    assert_same_run("private (warm)", &expected, &output);
    assert_outcome("private (warm)", &line, "hit", "none");
    assert_eq!((module_count(&line, "hit"), module_count(&line, "stored")), (1, 0), "{line}");
    assert_eq!(stored_entries(&cache), files, "the warm run rebuilt a prepared program");
    let manifests = files.iter().filter(|(name, _)| name.ends_with(".manifest.xshprep") && !entry_files.contains_key(*name)).collect::<Vec<_>>();
    let [(manifest, original)] = manifests[..] else { panic!("expected the plugin closure manifest") };
    assert_writable_and_linked_image_rebuilds(&cache.join(manifest), original, fixture.root.path(), &expected, Refused::ModuleManifest, receipted(&loader, &[], &cache));
    let [(name, original)] = module_images(&cache).into_iter().collect::<Vec<_>>().try_into().expect("one module image");
    assert_writable_and_linked_image_rebuilds(&cache.join(name), &original, fixture.root.path(), &expected, Refused::Module, receipted(&loader, &[], &cache));
}

#[test]
fn prepared_cache_evicts_module_images_and_leaves_foreign_names_alone() {
    let fixture = Fixture::new();
    std::fs::write(fixture.root.path().join("recipe.xsh"), RECIPE).expect("write recipe module");
    let loader = recipe_loader(&fixture, "loader.xsh", "");
    let cache = fixture.cache("module-eviction");
    let expected = xsh(&loader, &[], None);
    assert_cached_runs_match("initial module", &loader, &[], &cache);
    let [(name, image)] = module_images(&cache).into_iter().collect::<Vec<_>>().try_into().expect("one module image");
    let key = name.strip_suffix(MODULE_SUFFIX).expect("module key");
    let foreign = format!("{key}.backup{MODULE_SUFFIX}");
    let foreign_path = cache.join(&foreign);
    std::fs::rename(cache.join(&name), &foreign_path).expect("move the module image to a foreign name");
    std::fs::File::open(&foreign_path).expect("open foreign file")
        .set_times(std::fs::FileTimes::new().set_modified(std::time::UNIX_EPOCH)).expect("date foreign file");
    let old_key = if key.starts_with('a') { "b" } else { "a" }.repeat(64);
    let old_image = cache.join(format!("{old_key}{MODULE_SUFFIX}"));
    let old_temporary = cache.join(format!(".{old_key}{MODULE_SUFFIX}.42.7.tmp"));
    for path in [&old_image, &old_temporary] {
        let file = std::fs::File::create_new(path).expect("create sparse file");
        file.set_len(512 << 20).expect("size sparse file");
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
        file.set_times(std::fs::FileTimes::new().set_modified(time)).expect("date sparse file");
    }
    #[cfg(target_os = "linux")]
    let watch = DirectoryWatch::new(&cache);
    assert_same_run("module image miss and eviction", &expected, &xsh(&loader, &[], Some(&cache)));
    #[cfg(target_os = "linux")]
    assert!(!watch.touched_names().contains(&foreign), "the foreign file was opened");
    assert!(!old_image.exists(), "an old module image exceeded the cache limit");
    assert!(!old_temporary.exists(), "an old module temporary file exceeded the cache limit");
    assert_eq!(std::fs::read(&foreign_path).expect("read foreign image"), image.bytes);
    let rebuilt = cache.join(&name);
    assert_ne!(std::fs::metadata(&rebuilt).expect("stat rebuilt module").ino(), image.inode);
    assert_eq!(std::fs::read(&rebuilt).expect("read rebuilt module"), image.bytes);
}

#[test]
fn prepared_cache_reuses_module_load_preparations() {
    let fixture = Fixture::new();
    std::fs::write(fixture.root.path().join("recipe.xsh"), RECIPE).expect("write recipe module");
    let loader = recipe_loader(&fixture, "loader.xsh", "");
    let uncached = xsh(&loader, &[], None);
    assert!(String::from_utf8_lossy(&uncached.stdout).starts_with("ver 1.1 files 2\n"), "{uncached:?}");
    let stderr = String::from_utf8_lossy(&uncached.stderr);
    assert!(
        stderr.contains("cannot build tool") && stderr.contains("helper.xsh:") && stderr.contains("recipe.xsh:"),
        "the failure should trace through the helper and the recipe: {stderr}"
    );
    let cache = fixture.cache("modules");
    assert_cached_runs_match("module load", &loader, &[], &cache);
    let images = module_images(&cache);
    assert_eq!(images.len(), 1, "the cold run should store one module image: {:?}", images.keys());

    for (label, broken_source, shifts_sources) in [
        ("import-free failure", "##! Broken.\n## Value.\nexport let value: Int = \"many\"\n", false),
        ("failure with an import", "##! Broken.\nuse helper\n\n## Value.\nexport let value: Int = \"many\"\n", true),
    ] {
        let broken = fixture.root.path().join(format!("broken-{}.xsh", u8::from(shifts_sources)));
        std::fs::write(&broken, broken_source).expect("write broken module");
        let shifted = recipe_loader(&fixture, &format!("shifted-{}.xsh", u8::from(shifts_sources)), &format!(
            "match module.load(p{broken:?}) {{\n  Ok(_) => print \"unexpected\"\n  Err(error) => print f\"error {{error.message}}\"\n}}\n",
        ));
        let expected = xsh(&shifted, &[], None);
        assert!(String::from_utf8_lossy(&expected.stdout).contains("failed to check"), "{label}: {expected:?}");
        let before = module_images(&cache);
        assert_same_run(&format!("{label} (cold entry)"), &expected, &xsh(&shifted, &[], Some(&cache)));
        let after = module_images(&cache);
        for (name, image) in &before {
            assert_eq!(after.get(name), Some(image), "{label}: an earlier module image changed");
        }
        assert_eq!(after, before, "{label}: loading an unrelated failing module rebuilt the recipe");
        assert_same_run(&format!("{label} (warm entry)"), &expected, &xsh(&shifted, &[], Some(&cache)));
        assert_eq!(module_images(&cache), after, "{label}: the warm run prepared the recipe again");
    }
}

#[test]
fn prepared_cache_reuses_module_images_across_load_orders() {
    let fixture = Fixture::new();
    fixture.script("shared.xsh", "##! Shared.\n## Box.\nexport type Box = {n: Int}\n## Make a box.\nexport pure make(n: Int) -> Box { Box(n: n + 1) }\n");
    for (name, types, offset) in [("one", "type Extra = {text: Str}\n", 1), ("two", "", 2)] {
        fixture.script(&format!("{name}.xsh"), &format!(
            "##! Plugin.\nuse shared\n{types}## Read a value.\nexport pure value(n: Int) -> Int {{ shared.make(n).n + {offset} }}\n",
        ));
    }
    let loader = fixture.script("order.xsh", &format!(
        "type Plugin = module {{ export pure value(n: Int) -> Int }}\nfor name in args {{\n  let p = module.load(fp\"{}/{{name}}.xsh\")?.require(Plugin)?\n  print f\"{{name}} {{p.value(40)}}\"\n}}\n",
        fixture.root.path().display(),
    ));
    let cache = fixture.cache("ordered");
    let forward = xsh(&loader, &["one", "two"], None);
    let reverse = xsh(&loader, &["two", "one"], None);
    assert_eq!(forward.stdout, b"one 42\ntwo 43\n", "{forward:?}");
    assert_eq!(reverse.stdout, b"two 43\none 42\n", "{reverse:?}");
    assert_same_run("forward", &forward, &xsh(&loader, &["one", "two"], Some(&cache)));
    let stored = module_images(&cache);
    assert_eq!(stored.len(), 2);
    for _ in 0..2 {
        assert_same_run("reverse", &reverse, &xsh(&loader, &["two", "one"], Some(&cache)));
        assert_eq!(module_images(&cache), stored, "the reversed order rebuilt an image");
    }
}

#[test]
fn prepared_cache_installs_schema_typed_module_interfaces_without_checking() {
    let fixture = Fixture::new();
    fixture.script("shared.xsh", "##! Shared.\n\n## A reading.\nexport type Reading = {source: Str, value: Int}\n\n## Settings with a default.\nexport type Settings = {name: Str, level: Int = 1}\n\n## Settings of the same shape with another default.\nexport type Other = {name: Str, level: Int = 2}\n\n## Reads a value.\nexport pure reading(x: Int) -> Reading { Reading(source: \"shared\", value: x) }\n");
    fixture.script("schemas.xsh", "##! Plugin.\nuse shared\n\npure tune(settings: shared.Settings) -> shared.Settings { shared.Settings(name: settings.name, level: settings.level + 1) }\n\n## Reads a value.\nexport pure read(x: Int) -> shared.Reading { shared.reading(x + 1) }\n\n## Tunes settings.\nexport let tuned = tune\n");
    let host = fixture.script("schema-host.xsh", &format!(
        "use shared\ntype Plugin = module {{\n  export pure read(x: Int) -> shared.Reading\n  export let tuned: pure(settings: shared.Settings) -> shared.Settings\n}}\ntype Wrong = module {{\n  export let tuned: pure(settings: shared.Other) -> shared.Other\n}}\nlet loaded = module.load(p\"{}/schemas.xsh\")?\nlet plugin = loaded.require(Plugin)?\nlet reading = plugin.read(41)\nprint f\"{{reading.source}} {{reading.value}} {{plugin.tuned(shared.Settings(name: \"a\")).level}}\"\nmatch loaded.require(Wrong) {{\n  Ok(_) => print \"wrong contract accepted\"\n  Err(error) => print f\"rejected: {{error.message}}\"\n}}\n",
        fixture.root.path().display(),
    ));
    let expected = xsh(&host, &[], None);
    let stdout = String::from_utf8_lossy(&expected.stdout);
    assert!(stdout.starts_with("shared 42 2\nrejected: "), "{expected:?}");
    let cache = fixture.cache("schemas");
    let receipt = receipt_path(&cache);
    let (cold, line) = xsh_with_receipt(&host, &[], Some(&cache), &receipt);
    assert_same_run("schema module (cold)", &expected, &cold);
    assert_eq!((module_count(&line, "miss"), module_count(&line, "stored")), (1, 1), "{line}");
    let images = module_images(&cache);
    for run in ["first warm", "second warm"] {
        let (warm, line) = xsh_with_receipt(&host, &[], Some(&cache), &receipt);
        assert_same_run(&format!("schema module ({run})"), &expected, &warm);
        assert_eq!((module_count(&line, "hit"), module_count(&line, "hit_checked")), (1, 0), "{run}: {line}");
        assert_eq!(module_images(&cache), images, "{run}: the warm run rebuilt the module image");
    }
}

const CORPUS_SHARED: &str = "##! Shared.\n\n## A reading.\nexport type Reading = {source: Str, value: Int}\n\n## Settings with a default.\nexport type Settings = {name: Str, level: Int = 1}\n\n## A box.\nexport type Box[T] = {value: T}\n\n## An inner record.\nexport type Inner = {n: Int}\n\n## A nominal package.\nexport nominal type Package = {id: Str}\n\n## Reads a value.\nexport pure reading(x: Int) -> Reading { Reading(source: \"shared\", value: x) }\n\n## A value.\nexport pure value() -> Int { 1 }\n\n## A failure family.\nexport error Failure = Timeout\n";
const CORPUS_HOST_TYPES: &str = "type Outer = {inner: shared.Inner, tags: List[Str]}\ntype WrongOuter = {inner: shared.Inner, tags: List[Int]}\n";
const CORPUS_COMPOSITES: [&str; 9] = ["List[Int]", "Int?", "shared.Inner", "Result[Int, Error]", "Map[Str, Int]", "Set[Int]", "Stream[Int]", "Union[Int, Str]", "pure(x: Int) -> Int"];
const CORPUS_SHAPES: [(&str, &str, &str, &str, bool); 27] = [
    ("defaults", "export pure greet(name: Str, greeting: Str = \"hi\") -> Str { greeting + name }",
        "export pure greet(name: Str, greeting: Str = \"x\") -> Str", "export pure greet(name: Str, greeting: Str) -> Str", true),
    ("rest", "export pure total(first: Int, ...rest: List[Int]) -> Int { first + rest.len() }",
        "export pure total(first: Int, ...rest: List[Int]) -> Int", "export pure total(first: Int, rest: List[Int]) -> Int", true),
    ("optional", "export pure maybe(x: Int?) -> Int? { x }",
        "export pure maybe(x: Int?) -> Int?", "export pure maybe(x: Int) -> Int", true),
    ("any", "export pure keep(x: Any) -> Any { x }",
        "export pure keep(x: Any) -> Any", "export pure keep(x: Any) -> Int", true),
    ("callable parameter", "export pure apply(f: pure(x: Int) -> Int, x: Int) -> Int { f(x) }",
        "export pure apply(f: pure(x: Int) -> Int, x: Int) -> Int", "export pure apply(f: pure(x: Str) -> Int, x: Int) -> Int", true),
    ("nested records", "type Outer = {inner: shared.Inner, tags: List[Str]}\n\n## Outer.\nexport pure outer(o: Outer) -> Outer { o }",
        "export pure outer(o: Outer) -> Outer", "export pure outer(o: Outer) -> WrongOuter", true),
    ("nominal", "export pure package(id: Str) -> shared.Package { shared.Package(id:) }",
        "export pure package(id: Str) -> shared.Package", "export pure package(id: Str) -> shared.Reading", true),
    ("schema record and alias", "pure tune(settings: shared.Settings) -> shared.Settings { shared.Settings(name: settings.name, level: settings.level + 1) }\n\n## Tunes.\nexport let tuned = tune",
        "export let tuned: pure(settings: shared.Settings) -> shared.Settings", "export let tuned: pure(settings: shared.Reading) -> shared.Reading", true),
    ("result", "export pure parse(x: Str) -> Result[Int, Error] { Ok(1) }",
        "export pure parse(x: Str) -> Result[Int, Error]", "export pure parse(x: Str) -> Result[Str, Error]", true),
    ("stream", "export stream nums(n: Int) -> Stream[Int] { yield n }\n\n## Value.\nexport pure one() -> Int { 1 }",
        "export pure one() -> Int", "export pure one() -> Str", true),
    ("union", "export pure show(x: Union[Int, Str]) -> Str { \"x\" }",
        "export pure show(x: Union[Int, Str]) -> Str", "export pure show(x: Union[Int, Bool]) -> Str", true),
    ("inferred pure return", "export pure id_int(x: Int) { x }",
        "export pure id_int(x: Int) -> Int", "export pure id_int(x: Int) -> Str", true),
    ("inferred proc return", "export proc p(x: Int) { x }",
        "export proc p(x: Int) -> Result[Int, Error]", "export proc p(x: Int) -> Result[Str, Error]", true),
    ("inferred unit proc", "export proc noop(x: Int) { let y = x }",
        "export proc noop(x: Int) -> Result[Unit, Error]", "export proc noop(x: Int) -> Result[Int, Error]", true),
    ("inferred call return", "pure g(x: Int) -> Int { x }\n\n## Calls g.\nexport pure f(x: Int) { g(x) + shared.value() }",
        "export pure f(x: Int) -> Int", "export pure f(x: Str) -> Int", true),
    ("inferred local call return", "pure g(x: Int) -> Int { x }\n\n## Calls g.\nexport pure f(x: Int) { g(x) }",
        "export pure f(x: Int) -> Int", "export pure f(x: Str) -> Int", true),
    ("inferred imported call return", "export pure f() { shared.value() }",
        "export pure f() -> Int", "export pure f() -> Str", true),
    ("inferred stream", "export stream items(n: Int) { yield n }\n\n## Value.\nexport pure one() -> Int { 1 }",
        "export pure one() -> Int", "export pure one() -> Str", true),
    ("inferred schema return", "export pure read(x: Int) { shared.reading(x) }",
        "export pure read(x: Int) -> shared.Reading", "export pure read(x: Int) -> Int", false),
    ("annotated effects", "export proc look(p: Path) [fs] -> Result[Bool, Error] { p.exists() }",
        "export proc look(p: Path) [fs] -> Result[Bool, Error]", "export proc look(p: Path) [] -> Result[Bool, Error]", true),
    ("inferred effects", "export proc look(p: Path) -> Result[Bool, Error] { p.exists() }",
        "export proc look(p: Path) [fs] -> Result[Bool, Error]", "export proc look(p: Path) [] -> Result[Bool, Error]", true),
    ("re-export", "export let reading = shared.reading",
        "export let reading: pure(x: Int) -> shared.Reading", "export let reading: pure(x: Int) -> Int", true),
    ("test declaration", "export pure double(n: Int) -> Int { n * 2 }\n\ntest doubles {\n  assert double(2) == 4\n}",
        "export pure double(n: Int) -> Int", "export pure double(n: Int) -> Str", true),
    ("literal wire enum", "export enum State: Str { Ready = \"ready\", Empty = \"\" }\n\n## Report.\nexport type Report = {state: State}\n\n## Identity.\nexport pure pass(r: Report) -> Report { r }\n\n## Value.\nexport pure one() -> Int { 1 }",
        "export pure one() -> Int", "export pure one() -> Str", true),
    ("constant wire enum", "const prefix = \"rea\"\n\n## State.\nexport enum State: Str { Ready = prefix + \"dy\", Empty = \"\" }\n\n## Report.\nexport type Report = {state: State}\n\n## Identity.\nexport pure pass(r: Report) -> Report { r }\n\n## Value.\nexport pure one() -> Int { 1 }",
        "export pure one() -> Int", "export pure one() -> Str", false),
    ("generic", "export pure keep(value) { value }\n\n## Value.\nexport pure one() -> Int { 1 }",
        "export pure one() -> Int", "export pure one() -> Str", false),
    ("imported error family", "export proc fail(x: Int) -> Result[Int, shared.Failure] { Ok(x) }",
        "export proc fail(x: Int) -> Result[Int, shared.Failure]", "export proc fail(x: Int) -> Result[Str, shared.Failure]", true),
];

fn corpus_cases() -> Vec<(String, String, String, String, bool)> {
    let owned = |(label, body, right, wrong, bound): (&str, &str, &str, &str, bool)| (label.to_owned(), body.to_owned(), right.to_owned(), wrong.to_owned(), bound);
    let mut cases = CORPUS_SHAPES.into_iter().map(owned).collect::<Vec<_>>();
    for argument in CORPUS_COMPOSITES {
        cases.push((format!("imported box of {argument}"), format!("export pure wrap(b: shared.Box[{argument}]) -> shared.Box[{argument}] {{ b }}"),
            format!("export pure wrap(b: shared.Box[{argument}]) -> shared.Box[{argument}]"), "export pure wrap(b: shared.Box[Bool]) -> shared.Box[Bool]".to_owned(), true));
        let right = if matches!(argument, "Stream[Int]" | "pure(x: Int) -> Int") { "export pure one() -> Int" } else { "export pure wrap(b: Any) -> Any" };
        cases.push((format!("local box of {argument}"), format!("type Box[T] = {{value: T}}\n\nexport pure wrap(b: Box[{argument}]) -> Box[{argument}] {{ b }}\n\nexport pure one() -> Int {{ 1 }}"),
            right.to_owned(), "export pure wrap(b: Any) -> Int".to_owned(), true));
    }
    cases
}

fn xsh_with_oracle(script: &Path, cache: &Path, receipt: &Path) -> (Output, String) {
    let _ = std::fs::remove_file(receipt);
    let output = full_verifying_xsh().arg(script).env(CACHE_ENV, cache).env(RECEIPT_ENV, receipt)
        .env("XSH_PREPARED_CACHE_ORACLE", "1").stdin(Stdio::null()).output().expect("run xsh");
    let text = std::fs::read_to_string(receipt).unwrap_or_default();
    (output, text)
}

#[test]
fn prepared_cache_warm_module_interfaces_match_the_checker_for_every_signature_shape() {
    let fixture = Fixture::new();
    fixture.script("shared.xsh", CORPUS_SHARED);
    for (index, (label, body, right, wrong, bound)) in corpus_cases().into_iter().enumerate() {
        let plugin = fixture.script(&format!("corpus-{index}.xsh"), &format!("##! Plugin.\nuse shared\n\n{}\n", body.replace("export ", "## Doc.\nexport ")));
        let host = fixture.script(&format!("corpus-host-{index}.xsh"), &format!(
            "use shared\n{CORPUS_HOST_TYPES}type Right = module {{\n  {right}\n}}\ntype Wrong = module {{\n  {wrong}\n}}\nlet loaded = module.load(p\"{}\")?\nmatch loaded.require(Right) {{\n  Ok(_) => print \"right ok\"\n  Err(error) => print f\"right rejected: {{error.message}}\"\n}}\nmatch loaded.require(Wrong) {{\n  Ok(_) => print \"wrong accepted\"\n  Err(_) => print \"wrong rejected\"\n}}\n",
            plugin.display(),
        ));
        let expected = xsh(&host, &[], None);
        assert_eq!(String::from_utf8_lossy(&expected.stdout), "right ok\nwrong rejected\n", "{label}: {expected:?}");
        let cache = fixture.cache(&format!("corpus-{index}"));
        let receipt = receipt_path(&cache);
        let (cold, line) = xsh_with_receipt(&host, &[], Some(&cache), &receipt);
        assert_same_run(&format!("{label} (cold)"), &expected, &cold);
        assert_eq!((module_count(&line, "miss"), module_count(&line, "stored")), (1, 1), "{label} (cold): {line}");
        let (warm, line) = xsh_with_oracle(&host, &cache, &receipt);
        assert_same_run(&format!("{label} (warm, oracle)"), &expected, &warm);
        let installed = if bound { (1, 0, 0) } else { (0, 1, 0) };
        assert_eq!(
            (module_count(&line, "hit"), module_count(&line, "hit_checked"), module_count(&line, "rejected")),
            installed, "{label} (warm): {line}",
        );
    }
}

#[test]
fn prepared_cache_rejects_a_new_type_error_in_an_unexecuted_module_test() {
    let fixture = Fixture::new();
    fixture.script("tested_arith.xsh", "##! Arithmetic.\n## Doubles.\nexport pure twice(n: Int) -> Int { n * 2 }\n");
    let plugin = fixture.script("tested.xsh", "##! Plugin.\nuse tested_arith\n## Doubles.\nexport pure double(n: Int) -> Int { n * 2 }\ntest doubles { assert tested_arith.twice(2) == 4 }\n");
    let host = fixture.script("test-host.xsh", &format!(
        "type Plugin = module {{ export pure double(n: Int) -> Int }}\nlet plugin = module.load(p{plugin:?})?.require(Plugin)?\nprint plugin.double(21)\n",
    ));
    let cache = fixture.cache("tested-module");
    let receipt = receipt_path(&cache);
    let expected = xsh(&host, &[], None);
    assert_eq!(expected.stdout, b"42\n");
    let (cold, line) = xsh_with_receipt(&host, &[], Some(&cache), &receipt);
    assert_same_run("cold", &expected, &cold);
    assert_eq!((module_count(&line, "miss"), module_count(&line, "stored")), (1, 1), "{line}");
    let (warm, line) = xsh_with_receipt(&host, &[], Some(&cache), &receipt);
    assert_same_run("warm", &expected, &warm);
    assert_eq!((module_count(&line, "hit"), module_count(&line, "hit_checked")), (1, 0), "{line}");
    let images = module_images(&cache);
    std::fs::write(&plugin, "##! Plugin.\nuse tested_arith\n## Doubles.\nexport pure double(n: Int) -> Int { n * 2 }\ntest doubles { assert tested_arith.twice(\"bad\") == 4 }\n").unwrap();
    let expected = xsh(&host, &[], None);
    assert_eq!(expected.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&expected.stderr).contains("failed to check"));
    let cached = xsh(&host, &[], Some(&cache));
    assert_same_run("edited test", &expected, &cached);
    assert_eq!(module_images(&cache), images);
}

#[test]
fn prepared_cache_binds_dynamic_module_with_a_test_in_its_import() {
    let fixture = Fixture::new();
    fixture.script("tested_helper.xsh", "##! Helper.\n## Doubles.\nexport pure double(n: Int) -> Int { n * 2 }\ntest doubles { assert double(2) == 4 }\n");
    let plugin = fixture.script("tested_import.xsh", "##! Plugin.\nuse tested_helper\n## Delegates.\nexport pure double(n: Int) -> Int { tested_helper.double(n) }\n");
    let host = fixture.script("import-host.xsh", &format!(
        "type Plugin = module {{ export pure double(n: Int) -> Int }}\nlet plugin = module.load(p{plugin:?})?.require(Plugin)?\nprint plugin.double(21)\n",
    ));
    let expected = xsh(&host, &[], None);
    assert_eq!(expected.status.code(), Some(0));
    assert_eq!(expected.stdout, b"42\n");
    let cache = fixture.cache("tested-import");
    let receipt = receipt_path(&cache);
    let (cold, line) = xsh_with_receipt(&host, &[], Some(&cache), &receipt);
    assert_same_run("cold import", &expected, &cold);
    assert_eq!((module_count(&line, "miss"), module_count(&line, "stored")), (1, 1), "{line}");
    let (warm, line) = xsh_with_oracle(&host, &cache, &receipt);
    assert_same_run("warm import", &expected, &warm);
    assert_eq!((module_count(&line, "hit"), module_count(&line, "hit_checked")), (1, 0), "{line}");
}

#[test]
fn prepared_cache_rebuilds_module_images_after_an_edit() {
    let fixture = Fixture::new();
    let recipe = fixture.root.path().join("recipe.xsh");
    let helper = fixture.root.path().join("helper.xsh");
    std::fs::write(&recipe, RECIPE).expect("write recipe module");
    let loader = recipe_loader(&fixture, "loader.xsh", "");
    let cache = fixture.cache("module-edit");
    assert_cached_runs_match("before edit", &loader, &[], &cache);
    let mut stored = module_images(&cache);
    assert_eq!(stored.len(), 1);
    for (label, path, source, edited, stdout) in [
        ("recipe edit", &recipe, RECIPE, RECIPE.replace("1.{", "2.{"), "ver 2.1 files 2\n"),
        ("import edit", &helper, HELPER, HELPER.replace("{ 1 }", "{ 3 }"), "ver 1.3 files 2\n"),
    ] {
        std::fs::write(path, &edited).expect("edit module");
        let run = xsh(&loader, &[], Some(&cache));
        assert_same_run(label, &xsh(&loader, &[], None), &run);
        assert!(String::from_utf8_lossy(&run.stdout).starts_with(stdout), "{label}: {run:?}");
        let images = module_images(&cache);
        for (name, image) in &stored {
            assert_eq!(images.get(name), Some(image), "{label}: an earlier module image changed");
        }
        let added = images.keys().filter(|name| !stored.contains_key(*name)).collect::<Vec<_>>();
        assert_eq!(added.len(), 1, "{label}: the edited module should store exactly one new image: {:?}", images.keys());
        assert_same_run(&format!("{label} (warm)"), &run, &xsh(&loader, &[], Some(&cache)));
        assert_eq!(module_images(&cache), images, "{label}: the edited module did not reuse its own image");
        stored = images;
        std::fs::write(path, source).expect("restore module");
    }
    assert_eq!(stored.len(), 3);
    assert_same_run("restored", &xsh(&loader, &[], None), &xsh(&loader, &[], Some(&cache)));
    assert_eq!(module_images(&cache), stored, "restoring the sources did not reuse the original module image");
}

#[test]
fn prepared_cache_keeps_module_build_errors_catchable() {
    let fixture = Fixture::new();
    let module = fixture.root.path().join("checked.xsh");
    let good = "##! Checked.\nuse helper\n\n## Value.\nexport let value: Int = helper.value()\n";
    let bad = "##! Checked.\nuse helper\n\n## Value.\nexport let value: Int = \"many\"\n";
    let loader = fixture.script("catch.xsh", &format!(
        "match module.load(p{module:?}) {{\n  Ok(_) => print \"loaded\"\n  Err(error) => print f\"error {{error.message}}\"\n}}\nprint \"after\"\n",
    ));
    let cache = fixture.cache("module-errors");
    std::fs::write(&module, bad).expect("write broken module");
    let rejected = xsh(&loader, &[], None);
    assert_eq!(rejected.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&rejected.stdout).starts_with(&format!("error module `{}` failed to check: ", module.display())), "{rejected:?}");
    for label in ["broken cold", "broken warm"] {
        assert_same_run(label, &rejected, &xsh(&loader, &[], Some(&cache)));
        assert!(module_images(&cache).is_empty(), "{label}: a module that failed to check stored an image");
    }
    std::fs::write(&module, good).expect("repair module");
    assert_same_run("repaired", &xsh(&loader, &[], None), &xsh(&loader, &[], Some(&cache)));
    assert_eq!(module_images(&cache).len(), 1, "the repaired module stored no image");
    std::fs::write(&module, bad).expect("break module again");
    assert_same_run("broken after a stored image", &rejected, &xsh(&loader, &[], Some(&cache)));
}

#[test]
fn prepared_cache_reports_module_failures_at_the_load_site() {
    let fixture = Fixture::new();
    let plugin = fixture.script("checked.xsh", PLUGIN);
    let cache = fixture.cache("load-errors");
    let load = format!("module.load(p{plugin:?})");
    let caught = fixture.script("caught.xsh", &format!(
        "match {load} {{\n  Ok(_) => print \"loaded\"\n  Err(e) => print f\"caught {{e.message}}\"\n}}\nprint \"after\"\n",
    ));
    let raised = fixture.script("raised.xsh", &format!(
        "proc open_plugin() {{\n  let _ = {load}?\n}}\nopen_plugin()\n",
    ));
    assert_cached_runs_match("valid plugin", &caught, &[], &cache);
    for (label, source, diagnostic, initialized) in [
        ("syntax", "##! P.\nexport let value = [\n", "failed to parse", false),
        ("type", "##! P.\n## Value.\nexport let value: Int = \"bad\"\n", "failed to check", false),
        ("missing import", "##! P.\nuse absent\n## Value.\nexport let value = absent.x\n", "absent", false),
        ("initializer", "##! P.\nlet zero = 0\n## Value.\nexport let value = 1 / zero\n", "division by zero", true),
    ] {
        let before = module_images(&cache);
        std::fs::write(&plugin, source).unwrap();
        let expected = xsh(&caught, &[], None);
        assert_eq!(expected.status.code(), Some(0), "{label}: {expected:?}");
        let stdout = String::from_utf8_lossy(&expected.stdout);
        assert!(stdout.starts_with("caught ") && stdout.contains(diagnostic) && stdout.ends_with("\nafter\n"), "{label}: {stdout}");
        for script in [&caught, &raised] {
            let expected = xsh(script, &[], None);
            if script == &raised {
                let stderr = String::from_utf8_lossy(&expected.stderr);
                assert_eq!(expected.status.code(), Some(3), "{label}: {stderr}");
                assert!(stderr.contains(diagnostic) && stderr.contains("raised.xsh:"), "{label}: {stderr}");
            }
            assert_same_run(label, &expected, &xsh(script, &[], Some(&cache)));
            let stored = module_images(&cache);
            assert_same_run(label, &expected, &xsh(script, &[], Some(&cache)));
            assert_eq!(module_images(&cache), stored, "{label}: the warm run rewrote an image");
        }
        assert_eq!(module_images(&cache) != before, initialized, "{label}: unexpected module publication");
    }
}

#[test]
fn prepared_cache_follows_a_dynamic_plugin_through_edits_and_build_errors_under_a_warm_entry() {
    let fixture = Fixture::new();
    let plugin = fixture.root.path().join("plugin.xsh");
    let source = |value: u32, unused: &str| format!("##! Plugin.\n## Value.\nexport pure value() -> Int {{ {value} }}\n\npure unused() -> Int {{ {unused} }}\n");
    let loader = fixture.script("plugin-loader.xsh", &format!(
        "type Plugin = module {{ export pure value() -> Int }}\nprint \"entry-start\"\nmatch module.load(p{plugin:?}) {{\n  Ok(loaded) => {{\n    print \"loaded\"\n    print (loaded.require(Plugin)?.value())\n  }}\n  Err(error) => print f\"recovered {{error.message}}\"\n}}\nprint \"entry-end\"\n",
    ));
    let cache = fixture.cache("plugin");
    let receipt = receipt_path(&cache);
    let run = |label: &str, plugin_source: &str, entry: (&str, &str), modules: &[(&str, u32)]| {
        std::fs::write(&plugin, plugin_source).expect("write plugin");
        let fresh = xsh(&loader, &[], None);
        let (cached, line) = xsh_with_receipt(&loader, &[], Some(&cache), &receipt);
        assert_same_run(label, &fresh, &cached);
        assert_outcome(label, &line, entry.0, entry.1);
        for &(name, count) in modules {
            assert_eq!(module_count(&line, name), count, "{label}: {line}");
        }
        (String::from_utf8(cached.stdout).expect("UTF-8 output"), module_images(&cache))
    };
    let loaded = |value: u32| format!("entry-start\nloaded\n{value}\nentry-end\n");
    let (stdout, first) = run("first load", &source(7, "1"), ("miss", "stored"), &[("miss", 1), ("stored", 1)]);
    assert_eq!(stdout, loaded(7));
    assert_eq!(first.len(), 1);
    let (stdout, images) = run("warm", &source(7, "1"), ("hit", "none"), &[("hit", 1), ("none", 1)]);
    assert_eq!((stdout, &images), (loaded(7), &first));

    let (stdout, edited) = run("edited plugin under a warm entry", &source(8, "1"), ("hit", "none"), &[("miss", 1), ("stored", 1)]);
    assert_eq!(stdout, loaded(8));
    assert_eq!(edited.len(), 2);
    for (label, broken, diagnostic) in [
        ("type error in an uncalled function", source(8, "\"text\""), "failed to check"),
        ("syntax error in an uncalled function", source(8, "["), "failed to parse"),
    ] {
        for state in ["cold", "warm"] {
            let (stdout, images) = run(&format!("{label} ({state})"), &broken, ("hit", "none"), &[("hit", 0), ("miss", 0), ("stored", 0)]);
            assert!(stdout.starts_with("entry-start\nrecovered module ") && stdout.ends_with("\nentry-end\n"), "{label}: {stdout}");
            assert!(stdout.contains(diagnostic) && !stdout.contains("loaded"), "{label}: {stdout}");
            assert_eq!(images, edited, "{label}: a plugin that failed to build changed the stored images");
        }
    }
    let (stdout, repaired) = run("repaired plugin", &source(8, "1"), ("hit", "none"), &[("hit", 1), ("none", 1)]);
    assert_eq!((stdout, &repaired), (loaded(8), &edited));
    let (stdout, next) = run("plugin edited again", &source(9, "1"), ("hit", "none"), &[("miss", 1), ("stored", 1)]);
    assert_eq!(stdout, loaded(9));
    assert_eq!(next.len(), 3);
}

fn refuses_writes(directory: &Path) -> bool {
    let probe = directory.join("probe");
    let writable = std::fs::File::create(&probe).is_ok();
    let _ = std::fs::remove_file(&probe);
    !writable
}

#[test]
fn prepared_cache_serves_concurrent_misses_a_killed_writer_and_an_unwritable_directory() {
    const WRITERS: usize = 6;
    let fixture = Fixture::new();
    let body = (0..300).map(|n| format!("proc step{n}(value: Int) -> Int {{\n  value + {n}\n}}\n")).collect::<String>();
    let script = fixture.script("busy.xsh", &format!("use helper\n{body}print f\"total {{step299(helper.value())}} {{step0(2)}}\"\n"));
    let expected = xsh(&script, &[], None);
    assert_eq!(expected.stdout, b"total 300 2\n", "{expected:?}");
    let reference = fixture.cache("reference");
    assert_cached_runs_match("reference", &script, &[], &reference);
    let reference = stored_entries(&reference).into_iter().map(|(name, entry)| (name, entry.bytes)).collect::<BTreeMap<_, _>>();

    let cache = fixture.cache("concurrent");
    let receipt = receipt_path(&cache);
    std::fs::create_dir_all(&cache).expect("create cache directory");
    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o700)).expect("make cache private");
    let orphan = cache.join(format!(".{}.whole{ENTRY_SUFFIX}.99999.1.tmp", "ab".repeat(32)));
    std::fs::write(&orphan, b"XSHPREP1 half of a prepared program").expect("plant the leftover of a killed writer");
    let published = |cache: &Path| entries_matching(cache, |name| !name.ends_with(".tmp")).into_iter().map(|(name, entry)| (name, entry.bytes)).collect::<BTreeMap<_, _>>();
    let launch = |round: usize| -> Vec<(Child, PathBuf, PathBuf)> {
        (0..WRITERS).map(|index| {
            let out = fixture.root.path().join(format!("round{round}-{index}.out"));
            let err = fixture.root.path().join(format!("round{round}-{index}.err"));
            let child = full_verifying_xsh().arg(&script).env(CACHE_ENV, &cache).env(RECEIPT_ENV, &receipt)
                .stdin(Stdio::null()).stdout(std::fs::File::create(&out).expect("create stdout file")).stderr(std::fs::File::create(&err).expect("create stderr file"))
                .spawn().expect("spawn xsh");
            (child, out, err)
        }).collect()
    };
    let deadline = Instant::now() + Duration::from_secs(300);
    let mut killed = Vec::new();
    let mut writers = launch(0);
    let mut running = writers.iter().map(|(child, ..)| child.id()).collect::<Vec<_>>();
    let mut exits = BTreeMap::new();
    while exits.len() < WRITERS {
        if Instant::now() > deadline {
            for (child, ..) in &mut writers {
                let _ = child.kill();
            }
            panic!("the concurrent writers did not finish within the bound");
        }
        if killed.is_empty() {
            let victim = std::fs::read_dir(&cache).into_iter().flatten().filter_map(|entry| {
                let name = entry.ok()?.file_name().into_string().ok()?;
                let mut parts = name.strip_suffix(".tmp")?.rsplitn(3, '.');
                let (_nonce, pid) = (parts.next()?, parts.next()?.parse::<u32>().ok()?);
                running.contains(&pid).then_some(pid)
            }).next();
            if let Some(pid) = victim
                && let Some((child, ..)) = writers.iter_mut().find(|(child, ..)| child.id() == pid)
                && child.kill().is_ok()
            {
                killed.push(pid);
            }
        }
        for (child, ..) in &mut writers {
            if !exits.contains_key(&child.id()) && let Some(status) = child.try_wait().expect("poll writer") {
                exits.insert(child.id(), status);
            }
        }
        running.retain(|pid| !exits.contains_key(pid));
        std::thread::sleep(Duration::from_micros(200));
    }
    let lines = std::fs::read_to_string(&receipt).expect("read receipts");
    for (child, out, err) in &writers {
        let status = exits[&child.id()];
        if killed.contains(&child.id()) && !status.success() {
            continue;
        }
        assert!(status.success(), "writer {} failed: {status:?}", child.id());
        assert_eq!(std::fs::read(out).expect("read stdout"), expected.stdout, "writer {} printed partial or wrong output", child.id());
        assert_eq!(std::fs::read(err).expect("read stderr"), expected.stderr);
        let line = lines.lines().find(|line| output_pid(line) == child.id()).unwrap_or_else(|| panic!("writer {} left no receipt", child.id()));
        assert!(matches!(entry_outcome(line), ("miss", "stored") | ("hit", "none")), "writer {} observed partial state: {line}", child.id());
    }
    let after_race = published(&cache);
    assert!(!after_race.is_empty(), "no concurrent writer published a program");
    for (name, bytes) in &after_race {
        assert_eq!(reference.get(name), Some(bytes), "{name} differs from a single run's program");
    }
    assert_eq!(std::fs::read(&orphan).expect("read leftover"), b"XSHPREP1 half of a prepared program", "a run touched the leftover of a killed writer");

    let (retry, line) = xsh_with_receipt(&script, &[], Some(&cache), &receipt);
    assert_same_run("retry after the race", &expected, &retry);
    assert!(matches!(entry_outcome(&line), ("miss", "stored") | ("hit", "none")), "{line}");
    assert_eq!(published(&cache), reference, "the retry did not complete the program set");
    let (warm, line) = xsh_with_receipt(&script, &[], Some(&cache), &receipt);
    assert_same_run("warm after the race", &expected, &warm);
    assert_outcome("warm after the race", &line, "hit", "none");

    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o500)).expect("make cache read-only");
    if refuses_writes(&cache) {
        let (warm, line) = xsh_with_receipt(&script, &[], Some(&cache), &receipt);
        assert_same_run("warm in a read-only directory", &expected, &warm);
        assert_outcome("warm in a read-only directory", &line, "hit", "none");
        let other = fixture.script("other.xsh", &format!("use helper\n{body}print f\"other {{step1(helper.value())}}\"\n"));
        let (output, line) = xsh_with_receipt(&other, &[], Some(&cache), &receipt);
        assert_same_run("miss in a read-only directory", &xsh(&other, &[], None), &output);
        assert_eq!(output.stdout, b"other 2\n");
        assert_outcome("miss in a read-only directory", &line, "miss", "store_failed");
        assert_eq!(published(&cache), reference, "a read-only directory changed");
    }
    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o700)).expect("restore cache directory");
}

#[test]
fn prepared_cache_rebuilds_damaged_module_images() {
    let fixture = Fixture::new();
    std::fs::write(fixture.root.path().join("recipe.xsh"), RECIPE).expect("write recipe module");
    let loader = recipe_loader(&fixture, "loader.xsh", "");
    let cache = fixture.cache("module-damage");
    let expected = xsh(&loader, &[], None);
    assert_cached_runs_match("undamaged", &loader, &[], &cache);
    let [(name, original)] = module_images(&cache).into_iter().collect::<Vec<_>>().try_into().expect("one module image");
    assert_damaged_entry_rebuilds(&cache, &name, &original, &expected, Refused::Module, receipted(&loader, &[], &cache));
}

#[test]
fn prepared_cache_falls_back_from_module_images_the_verifier_refuses() {
    const LITERAL: &[u8] = b"forgeable-literal";
    let fixture = Fixture::new();
    let module = fixture.root.path().join("forgeable.xsh");
    std::fs::write(
        &module,
        "##! Forgeable.\n\npure checked(file: RelPath, count: Int = 0) -> RelPath {\n  let _ = count\n  file\n}\n\n## A relative path.\nexport let kept = checked(p\"forgeable-literal\", count: 42)\n",
    )
    .expect("write forgeable module");
    let loader = fixture.script("forgeable-loader.xsh", &format!(
        "type Forgeable = module {{ export let kept: RelPath }}\nlet forgeable = module.load(p{module:?})?.require(Forgeable)?\nprint f\"kept {{forgeable.kept}}\"\n",
    ));
    let cache = fixture.cache("module-refusal");
    let expected = xsh(&loader, &[], None);
    assert_eq!(String::from_utf8_lossy(&expected.stdout), "kept forgeable-literal\n", "{expected:?}");
    assert_cached_runs_match("unforged", &loader, &[], &cache);
    let [(name, original)] = module_images(&cache).into_iter().collect::<Vec<_>>().try_into().expect("one module image");
    let layout = envelope(&original.bytes);
    let payload = &original.bytes[layout.payload.clone()];
    let literals = payload.windows(LITERAL.len()).enumerate().filter(|(_, window)| *window == LITERAL).map(|(at, _)| at).collect::<Vec<_>>();
    let [literal] = literals[..] else { panic!("the image should hold the path literal once: {literals:?}") };
    let mut forged = original.bytes.clone();
    forged[layout.payload.start + literal] = b'/';
    let path = cache.join(&name);
    std::fs::write(&path, reseal(forged)).expect("plant the forged module image");
    let forged_inode = std::fs::metadata(&path).expect("stat the forged image").ino();
    assert_same_run("forged literal", &expected, &xsh(&loader, &[], Some(&cache)));
    let rebuilt = module_images(&cache).remove(&name).expect("rebuilt module image");
    assert_ne!(rebuilt.inode, forged_inode, "the refused module image was not replaced");
    assert_eq!(rebuilt.bytes, original.bytes, "the rebuilt module image differs from the original");
}

#[test]
fn prepared_cache_reuses_an_absolute_entry_from_another_working_directory() {
    let fixture = Fixture::new();
    let root = fixture.root.path();
    let library = root.join("library");
    let (first, second) = (root.join("work-a"), root.join("work-b"));
    for directory in [&library, &first, &second] {
        std::fs::create_dir(directory).unwrap();
        std::fs::create_dir(directory.join("near")).unwrap();
    }
    std::fs::write(library.join("shared.xsh"), HELPER).unwrap();
    std::fs::write(first.join("near/local.xsh"), HELPER).unwrap();
    std::fs::write(second.join("near/local.xsh"), HELPER.replace("{ 1 }", "{ 2 }")).unwrap();
    let absolute = fixture.script("absolute.xsh", "use shared\nprint (shared.value())\n");
    let relative = fixture.script("relative.xsh", "use local\nprint (local.value())\n");
    let cache = fixture.cache("working-directory");
    let receipt_file = receipt_path(&cache);
    let run = |script: &Path, cwd: &Path, roots: &std::ffi::OsStr, policy: &Path| {
        let _ = std::fs::remove_file(&receipt_file);
        let output = full_verifying_xsh().arg(script).current_dir(cwd)
            .env("XSH_MODULE_PATH", roots).env(CACHE_ENV, policy).env(RECEIPT_ENV, &receipt_file).stdin(Stdio::null())
            .output().expect("run xsh");
        let line = std::fs::read_to_string(&receipt_file).expect("read the receipt");
        let outcome = entry_outcome(&line);
        (output, (outcome.0.to_owned(), outcome.1.to_owned()))
    };
    let outcome = |lookup: &str, store: &str| (lookup.to_owned(), store.to_owned());
    let off = Path::new("off");

    let roots = library.as_os_str();
    let (expected, _) = run(&absolute, &first, roots, off);
    assert_eq!(expected.stdout, b"1\n", "{expected:?}");
    let (cold, receipt) = run(&absolute, &first, roots, &cache);
    assert_same_run("absolute cold", &expected, &cold);
    assert_eq!(receipt, outcome("miss", "stored"));
    let stored = stored_entries(&cache);
    let (moved, receipt) = run(&absolute, &second, roots, &cache);
    assert_same_run("absolute from another directory", &expected, &moved);
    assert_eq!(receipt, outcome("hit", "none"));
    assert_eq!(stored_entries(&cache), stored, "a hit from another directory changed the cache");

    let roots = std::ffi::OsStr::new("near");
    for (label, cwd, stdout) in [("first", &first, b"1\n"), ("second", &second, b"2\n")] {
        let (expected, _) = run(&relative, cwd, roots, off);
        assert_eq!(expected.stdout, stdout, "{label}: {expected:?}");
        let (cold, receipt) = run(&relative, cwd, roots, &cache);
        assert_same_run(label, &expected, &cold);
        assert_eq!(receipt, outcome("miss", "stored"), "{label}");
        let (warm, receipt) = run(&relative, cwd, roots, &cache);
        assert_same_run(label, &expected, &warm);
        assert_eq!(receipt, outcome("hit", "none"), "{label}");
    }
}

#[test]
fn prepared_cache_stores_a_relative_entry_that_reaches_one_module_under_two_spellings() {
    let fixture = Fixture::new();
    let root = fixture.root.path().canonicalize().unwrap();
    let source = |value: u8| format!("##! Shared.\n## Value.\nexport pure value() -> Int {{ {value} }}\n");
    let project = |name: &str, value: u8| {
        let directory = root.join(name);
        std::fs::create_dir_all(directory.join("lib")).unwrap();
        std::fs::write(directory.join("xsht-config.ini"), "module_path = .\n").unwrap();
        std::fs::write(directory.join("main.xsh"), "use lib.shared\nuse lib.wrap\nprint (shared.value() * 10 + wrap.value())\n").unwrap();
        std::fs::write(directory.join("lib/wrap.xsh"), "##! Wrap.\nuse lib.shared\n## Value.\nexport pure value() -> Int { shared.value() }\n").unwrap();
        std::fs::write(directory.join("lib/shared.xsh"), source(value)).unwrap();
        directory
    };
    let (first, second) = (project("first", 1), project("second", 2));
    let cache = fixture.cache("spellings");
    let receipt = receipt_path(&cache);
    let run = |label: &str, cwd: &Path, entry: &str, roots: Option<&Path>, stdout: &str, lookup: &str| {
        let invoke = |policy: &Path| {
            let _ = std::fs::remove_file(&receipt);
            let mut command = full_verifying_xsh();
            command.arg(entry).current_dir(cwd).env(CACHE_ENV, policy).env(RECEIPT_ENV, &receipt).stdin(Stdio::null());
            match roots {
                Some(roots) => command.env("XSH_MODULE_PATH", roots),
                None => command.env_remove("XSH_MODULE_PATH"),
            };
            command.output().expect("run xsh")
        };
        let fresh = invoke(Path::new("off"));
        assert_eq!((fresh.status.code(), String::from_utf8_lossy(&fresh.stdout).as_ref()), (Some(0), stdout), "{label}: {fresh:?}");
        assert_same_run(label, &fresh, &invoke(&cache));
        let line = std::fs::read_to_string(&receipt).expect("read receipt");
        assert_outcome(label, &line, lookup, if lookup == "hit" { "none" } else { "stored" });
    };
    run("relative cold", &first, "main.xsh", None, "11\n", "miss");
    run("relative warm", &first, "main.xsh", None, "11\n", "hit");
    run("another working directory", &second, "main.xsh", None, "22\n", "miss");
    run("another working directory warm", &second, "main.xsh", None, "22\n", "hit");
    run("the first directory again", &first, "main.xsh", None, "11\n", "hit");
    run("absolute module path", &first, "main.xsh", Some(&first), "11\n", "miss");
    run("absolute module path warm", &first, "main.xsh", Some(&first), "11\n", "hit");
    run("a module path elsewhere", &first, "main.xsh", Some(&second), "12\n", "miss");
    run("a module path elsewhere warm", &first, "main.xsh", Some(&second), "12\n", "hit");

    std::fs::write(first.join("lib/shared.xsh"), source(3)).unwrap();
    run("changed module", &first, "main.xsh", None, "33\n", "miss");
    run("changed module warm", &first, "main.xsh", None, "33\n", "hit");

    std::fs::remove_file(first.join("lib/shared.xsh")).unwrap();
    std::os::unix::fs::symlink(second.join("lib/shared.xsh"), first.join("lib/shared.xsh")).unwrap();
    run("symlinked module", &first, "main.xsh", None, "22\n", "miss");
    run("symlinked module warm", &first, "main.xsh", None, "22\n", "hit");
    std::fs::write(root.join("third.xsh"), source(4)).unwrap();
    std::fs::remove_file(first.join("lib/shared.xsh")).unwrap();
    std::os::unix::fs::symlink(root.join("third.xsh"), first.join("lib/shared.xsh")).unwrap();
    run("retargeted symlink", &first, "main.xsh", None, "44\n", "miss");

    std::fs::create_dir_all(first.join("lib/lib")).unwrap();
    std::fs::write(first.join("lib/lib/shared.xsh"), source(5)).unwrap();
    run("a nearer module for one importer", &first, "main.xsh", None, "45\n", "miss");
}

#[test]
fn prepared_cache_stores_a_program_beside_a_copy_of_a_shipped_library() {
    let fixture = Fixture::new();
    let root = fixture.root.path();
    let script = fixture.script("library.xsh", "use stdlib.git\nif let Err(failure) = git.tree(p\".\", \"HEAD\") { print f\"{failure.message}\" }\n");
    let copy = root.join("stdlib/git.xsh");
    let shipped = include_str!("../../stdlib/git.xsh");
    std::fs::create_dir(root.join("stdlib")).unwrap();
    std::fs::write(&copy, shipped).unwrap();
    let cache = fixture.cache("library-copy");
    assert_cached_runs_match("a copy beside the program", &script, &[], &cache);
    let expected = xsh(&script, &[], None);

    let changed = shipped.replacen("Typed", "typed", 1);
    assert_eq!(changed.len(), shipped.len());
    std::fs::write(&copy, &changed).unwrap();
    let refused = xsh(&script, &[], Some(&cache));
    assert_eq!(refused.status.code(), Some(2), "{refused:?}");
    assert_same_run("a changed copy", &xsh(&script, &[], None), &refused);

    std::fs::remove_file(&copy).unwrap();
    std::fs::write(root.join("shipped.xsh"), shipped).unwrap();
    std::fs::write(root.join("changed.xsh"), &changed).unwrap();
    std::os::unix::fs::symlink(root.join("shipped.xsh"), &copy).unwrap();
    assert_same_run("a link to a copy", &expected, &xsh(&script, &[], Some(&cache)));
    std::fs::remove_file(&copy).unwrap();
    std::os::unix::fs::symlink(root.join("changed.xsh"), &copy).unwrap();
    assert_same_run("a link to another module", &refused, &xsh(&script, &[], Some(&cache)));

    std::fs::remove_file(&copy).unwrap();
    assert_cached_runs_match("no copy", &script, &[], &fixture.cache("library-alone"));
    assert_same_run("a removed copy", &expected, &xsh(&script, &[], Some(&cache)));
}

#[test]
fn prepared_cache_validates_manifest_resolution_before_reuse() {
    let fixture = Fixture::new();
    let root = fixture.root.path();
    let entry_dir = root.join("bin");
    let first = root.join("work-a");
    let second = root.join("work-b");
    let far = root.join("far");
    for dir in [&entry_dir, &first, &second, &far] {
        std::fs::create_dir(dir).unwrap();
    }
    let script = entry_dir.join("main.xsh");
    std::fs::write(&script, "use shared\nprint (shared.value())\n").unwrap();
    let far_module = far.join("shared.xsh");
    std::fs::write(&far_module, HELPER).unwrap();
    for dir in [&first, &second] {
        std::os::unix::fs::symlink(&far, dir.join("lib")).unwrap();
    }
    let cache = fixture.cache("manifest");
    let run = |label, entry: &Path, cwd: &Path, roots: &str, want: Option<&[u8]>, store| {
        let start = stored_entries(&cache);
        let invoke = |policy: &Path| full_verifying_xsh()
            .arg(entry).current_dir(cwd).env("XSH_MODULE_PATH", roots).env(CACHE_ENV, policy).output().unwrap();
        let fresh = invoke(Path::new("off"));
        match want {
            Some(stdout) => {
                assert!(fresh.status.success(), "{label}: {}", String::from_utf8_lossy(&fresh.stderr));
                assert_eq!(fresh.stdout, stdout, "{label}");
            }
            None => {
                assert_eq!(fresh.status.code(), Some(2), "{label}");
                assert!(!fresh.stderr.is_empty(), "{label}");
            }
        }
        assert_same_run(label, &fresh, &invoke(&cache));
        let after = stored_entries(&cache);
        assert_eq!(after != start, store, "{label}: unexpected cache publication");
        if store {
            assert!(after.keys().any(|key| key.ends_with(".manifest.xshprep")), "{label}");
        }
        assert_same_run(label, &fresh, &invoke(&cache));
        assert_eq!(stored_entries(&cache), after, "{label}: repeat changed the cache");
    };
    let good = Some(b"1\n".as_slice());
    run("original", &script, &first, "lib:missing", good, true);
    run("order with same winner", &script, &first, "missing:lib", good, true);
    run("different cwd with same winner", &script, &second, "lib:missing", good, true);
    let config = entry_dir.join("xsht-config.ini");
    std::fs::write(&config, "module_path = extra\n").unwrap();
    run("nearer project config", &script, &first, "lib:missing", good, true);
    run("secondary path with project config", &script, &first, "lib:absent", good, true);
    std::fs::remove_file(&config).unwrap();
    run("project config removed", &script, &first, "lib:absent", good, true);
    run("restore earlier project roots", &script, &first, "lib:missing", good, false);
    let near = entry_dir.join("shared.xsh");
    std::fs::write(&near, HELPER.replace("{ 1 }", "{ 2 }")).unwrap();
    run("new preferred source", &script, &first, "lib:missing", Some(b"2\n"), true);
    std::fs::set_permissions(&near, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::File::open(&near).is_err() {
        run("unreadable preferred source", &script, &first, "lib:missing", None, false);
    }
    std::fs::set_permissions(&near, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::write(&near, "let =").unwrap();
    run("unparseable preferred source", &script, &first, "lib:missing", None, false);
    std::fs::write(&near, HELPER.replace("{ 1 }", "{ false }")).unwrap();
    run("ill-typed preferred source", &script, &first, "lib:missing", None, false);
    std::fs::remove_file(&near).unwrap();
    run("preferred source removed", &script, &first, "lib:missing", good, true);
    let other = root.join("other");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("shared.xsh"), HELPER).unwrap();
    std::fs::remove_file(first.join("lib")).unwrap();
    std::os::unix::fs::symlink(&other, first.join("lib")).unwrap();
    run("symlink to identical source bytes", &script, &first, "lib:missing", good, true);
    let renamed = root.join("renamed");
    std::fs::rename(&entry_dir, &renamed).unwrap();
    run("renamed entry directory", &renamed.join("main.xsh"), &first, "lib:missing", good, true);
}

#[test]
fn prepared_cache_follows_a_nearer_import_candidate_through_unreadable_and_removed_states() {
    let fixture = Fixture::new();
    let root = fixture.root.path();
    let entry_dir = root.join("bin");
    let far = root.join("far");
    for dir in [&entry_dir, &far] {
        std::fs::create_dir(dir).unwrap();
    }
    let script = entry_dir.join("main.xsh");
    std::fs::write(&script, "use shared\nprint (shared.value())\n").unwrap();
    std::fs::write(far.join("shared.xsh"), HELPER).unwrap();
    let near = entry_dir.join("shared.xsh");
    let cache = fixture.cache("candidates");
    let receipt = receipt_path(&cache);
    let run = |label: &str, expected: Result<&[u8], ()>, outcome: (&str, &str)| {
        let invoke = |policy: &Path, receipt: Option<&Path>| {
            let _ = receipt.map(std::fs::remove_file);
            let mut command = full_verifying_xsh();
            command.arg(&script).env("XSH_MODULE_PATH", &far).env(CACHE_ENV, policy).stdin(Stdio::null());
            if let Some(receipt) = receipt {
                command.env(RECEIPT_ENV, receipt);
            }
            command.output().expect("run xsh")
        };
        let fresh = invoke(Path::new("off"), None);
        match expected {
            Ok(stdout) => assert_eq!((fresh.status.code(), fresh.stdout.as_slice()), (Some(0), stdout), "{label}: {fresh:?}"),
            Err(()) => assert!(fresh.status.code() == Some(2) && fresh.stdout.is_empty() && !fresh.stderr.is_empty(), "{label}: {fresh:?}"),
        }
        let cached = invoke(&cache, Some(&receipt));
        assert_same_run(label, &fresh, &cached);
        let line = std::fs::read_to_string(&receipt).expect("read receipt");
        assert_outcome(label, &line, outcome.0, outcome.1);
        stored_entries(&cache)
    };
    run("far winner", Ok(b"1\n"), ("miss", "stored"));
    let far_only = run("far winner warm", Ok(b"1\n"), ("hit", "none"));
    std::fs::write(&near, HELPER.replace("{ 1 }", "{ 2 }")).unwrap();
    std::fs::set_permissions(&near, std::fs::Permissions::from_mode(0o000)).unwrap();
    let unreadable = std::fs::File::open(&near).is_err();
    if unreadable {
        assert_eq!(run("unreadable nearer candidate over a warm far winner", Err(()), ("miss", "store_declined")), far_only);
    }
    std::fs::set_permissions(&near, std::fs::Permissions::from_mode(0o600)).unwrap();
    run("nearer candidate", Ok(b"2\n"), ("miss", "stored"));
    let near_stored = run("nearer candidate warm", Ok(b"2\n"), ("hit", "none"));
    if unreadable {
        std::fs::set_permissions(&near, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(run("unreadable nearer candidate over a warm nearer winner", Err(()), ("miss", "store_declined")), near_stored);
        std::fs::set_permissions(&near, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    std::fs::remove_file(&near).unwrap();
    let restored = run("nearer candidate removed", Ok(b"1\n"), ("miss", "stored"));
    for (name, entry) in far_only.iter().filter(|(name, _)| name.ends_with(".whole.xshprep")) {
        assert_eq!(restored.get(name).map(|entry| &entry.bytes), Some(&entry.bytes), "the far winner's program was not rebuilt identically: {name}");
    }
    run("nearer candidate removed warm", Ok(b"1\n"), ("hit", "none"));
}

#[test]
fn prepared_cache_renders_imported_source_excerpt_and_traceback() {
    let fixture = Fixture::new();
    fixture.script("helper.xsh", "##! Helper.\n## Quotient.\nexport pure quotient(n: Int) -> Int {\n  42 / n\n}\n");
    let entry = fixture.script("main.xsh", "use helper\nprint (helper.quotient(0))\n");
    let fresh = xsh(&entry, &[], None);
    assert_eq!(fresh.status.code(), Some(3));
    let stderr = String::from_utf8(fresh.stderr).unwrap();
    assert!(stderr.contains("42 / n\n    ^^^^^^"), "{stderr}");
    assert!(stderr.contains("helper.xsh:4:3-4:9"), "{stderr}");
    let files = assert_cached_runs_match("imported runtime error", &entry, &[], &fixture.cache("excerpt"));
    assert!(files.keys().any(|name| name.ends_with(".manifest.xshprep")));
}

#[test]
fn prepared_cache_rechecks_every_path_to_a_shared_module() {
    let fixture = Fixture::new();
    let root = fixture.root.path();
    let shared = root.join("helper.xsh");
    let right = root.join("right.xsh");
    std::os::unix::fs::symlink(&shared, root.join("left.xsh")).unwrap();
    std::os::unix::fs::symlink(&shared, &right).unwrap();
    let entry = fixture.script("main.xsh", "use left\nuse right\nprint (left.value()) (right.value())\n");
    let cache = fixture.cache("alias");
    let initial = assert_cached_runs_match("shared target", &entry, &[], &cache);
    let independent = fixture.script("independent.xsh", &HELPER.replace("{ 1 }", "{ 3 }"));
    std::fs::remove_file(&right).unwrap();
    std::os::unix::fs::symlink(&independent, &right).unwrap();
    assert_eq!(xsh(&entry, &[], None).stdout, b"1 3\n");
    let after = assert_cached_runs_match("repointed alias", &entry, &[], &cache);
    assert_ne!(after, initial);
}

#[test]
fn prepared_cache_rechecks_dynamic_aliases_after_same_length_edits_and_retargeting() {
    let fixture = Fixture::new();
    let root = fixture.root.path();
    let shared_source = "##! Shared.\n## Value.\nexport pure value() -> Int { 1 }\n";
    let shared = fixture.script("shared.xsh", shared_source);
    let alias = root.join("other.xsh");
    std::os::unix::fs::symlink(&shared, &alias).unwrap();
    let mut imports = String::new();
    let mut calls = Vec::new();
    for index in 0..8 {
        let name = format!("m{index}");
        let dependency = if index == 7 { "other" } else { "shared" };
        fixture.script(&format!("{name}.xsh"), &format!(
            "##! Peer.\nuse {dependency}\n## Value.\nexport pure value() -> Int {{ {dependency}.value() }}\n"
        ));
        imports.push_str(&format!("use {name}\n"));
        calls.push(format!("{name}.value()"));
    }
    let plugin = fixture.script("plugin.xsh", &format!(
        "##! Plugin.\n{imports}## Value.\nexport pure value() -> Int {{ {} }}\n", calls.join(" + ")
    ));
    let loader = fixture.script("loader.xsh", &format!(
        "type Plugin = module {{ export pure value() -> Int }}\nlet plugin = module.load(p{plugin:?})?.require(Plugin)?\nprint plugin.value()\n"
    ));
    let cache = fixture.cache("dynamic-aliases");
    let receipt = receipt_path(&cache);
    let run = |label: &str, expected: &str, module: &str| {
        let uncached = xsh(&loader, &[], None);
        let (cached, line) = xsh_with_receipt(&loader, &[], Some(&cache), &receipt);
        assert_same_run(label, &uncached, &cached);
        assert_eq!(cached.status.code(), Some(0), "{label}: {cached:?}");
        assert_eq!(cached.stdout, expected.as_bytes(), "{label}");
        assert_eq!(module_count(&line, module), 1, "{label}: {line}");
    };
    run("cold", "8\n", "miss");
    run("warm", "8\n", "hit");

    let metadata = std::fs::metadata(&shared).unwrap();
    let modified = metadata.modified().unwrap();
    std::fs::write(&shared, shared_source.replace("{ 1 }", "{ 2 }")).unwrap();
    std::fs::File::open(&shared).unwrap().set_modified(modified).unwrap();
    let edited = std::fs::metadata(&shared).unwrap();
    assert_eq!((edited.len(), edited.modified().unwrap()), (metadata.len(), modified));
    run("same-length edit", "16\n", "miss");
    run("edited warm", "16\n", "hit");

    let independent = fixture.script("independent.xsh", &shared_source.replace("{ 1 }", "{ 3 }"));
    std::fs::remove_file(&alias).unwrap();
    std::os::unix::fs::symlink(&independent, &alias).unwrap();
    run("retargeted alias", "17\n", "miss");
    run("retargeted warm", "17\n", "hit");
}

#[test]
fn prepared_cache_validates_the_selected_command_closure() {
    let fixture = Fixture::new();
    let peer = fixture.script("neighbor.xsh", &HELPER.replace("{ 1 }", "{ 2 }"));
    let entry = fixture.script("tool.xsh", "# xsh: selected-cli\nuse helper\nuse neighbor\ncli main alpha() { print (helper.value()) }\ncli main beta() { print (neighbor.value()) }\n");
    let cache = fixture.cache("projection");
    assert_cached_runs_match("alpha", &entry, &["alpha"], &cache);
    let before = assert_cached_runs_match("beta", &entry, &["beta"], &cache);
    assert_eq!(xsh(&entry, &["beta"], Some(&cache)).stdout, b"2\n");
    std::fs::write(&peer, "let =\n").unwrap();
    assert_eq!(xsh(&entry, &["alpha"], Some(&cache)).stdout, b"1\n");
    let rejected = xsh(&entry, &["beta"], None);
    assert_eq!(rejected.status.code(), Some(2));
    assert_same_run("rejected selected body", &rejected, &xsh(&entry, &["beta"], Some(&cache)));
    assert_eq!(stored_entries(&cache), before);
}

#[test]
fn prepared_cache_rejects_inconsistent_main_driver_flags() {
    let fixture = Fixture::new();
    let script = fixture.script("entry.xsh", "proc main() [io] { print \"main\" }\nprint \"tail\"\n");
    let cache = fixture.cache("main-driver");
    let fresh = xsh(&script, &[], None);
    assert_eq!(fresh.stdout, b"tail\nmain\n");
    let stored = assert_cached_runs_match("ordinary main", &script, &[], &cache);
    let (name, original) = stored.iter().find(|(name, _)| name.ends_with(".whole.xshprep")).unwrap();
    let path = cache.join(name);
    let end = envelope(&original.bytes).payload.end;
    assert_eq!(&original.bytes[end - 2..end], &[1, 0]);
    let mut rejected = Vec::new();
    for flags in [[0, 0], [1, 1]] {
        let mut bytes = original.bytes.clone();
        bytes[end - 2..end].copy_from_slice(&flags);
        std::fs::write(&path, reseal(bytes)).unwrap();
        let inode = std::fs::metadata(&path).unwrap().ino();
        let (output, line) = receipted(&script, &[], &cache)();
        assert_outcome("inconsistent flags", &line, "rejected", "stored");
        let repaired = stored_entries(&cache).remove(name).unwrap();
        rejected.push((flags, output.stdout.clone(), repaired.inode != inode && repaired.bytes == original.bytes
            && output.status == fresh.status && output.stdout == fresh.stdout && output.stderr == fresh.stderr));
    }
    assert!(rejected.iter().all(|(_, _, ok)| *ok), "{rejected:?}");
}

#[test]
fn prepared_cache_preserves_terminal_main_dispatch() {
    let fixture = Fixture::new();
    for (name, source, expected) in [
        ("explicit", "proc main() [io] { print \"explicit\" }\nmain()\n", "explicit\n"),
        ("literal", "proc main(s: Str = \"default\") [io] { print (s) }\nmain(\"explicit\")\n", "explicit\nword\n"),
        ("forward", "proc main(...xs: List[Str]) [io] { print xs.join(\",\") }\nmain(@args)\n", "word\n"),
        ("exported", "export proc main(...xs: List[Str]) [io] { print xs.join(\",\") }\nprint \"tail\"\n", "tail\nword\n"),
        ("test", "test main { print \"inactive\" }\nprint \"tail\"\n", "tail\n"),
        ("empty-splice", "proc main(...xs: List[Str]) [io] { print \"main\" }\nmain(@[])\n", "main\nmain\n"),
    ] {
        let script = fixture.script(&format!("{name}.xsh"), source);
        assert_eq!(xsh(&script, &["word"], None).stdout, expected.as_bytes());
        assert_cached_runs_match(name, &script, &["word"], &fixture.cache(name));
    }
}

#[test]
fn prepared_cache_tracks_entry_bytes_and_direct_symlink_target() {
    let fixture = Fixture::new();
    let a = fixture.root.path().join("a");
    let b = fixture.root.path().join("b");
    let operand = fixture.root.path().join("entry.xsh");
    let cache = fixture.cache("entry-identity");
    let source = "use helper\nprint (1 + helper.value())\n";
    for (dir, helper) in [(&a, HELPER.to_string()), (&b, HELPER.replace("{ 1 }", "{ 3 }"))] {
        std::fs::create_dir(dir).unwrap();
        std::fs::write(dir.join("main.xsh"), source).unwrap();
        std::fs::write(dir.join("helper.xsh"), helper).unwrap();
    }
    std::os::unix::fs::symlink(a.join("main.xsh"), &operand).unwrap();
    let initial = assert_cached_runs_match("direct entry symlink", &operand, &[], &cache);
    let original_time = std::fs::metadata(&operand).unwrap().modified().unwrap();
    std::fs::write(&operand, source.replace("1 +", "2 +")).unwrap();
    std::fs::File::open(&operand).unwrap().set_modified(original_time).unwrap();
    assert_eq!(xsh(&operand, &[], None).stdout, b"3\n");
    let edited = assert_cached_runs_match("entry bytes with restored mtime", &operand, &[], &cache);
    assert_ne!(edited.keys().collect::<Vec<_>>(), initial.keys().collect::<Vec<_>>());
    std::fs::write(&operand, source).unwrap();
    assert_eq!(xsh(&operand, &[], Some(&cache)).stdout, b"2\n");
    assert_eq!(stored_entries(&cache), edited);
    std::fs::remove_file(&operand).unwrap();
    std::os::unix::fs::symlink(b.join("main.xsh"), &operand).unwrap();
    assert_eq!(xsh(&operand, &[], None).stdout, b"4\n");
    let repointed = assert_cached_runs_match("same entry bytes under a new importer", &operand, &[], &cache);
    assert_ne!(repointed.keys().collect::<Vec<_>>(), edited.keys().collect::<Vec<_>>());
}

#[test]
fn prepared_cache_validates_nested_candidates_and_skips_dangling_links() {
    let fixture = Fixture::new();
    let root = fixture.root.path();
    let nested = root.join("nested");
    std::fs::create_dir(&nested).unwrap();
    std::fs::write(nested.join("child.xsh"), "##! Child.\nuse helper\n## Value.\nexport pure value() -> Int { helper.value() }\n").unwrap();
    let script = fixture.script("nested-entry.xsh", "use nested.child\nprint (child.value())\n");
    let cache = fixture.cache("nested");
    let run = |policy: &Path| full_verifying_xsh()
        .arg(&script).env("XSH_MODULE_PATH", root).env(CACHE_ENV, policy).output().unwrap();
    let compare = |expected: &[u8]| {
        let fresh = run(Path::new("off"));
        assert!(fresh.status.success(), "{fresh:?}");
        assert_eq!(fresh.stdout, expected);
        assert_same_run("nested import", &fresh, &run(&cache));
    };
    compare(b"1\n");
    let before = stored_entries(&cache);
    assert!(before.keys().any(|name| name.ends_with(".whole.xshprep")));
    let preferred = nested.join("helper.xsh");
    std::os::unix::fs::symlink("absent.xsh", &preferred).unwrap();
    compare(b"1\n");
    assert_eq!(stored_entries(&cache), before, "a dangling candidate shadowed the winner");
    std::fs::remove_file(&preferred).unwrap();
    std::fs::create_dir(&preferred).unwrap();
    let rejected = run(Path::new("off"));
    assert_eq!(rejected.status.code(), Some(2));
    assert_same_run("directory replacing a negative candidate", &rejected, &run(&cache));
    assert_eq!(stored_entries(&cache), before);
    std::fs::remove_dir(&preferred).unwrap();
    std::fs::write(&preferred, HELPER.replace("{ 1 }", "{ 3 }")).unwrap();
    compare(b"3\n");
    let after = stored_entries(&cache);
    assert_ne!(after.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
    compare(b"3\n");
    assert_eq!(stored_entries(&cache), after);
}

#[test]
fn prepared_cache_rebuilds_missing_image_with_intact_manifest() {
    let fixture = Fixture::new();
    let script = fixture.script("missing.xsh", "use helper\nprint (helper.value())\n");
    let cache = fixture.cache("missing-image");
    let initial = assert_cached_runs_match("image present", &script, &[], &cache);
    let manifest = initial.keys().find(|name| name.ends_with(".manifest.xshprep")).unwrap();
    let image = initial.keys().find(|name| name.ends_with(".whole.xshprep")).unwrap();
    std::fs::remove_file(cache.join(image)).unwrap();
    let rebuilt = assert_cached_runs_match("missing image", &script, &[], &cache);
    assert_eq!(rebuilt[manifest], initial[manifest]);
    assert_eq!(rebuilt[image].bytes, initial[image].bytes);
}

fn function_definition_spans(bytes: &[u8]) -> std::ops::Range<usize> {
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let mut at = envelope(bytes).payload.start + 8;
    let sources = word(at);
    at += 4;
    for _ in 0..sources {
        at += 4 + word(at) + 32;
    }
    let symbols = word(at);
    at += 4;
    for _ in 0..symbols {
        at += 4 + word(at);
    }
    let spans = word(at);
    at + 4..at + 4 + spans * 20
}

fn assert_forged_entry_misses(label: &str, script: &Path, cache: &Path, forge: impl Fn(&[u8]) -> Vec<u8>) {
    let fresh = xsh(script, &["word"], None);
    let stored = assert_cached_runs_match(label, script, &["word"], cache);
    let (name, original) = stored.iter().find(|(name, _)| name.ends_with(".whole.xshprep")).expect("a whole-entry image");
    let path = cache.join(name);
    let mut forged = forge(&original.bytes);
    let layout = envelope(&original.bytes);
    let payload = forged.len() - CHECKSUM_BYTES - layout.payload.start;
    forged[layout.length.clone()].copy_from_slice(&(payload as u64).to_le_bytes());
    std::fs::write(&path, reseal(forged)).expect("write the forged image");
    let inode = std::fs::metadata(&path).expect("stat the forged image").ino();
    let (output, line) = xsh_with_receipt(script, &["word"], Some(cache), &receipt_path(cache));
    assert_same_run(&format!("{label} (forged)"), &fresh, &output);
    assert_outcome(&format!("{label} (forged)"), &line, "rejected", "stored");
    let rebuilt = stored_entries(cache).remove(name).expect("the rebuilt image");
    assert_ne!(rebuilt.inode, inode, "{label}: the forged image was installed");
    assert_eq!(rebuilt.bytes, original.bytes, "{label}: the rebuilt image differs");
}

fn script_tail_offset(bytes: &[u8]) -> usize {
    let end = envelope(bytes).payload.end;
    assert_eq!(bytes[end - 4], 0, "the image carries no command line");
    end - 5
}

#[test]
fn prepared_cache_derives_main_dispatch_from_the_verified_driver() {
    const ORDINARY: u8 = 0;
    const MAIN_CALL: u8 = 1;
    let fixture = Fixture::new();
    let flags = |tail: u8, automatic: u8| move |bytes: &[u8]| {
        let end = envelope(bytes).payload.end;
        let mut bytes = bytes.to_vec();
        let at = script_tail_offset(&bytes);
        bytes[at] = tail;
        bytes[end - 2] = automatic;
        bytes
    };
    let literal = fixture.script("literal.xsh", "proc main(s: Str = \"default\") [io] { print (s) }\nmain(\"explicit\")\n");
    assert_forged_entry_misses("literal main argument claimed terminal", &literal, &fixture.cache("literal"), flags(MAIN_CALL, 0));
    let explicit = fixture.script("explicit.xsh", "proc main() [io] { print \"explicit\" }\nmain()\n");
    assert_forged_entry_misses("terminal main call claimed ordinary", &explicit, &fixture.cache("explicit"), flags(ORDINARY, 1));
    let forward = fixture.script("forward.xsh", "proc main(xs: List[Str]) [io] { print xs.join(\",\") }\nprint \"tail\"\nmain(args)\n");
    assert_forged_entry_misses("argument call claimed ordinary", &forward, &fixture.cache("forward"), flags(ORDINARY, 1));
    let declared = fixture.script("declared.xsh", "proc main() [io] { print \"main\" }\nprint \"tail\"\n");
    assert_forged_entry_misses("forged main declaration span", &declared, &fixture.cache("declared"), |bytes| {
        let end = envelope(bytes).payload.end;
        let mut bytes = bytes.to_vec();
        for span in function_definition_spans(&bytes).step_by(20) {
            bytes[span + 4..span + 20].fill(0);
        }
        let at = script_tail_offset(&bytes);
        assert_eq!(&bytes[at - 9..at], &[1, 0, 0, 0, 0, 0, 0, 0, 0], "main is declared by the first statement");
        bytes[end - 2] = 0;
        bytes.splice(at - 9..at, [0]);
        bytes
    });
}

#[test]
fn prepared_cache_initializes_a_module_once_under_every_spelling() {
    let fixture = Fixture::new();
    let root = fixture.root.path();
    let count = root.join("COUNT");
    fixture.script("counted.xsh", &format!(
        "##! Counted.\n\nproc bump() [fs, error] -> Result[Int] {{\n  let file = p{count:?}\n  let count = if file.exists() {{ file.read_text()? as Int }} else {{ 0 }}\n  file.write(f\"{{count + 1}}\")?\n  Ok(count + 1)\n}}\n\n## Times initialized.\nexport let value: Int = bump()?\n",
    ));
    std::os::unix::fs::symlink(root.join("counted.xsh"), root.join("alias.xsh")).expect("link the module");
    // Two names of one file, as a case-folding file system resolves them.
    std::fs::hard_link(root.join("counted.xsh"), root.join("Counted.xsh")).or_else(|error| match error.kind() {
        std::io::ErrorKind::AlreadyExists => Ok(()),
        _ => Err(error),
    }).expect("name the module twice");
    std::fs::create_dir(root.join("nested")).expect("create a nested directory");
    let loader = fixture.script("spellings.xsh", &format!(
        "type Counted = module {{ export let value: Int }}\nfor file in [p\"{0}/counted.xsh\", p\"{0}/./counted.xsh\", p\"{0}/alias.xsh\", p\"{0}/Counted.xsh\", p\"{0}/nested/../counted.xsh\", p\"{0}/counted.xsh\"] {{\n  print module.load(file)?.require(Counted)?.value\n}}\n",
        root.display(),
    ));
    let cache = fixture.cache("spellings");
    let mut stored = BTreeMap::new();
    for (label, setting) in [("off", None), ("cold", Some(&cache)), ("warm", Some(&cache))] {
        let _ = std::fs::remove_file(&count);
        let run = xsh(&loader, &[], setting.map(PathBuf::as_path));
        assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n1\n1\n1\n1\n1\n", "{label}: the module initialized more than once: {run:?}");
        assert!(run.status.success(), "{label}: {run:?}");
        match label {
            "cold" => stored = module_images(&cache),
            "warm" => assert_eq!(module_images(&cache), stored, "the warm run rebuilt the module image"),
            _ => {}
        }
    }
    assert_eq!(stored.len(), 1, "the cold run should store one module image");
}

#[test]
fn prepared_cache_reuses_a_module_after_its_alternate_path_is_removed() {
    let fixture = Fixture::new();
    let root = fixture.root.path();
    let actual = root.join("actual");
    let deep = actual.join("deep");
    std::fs::create_dir_all(&deep).expect("create the resolved directory");
    std::fs::write(actual.join("helper.xsh"), HELPER.replace("{ 1 }", "{ 7 }")).expect("write the resolved helper");
    let count = root.join("COUNT");
    std::fs::write(actual.join("counted.xsh"), format!(
        "##! Counted.\nuse helper\n\nproc bump() [fs, error] -> Result[Int] {{\n  let file = p{count:?}\n  let count = if file.exists() {{ file.read_text()? as Int }} else {{ 0 }}\n  file.write(f\"{{count + 1}}\")?\n  Ok((count + 1) * 10 + helper.value())\n}}\n\n## Initialization and relative import witness.\nexport let value: Int = bump()?\n",
    )).expect("write the counted module");
    // The fixture root also has helper.xsh (returns 1), so lexical removal
    // of the symlink component would pick a different base.
    let alias = root.join("alias");
    let loader = fixture.script("removed-spelling.xsh", &format!(
        "type Counted = module {{ export let value: Int }}\nprint module.load(p\"{0}/alias/../counted.xsh\")?.require(Counted)?.value\nrun rm -- \"{0}/alias\"\nprint module.load(p\"{0}/actual/counted.xsh\")?.require(Counted)?.value\n",
        root.display(),
    ));
    let cache = fixture.cache("removed-spelling");
    let mut stored = BTreeMap::new();
    for (label, setting) in [("off", None), ("cold", Some(&cache)), ("warm", Some(&cache))] {
        let _ = std::fs::remove_file(&count);
        std::os::unix::fs::symlink(&deep, &alias).expect("create alternate spelling");
        let run = xsh(&loader, &[], setting.map(PathBuf::as_path));
        assert!(run.status.success(), "{label}: {run:?}");
        assert!(!alias.exists(), "{label}: alternate spelling was not removed");
        assert_eq!(String::from_utf8_lossy(&run.stdout), "17\n17\n", "{label}: {run:?}");
        match label {
            "cold" => stored = module_images(&cache),
            "warm" => assert_eq!(module_images(&cache), stored, "the warm run rebuilt a module image"),
            _ => {}
        }
    }
    assert!(!stored.is_empty(), "the cold run did not store a module image");
}

const CHILD_RECORDS: &str = r#"##! Records.

## A row.
export type Row = {lane57_row_a: Int, lane57_row_b: Int}

## Builds a row.
export pure make(n: Int) -> Row { {lane57_row_a: n, lane57_row_b: n * 10} }

## Builds a record whose field only this module names.
export pure secret(n: Int) -> Record { {lane57_child_secret: n} }

## A held row.
export let row: Row = make(4)

## A held record whose field only this module names.
export let hidden: Record = {lane57_child_hidden: 9}
"#;

const RECORD_READER: &str = r#"type Row = {lane57_row_a: Int, lane57_row_b: Int}
type Records = module {
  export pure make(n: Int) -> Row
  export pure secret(n: Int) -> Record
  export let row: Row
  export let hidden: Record
}
let child = module.load(Path(args[0]))?.require(Records)?
let made = child.make(2)
print f"{child.row.lane57_row_a} {child.row.lane57_row_b} {made.lane57_row_a} {made.lane57_row_b}"
let secret_key = ["lane57", "child", "secret"].join("_")
let hidden_key = ["lane57", "child", "hidden"].join("_")
let secret = child.secret(3).get(secret_key)?.require(Int)?
let hidden = child.hidden.get(hidden_key)?.require(Int)?
print f"{secret} {hidden} {child.hidden.keys().join(",")}"
"#;

#[test]
fn prepared_cache_reads_module_records_by_field_from_the_image_tail() {
    let fixture = Fixture::new();
    let child = fixture.script("records.xsh", CHILD_RECORDS);
    let reader = fixture.script("record-reader.xsh", RECORD_READER);
    let child = child.to_str().expect("utf-8 fixture path");
    let off = xsh(&reader, &[child], None);
    assert_eq!(String::from_utf8_lossy(&off.stdout), "4 40 2 20
3 9 lane57_child_hidden
", "{off:?}");
    let stored = assert_cached_runs_match("module records", &reader, &[child], &fixture.cache("records"));
    assert_eq!(stored.keys().filter(|name| name.ends_with(MODULE_SUFFIX)).count(), 1, "the cold run should store one module image");
}

const ARGUMENT_READER: &str = r#"##! Script argument reader.

## Names the script argument element type and the first argument.
export proc describe() -> Str {
  let a: Any = args
  match a {
    words is List[Bytes] => f"bytes {words.len()} {words[0].utf8() ?? "invalid"}"
    words is List[Str] => f"strs {words.len()} {words[0]}"
    else => "other"
  }
}
"#;

const TEXT_ARGUMENT_ENTRY: &str = r#"type Reader = module { export proc describe() -> Str }
let reader = module.load(Path(args[0]))?.require(Reader)?
print reader.describe()
"#;

const BYTE_ARGUMENT_ENTRY: &str = r#"type Reader = module { export proc describe() -> Str }
proc main(...argv: List[Bytes]) {
  let reader = module.load(Path(argv[0].utf8()?))?.require(Reader)?
  print reader.describe()
}
"#;

#[test]
fn prepared_cache_keeps_module_images_apart_for_text_and_byte_entries() {
    let fixture = Fixture::new();
    let reader = fixture.script("argument-reader.xsh", ARGUMENT_READER);
    let text = fixture.script("text-entry.xsh", TEXT_ARGUMENT_ENTRY);
    let bytes = fixture.script("byte-entry.xsh", BYTE_ARGUMENT_ENTRY);
    let path = reader.to_str().expect("utf-8 fixture path");
    let cache = fixture.cache("arguments");
    let expected = [(&text, format!("strs 2 {path}
")), (&bytes, format!("bytes 2 {path}
"))];
    for (entry, output) in &expected {
        let off = xsh(entry, &[path, "x"], None);
        assert_eq!(String::from_utf8_lossy(&off.stdout), *output, "{off:?}");
    }
    let mut stored = BTreeMap::new();
    for state in ["cold", "warm"] {
        for (entry, output) in &expected {
            let run = xsh(entry, &[path, "x"], Some(&cache));
            assert!(run.status.success(), "{state} {}: {run:?}", entry.display());
            assert_eq!(String::from_utf8_lossy(&run.stdout), *output, "{state} {}", entry.display());
        }
        match state {
            "cold" => stored = module_images(&cache),
            _ => assert_eq!(module_images(&cache), stored, "a warm run rebuilt a module image"),
        }
    }
    assert_eq!(stored.len(), 2, "text and byte entries should store separate module images");
}

fn forge_definition_span(bytes: &mut [u8], from: usize, to: std::ops::Range<usize>) {
    let word = |bytes: &[u8], at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap()) as usize;
    let span = function_definition_spans(bytes).step_by(20).find(|&span| word(bytes, span + 4) == from)
        .expect("a function defined at the forged offset");
    bytes[span + 4..span + 12].copy_from_slice(&(to.start as u64).to_le_bytes());
    bytes[span + 12..span + 20].copy_from_slice(&(to.end as u64).to_le_bytes());
}

#[test]
fn prepared_cache_binds_script_main_to_its_declaration() {
    let fixture = Fixture::new();
    let first = "test main_helper { assert true }\n";
    let suppressed = fixture.script("suppressed.xsh", &format!("{first}proc main(...xs: List[Str]) [io] {{ print \"main\" }}\nprint \"tail\"\n"));
    assert_eq!(xsh(&suppressed, &["word"], None).stdout, b"tail\nmain\n");
    assert_forged_entry_misses("proc main hidden behind a truncated test span", &suppressed, &fixture.cache("suppressed"), |bytes| {
        let end = envelope(bytes).payload.end;
        let mut bytes = bytes.to_vec();
        forge_definition_span(&mut bytes, first.len(), 0..9);
        let at = script_tail_offset(&bytes);
        assert_eq!(&bytes[at - 9..at], &[1, 1, 0, 0, 0, 0, 0, 0, 0], "main is declared by the second statement");
        bytes[end - 2] = 0;
        bytes.splice(at - 9..at, [0]);
        bytes
    });
    let first = "proc main-helper() [io] { print \"helper\" }";
    let promoted = fixture.script("promoted.xsh", &format!("{first}\ntest main {{ print \"test ran\" }}\nprint \"tail\"\n"));
    assert_eq!(xsh(&promoted, &["word"], None).stdout, b"tail\n");
    assert_forged_entry_misses("test main promoted by a hyphenated procedure", &promoted, &fixture.cache("promoted"), |bytes| {
        let end = envelope(bytes).payload.end;
        let mut bytes = bytes.to_vec();
        forge_definition_span(&mut bytes, first.len() + 1, 0..first.len());
        let at = script_tail_offset(&bytes);
        assert_eq!(bytes[at - 1], 0, "the script declares no proc main");
        bytes[end - 2] = 1;
        bytes.splice(at - 1..at, [1, 0, 0, 0, 0, 0, 0, 0, 0]);
        bytes
    });
}

#[test]
fn prepared_cache_derives_a_skipped_final_step_from_the_entry_source() {
    const ORDINARY: u8 = 0;
    const MAIN_CALL: u8 = 1;
    const FORWARD: u8 = 2;
    let fixture = Fixture::new();
    let flags = |tail: u8, automatic: u8, skip: u8| move |bytes: &[u8]| {
        let end = envelope(bytes).payload.end;
        let mut bytes = bytes.to_vec();
        let at = script_tail_offset(&bytes);
        bytes[at] = tail;
        bytes[end - 2] = automatic;
        bytes[end - 1] = skip;
        bytes
    };
    let forward = fixture.script("forward.xsh", "proc main(...xs: List[Str]) [io] { print xs.join(\",\") }\nmain(@args)\n");
    assert_forged_entry_misses("forwarded arguments claimed a main call", &forward, &fixture.cache("forward"), flags(MAIN_CALL, 1, 0));
    assert_forged_entry_misses("forwarded arguments claimed ordinary", &forward, &fixture.cache("forward-ordinary"), flags(ORDINARY, 1, 0));
    let declared = fixture.script("declared.xsh", "print \"tail\"\nproc main(...xs: List[Str]) [io] { print \"main\" }\n");
    assert_forged_entry_misses("final declaration claimed a main call", &declared, &fixture.cache("declared"), flags(MAIN_CALL, 1, 0));
    assert_forged_entry_misses("final declaration claimed forwarding", &declared, &fixture.cache("declared-forward"), flags(FORWARD, 1, 1));
}

#[test]
fn prepared_cache_initializes_a_module_in_a_non_utf8_directory_once() {
    use std::os::unix::ffi::OsStrExt;
    let fixture = Fixture::new();
    let count = fixture.root.path().join("COUNT");
    let directory = fixture.root.path().join(std::ffi::OsStr::from_bytes(b"plugins-\xff"));
    match std::fs::create_dir(&directory) {
        Ok(()) => {}
        Err(error) if cfg!(target_os = "macos") && error.raw_os_error() == Some(libc::EILSEQ) => {
            eprintln!("host filesystem rejected invalid UTF-8 directory name: {error}");
            return;
        }
        Err(error) => panic!("create a directory whose name is not UTF-8: {error}"),
    }
    std::fs::write(directory.join("counted.xsh"), format!(
        "##! Counted.\n\nproc bump() [fs, error] -> Result[Int] {{\n  let file = p{count:?}\n  let count = if file.exists() {{ file.read_text()? as Int }} else {{ 0 }}\n  file.write(f\"{{count + 1}}\")?\n  Ok(count + 1)\n}}\n\n## Times initialized.\nexport let value: Int = bump()?\n",
    )).expect("write the module");
    std::fs::write(directory.join("loader.xsh"),
        "type Counted = module { export let value: Int }\nfor file in [p\"counted.xsh\", p\"./counted.xsh\"] {\n  print module.load(file)?.require(Counted)?.value\n}\n",
    ).expect("write the loader");
    let cache = fixture.cache("non-utf8");
    for (label, setting) in [("off", None), ("cold", Some(&cache)), ("warm", Some(&cache))] {
        let _ = std::fs::remove_file(&count);
        let run = full_verifying_xsh().arg("loader.xsh").current_dir(&directory)
            .env(CACHE_ENV, setting.map_or(Path::new("off"), PathBuf::as_path)).stdin(Stdio::null())
            .output().expect("run xsh");
        assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n1\n", "{label}: the module initialized more than once: {run:?}");
        assert!(run.status.success(), "{label}: {run:?}");
    }
}

const RECEIPT_ENV: &str = "XSH_PREPARED_CACHE_RECEIPT";

fn xsh_with_receipt(script: &Path, args: &[&str], cache: Option<&Path>, receipt: &Path) -> (Output, String) {
    let (output, line) = xsh_with_raw_receipt(script, args, cache, receipt);
    let pid = format!("\"pid\":{},", output_pid(&line));
    (output, without_phases(&line.replacen(&pid, "", 1)))
}

fn xsh_with_raw_receipt(script: &Path, args: &[&str], cache: Option<&Path>, receipt: &Path) -> (Output, String) {
    let _ = std::fs::remove_file(receipt);
    let mut command = full_verifying_xsh();
    command.arg(script).args(args).env(CACHE_ENV, cache.map_or(Path::new("off"), |cache| cache)).env(RECEIPT_ENV, receipt).stdin(Stdio::null());
    let output = command.output().expect("run xsh");
    let text = std::fs::read_to_string(receipt).unwrap_or_default();
    let [line] = text.lines().collect::<Vec<_>>()[..] else { panic!("expected one receipt line, got {text:?}") };
    (output, line.to_owned())
}

fn phase_counts(line: &str) -> Vec<(String, u32)> {
    let phases = &line[line.find("\"phases\":{").unwrap_or_else(|| panic!("receipt lacks phases: {line}")) + 10..];
    phases.split("},").map(|phase| {
        let (name, rest) = phase.trim_start_matches('"').split_once("\":{\"count\":").unwrap_or_else(|| panic!("malformed phase in {line}"));
        (name.to_owned(), rest.split(',').next().and_then(|count| count.parse().ok()).expect("numeric phase count"))
    }).collect()
}

fn without_phases(line: &str) -> String {
    let start = line.find(",\"phases\":").unwrap_or_else(|| panic!("receipt lacks phases: {line}"));
    format!("{}}}", &line[..start])
}

fn output_pid(line: &str) -> u32 {
    let start = line.find("\"pid\":").expect("receipt names its process") + 6;
    line[start..].split(',').next().and_then(|pid| pid.parse().ok()).expect("numeric pid")
}

fn quoted_after<'a>(line: &'a str, key: &str) -> &'a str {
    let start = line.find(key).unwrap_or_else(|| panic!("receipt lacks {key}: {line}")) + key.len();
    line[start..].split('"').next().expect("quoted receipt field")
}

fn entry_outcome(line: &str) -> (&str, &str) {
    (quoted_after(line, "\"lookup\":\""), quoted_after(line, "\"store\":\""))
}

fn module_count(line: &str, name: &str) -> u32 {
    let modules = &line[line.find("\"modules\":").expect("receipt counts modules")..];
    let key = format!("\"{name}\":");
    let start = modules.find(&key).unwrap_or_else(|| panic!("receipt lacks module {name}: {line}")) + key.len();
    modules[start..].split([',', '}']).next().and_then(|count| count.parse().ok()).expect("numeric module count")
}

fn receipt(policy: &str, lookup: &str, store: &str, modules: &[(&str, u32)]) -> String {
    receipt_with_units(policy, lookup, store, modules, &[])
}

fn receipt_with_units(policy: &str, lookup: &str, store: &str, modules: &[(&str, u32)], units: &[(&str, u32)]) -> String {
    let counts = |names: &[&str], found: &[(&str, u32)]| names.iter().map(|name| {
        format!("\"{name}\":{}", found.iter().find(|(key, _)| key == name).map_or(0, |(_, count)| *count))
    }).collect::<Vec<_>>().join(",");
    let modules = counts(&["disabled", "hit", "hit_checked", "miss", "rejected", "none", "stored", "store_failed", "store_declined"], modules);
    let units = counts(&["shared", "hit", "built", "none", "stored", "store_failed", "store_declined"], units);
    format!("{{\"receipt\":\"xsh-prepared-cache\",\"version\":1,\"policy\":\"{policy}\",\"entry\":{{\"lookup\":\"{lookup}\",\"store\":\"{store}\",\"proof\":\"none\"}},\"modules\":{{{modules}}},\"units\":{{{units}}}}}")
}

#[test]
fn prepared_cache_receipt_reports_each_entry_outcome() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let receipt_path = fixture.root.path().join("receipt.jsonl");
    let expected = xsh(&greet, &[], None);
    let run = |label: &str, cache: Option<&Path>, lookup: &str, store: &str| {
        let (output, line) = xsh_with_receipt(&greet, &[], cache, &receipt_path);
        assert_same_run(label, &expected, &output);
        let policy = if cache.is_some() { "directory" } else { "off" };
        assert_eq!(line, receipt(policy, lookup, store, &[]), "{label}");
    };
    run("off", None, "disabled", "none");
    let cache = fixture.cache("receipt");
    run("cold", Some(&cache), "miss", "stored");
    assert_eq!(std::fs::metadata(&receipt_path).expect("stat receipt").permissions().mode() & 0o777, 0o600);
    let stored = stored_entries(&cache);
    run("warm", Some(&cache), "hit", "none");
    assert_eq!(stored_entries(&cache), stored);

    for suffix in [".whole.xshprep", ".manifest.xshprep"] {
        let (name, original) = stored.iter().find(|(name, _)| name.ends_with(suffix)).expect("stored entry");
        let mut damaged = original.bytes.clone();
        let middle = damaged.len() / 2;
        damaged[middle] ^= 0x40;
        std::fs::write(cache.join(name), damaged).expect("damage entry");
        run(&format!("damaged {suffix}"), Some(&cache), "rejected", "stored");
        assert_eq!(stored_entries(&cache)[name].bytes, original.bytes, "{suffix}: the rejected entry was not rebuilt");
    }

    let unwritable = fixture.cache("unwritable");
    std::fs::create_dir_all(&unwritable).expect("create cache directory");
    std::fs::set_permissions(&unwritable, std::fs::Permissions::from_mode(0o500)).expect("make cache read-only");
    let refused = refuses_writes(&unwritable);
    if refused {
        run("unwritable", Some(&unwritable), "miss", "store_failed");
    }
    std::fs::set_permissions(&unwritable, std::fs::Permissions::from_mode(0o700)).expect("restore cache directory");
    if refused {
        assert!(stored_entries(&unwritable).is_empty());
    }

    let rejected = fixture.script("rejected.xsh", "let count: Int = \"many\"\nprint count\n");
    let (output, line) = xsh_with_receipt(&rejected, &[], Some(&cache), &receipt_path);
    assert_same_run("declined", &xsh(&rejected, &[], None), &output);
    assert_eq!(line, receipt("directory", "miss", "store_declined", &[]));
}

#[test]
fn prepared_cache_receipt_counts_module_images() {
    let fixture = Fixture::new();
    std::fs::write(fixture.root.path().join("recipe.xsh"), RECIPE).expect("write recipe module");
    let loader = recipe_loader(&fixture, "loader.xsh", "");
    let receipt_path = fixture.root.path().join("receipt.jsonl");
    let expected = xsh(&loader, &[], None);
    let cache = fixture.cache("module-receipt");
    let cases: [(&str, Option<&Path>, &str, &str, &[(&str, u32)], &[(&str, u32)]); 3] = [
        ("off", None, "disabled", "none", &[("disabled", 1), ("none", 1)], &[("built", 1), ("none", 1)]),
        ("cold", Some(&cache), "miss", "stored", &[("miss", 1), ("stored", 1)], &[("built", 1), ("stored", 1)]),
        ("warm", Some(&cache), "hit", "none", &[("hit", 1), ("none", 1)], &[("hit", 1)]),
    ];
    for (label, setting, lookup, store, modules, units) in cases {
        let (output, line) = xsh_with_receipt(&loader, &[], setting, &receipt_path);
        assert_same_run(label, &expected, &output);
        let policy = if setting.is_some() { "directory" } else { "off" };
        assert_eq!(line, receipt_with_units(policy, lookup, store, modules, units), "{label}");
    }
    let [(name, original)] = module_images(&cache).into_iter().collect::<Vec<_>>().try_into().expect("one module image");
    let mut damaged = original.bytes.clone();
    let middle = damaged.len() / 2;
    damaged[middle] ^= 0x40;
    std::fs::write(cache.join(&name), damaged).expect("damage module image");
    let (output, line) = xsh_with_receipt(&loader, &[], Some(&cache), &receipt_path);
    assert_same_run("damaged module", &expected, &output);
    assert_eq!(line, receipt_with_units("directory", "hit", "none", &[("rejected", 1), ("stored", 1)], &[("hit", 1)]));
    assert_eq!(module_images(&cache)[&name].bytes, original.bytes, "the rejected module image was not rebuilt");
}

#[test]
fn prepared_cache_declines_inferred_schema_unit_without_changing_results() {
    let fixture = Fixture::new();
    fixture.script("common.xsh", "##! Common.\n\n## Settings with a default.\nexport type Settings = {name: Str, level: Int = 1}\n\n## Reads settings.\nexport pure reading(x: Str) { Settings(name: x) }\n");
    for name in ["first.xsh", "second.xsh"] {
        fixture.script(name, "##! Plugin.\nuse common\n\n## Returns the settings level.\nexport pure value(x: Str) -> Int { common.reading(x).level }\n");
    }
    let loader = fixture.script("loader.xsh", &format!(
        "type Plugin = module {{\n  export pure value(x: Str) -> Int\n}}\nfor name in [\"first\", \"second\"] {{\n  let plugin = module.load(fp\"{}/{{name}}.xsh\")?.require(Plugin)?\n  print (plugin.value(\"hello\"))\n}}\n",
        fixture.root.path().display(),
    ));
    let receipt_path = fixture.root.path().join("receipt.jsonl");
    let cache = fixture.cache("units-declined");
    let (off, line) = xsh_with_receipt(&loader, &[], None, &receipt_path);
    assert!(off.status.success(), "{off:?}");
    assert_eq!(off.stdout, b"1\n1\n");
    assert!(off.stderr.is_empty(), "{off:?}");
    assert_eq!(line, receipt_with_units("off", "disabled", "none", &[("disabled", 2), ("none", 2)], &[("built", 1), ("shared", 1), ("none", 1)]));
    let (cold, line) = xsh_with_receipt(&loader, &[], Some(&cache), &receipt_path);
    assert_same_run("cold", &off, &cold);
    assert_eq!(line, receipt_with_units("directory", "miss", "stored", &[("miss", 2), ("stored", 2)], &[("built", 1), ("shared", 1), ("store_declined", 1)]));
    let stored = stored_entries(&cache);
    let (warm, line) = xsh_with_receipt(&loader, &[], Some(&cache), &receipt_path);
    assert_same_run("warm", &off, &warm);
    assert_eq!(line, receipt_with_units("directory", "hit", "none", &[("hit_checked", 2), ("none", 2)], &[]));
    assert_eq!(stored_entries(&cache), stored, "warm rebuilt the cache");
}

#[test]
fn prepared_cache_ignores_import_demand_from_omitted_native_tests() {
    let fixture = Fixture::new();
    fixture.script("arith.xsh", "##! Arithmetic.\n## Doubles a value.\nexport pure twice(x: Int) -> Int { x * 2 }\n");
    for (name, body, native_test, linked) in [
        ("test-only", "x + 6", "test doubles { assert arith.twice(5) == 10 }", false),
        ("nested-sugar", "x + 6", "test doubles {\n  for i, row in [[5]] {\n    for j, item in row {\n      assert arith.twice(item) == 10 + i + j\n    }\n  }\n}", false),
        ("runtime-only", "arith.twice(x) + 1", "", true),
        ("test-and-runtime", "arith.twice(x) + 1", "test doubles { assert arith.twice(5) == 10 }", true),
    ] {
        let plugin = fixture.script(&format!("{name}.xsh"), &format!(
            "##! Plugin.\nuse arith\n\n## Value.\nexport pure value(x: Int) -> Int {{ {body} }}\n\n{native_test}\n",
        ));
        let host = fixture.script(&format!("{name}-host.xsh"), &format!(
            "type Plugin = module {{ export pure value(x: Int) -> Int }}\nlet plugin = module.load(p{plugin:?})?.require(Plugin)?\nprint (plugin.value(5))\n",
        ));
        let cache = fixture.cache(name);
        let receipt = receipt_path(&cache);
        let expected = xsh(&host, &[], None);
        assert_eq!(expected.status.code(), Some(0), "{name}: {}", String::from_utf8_lossy(&expected.stderr));
        assert_eq!(expected.stdout, b"11\n", "{name}");
        assert!(expected.stderr.is_empty(), "{name}: {}", String::from_utf8_lossy(&expected.stderr));

        let (cold, line) = xsh_with_receipt(&host, &[], Some(&cache), &receipt);
        assert_same_run(name, &expected, &cold);
        let cold_units: &[(&str, u32)] = if linked { &[("built", 1), ("stored", 1)] } else { &[] };
        assert_eq!(line, receipt_with_units("directory", "miss", "stored", &[("miss", 1), ("stored", 1)], cold_units), "{name} cold");
        let stored = stored_entries(&cache);
        assert_eq!(stored.keys().filter(|entry| entry.ends_with(".unit.xshprep")).count(), if linked { 1 } else { 0 }, "{name}");

        let (warm, line) = xsh_with_receipt(&host, &[], Some(&cache), &receipt);
        assert_same_run(name, &expected, &warm);
        let warm_units: &[(&str, u32)] = if linked { &[("hit", 1)] } else { &[] };
        assert_eq!(line, receipt_with_units("directory", "hit", "none", &[("hit", 1), ("none", 1)], warm_units), "{name} warm");
        assert_eq!(stored_entries(&cache), stored, "{name} warm rebuilt an image");
    }
}

#[test]
fn prepared_cache_receipt_counts_units_shared_between_loads() {
    let fixture = Fixture::new();
    let helper = |factor: u32| format!("##! Shared arithmetic.\n\n## Scales a value.\nexport pure scale(x: Int) -> Int {{ x * {factor} }}\n");
    std::fs::write(fixture.root.path().join("arith.xsh"), helper(2)).expect("write the shared module");
    for name in ["first.xsh", "second.xsh"] {
        fixture.script(name, "##! Plugin.\nuse arith\n\n## Value.\nexport pure value(x: Int) -> Int { arith.scale(x) + 1 }\n");
    }
    let loader = fixture.script("loader.xsh", &format!(
        "type Plugin = module {{\n  export pure value(x: Int) -> Int\n}}\nfor name in [\"first\", \"second\"] {{\n  let plugin = module.load(fp\"{}/{{name}}.xsh\")?.require(Plugin)?\n  print (plugin.value(5))\n}}\n",
        fixture.root.path().display(),
    ));
    let receipt_path = fixture.root.path().join("receipt.jsonl");
    let cache = fixture.cache("units");
    let cases: [(&str, Option<&Path>, &str, &str, &[(&str, u32)], &[(&str, u32)]); 3] = [
        ("off", None, "disabled", "none", &[("disabled", 2), ("none", 2)], &[("built", 1), ("shared", 1), ("none", 1)]),
        ("cold", Some(&cache), "miss", "stored", &[("miss", 2), ("stored", 2)], &[("built", 1), ("shared", 1), ("stored", 1)]),
        ("warm", Some(&cache), "hit", "none", &[("hit", 2), ("none", 2)], &[("hit", 1), ("shared", 1)]),
    ];
    for (label, setting, lookup, store, modules, units) in cases {
        let (output, line) = xsh_with_receipt(&loader, &[], setting, &receipt_path);
        assert_eq!((output.status.success(), output.stdout.as_slice()), (true, b"11\n11\n".as_slice()), "{label}: {}", String::from_utf8_lossy(&output.stderr));
        let policy = if setting.is_some() { "directory" } else { "off" };
        assert_eq!(line, receipt_with_units(policy, lookup, store, modules, units), "{label}");
    }
    std::fs::write(fixture.root.path().join("arith.xsh"), helper(3)).expect("edit the shared module");
    let (output, line) = xsh_with_receipt(&loader, &[], Some(&cache), &receipt_path);
    assert_eq!((output.status.success(), output.stdout.as_slice()), (true, b"16\n16\n".as_slice()), "edited: {}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(line, receipt_with_units("directory", "hit", "none", &[("miss", 2), ("stored", 2)], &[("built", 1), ("shared", 1), ("stored", 1)]), "edited");
}

#[test]
fn prepared_cache_shares_units_for_qualified_enum_constructors() {
    let fixture = Fixture::new();
    fixture.script("common.xsh", r#"##! Common nominal values.

## A value with an optional payload.
export enum Column { Empty, Item(Int) }

## Return the payload or zero.
export pure total(col: Column) -> Int {
  match col {
    Empty => 0
    Item(value) => value
  }
}
"#);
    for (file, alias, offset) in [("first.xsh", "common", 0), ("second.xsh", "other", 3)] {
        fixture.script(file, &format!(r#"##! Plugin.
use common as {alias}

## Construct both variants and pass them to the same shared unit.
export pure value(x: Int) -> Int {{
  {alias}.total({alias}.Item(x + {offset})) + {alias}.total({alias}.Empty)
}}
"#));
    }
    let loader = fixture.script("loader.xsh", &format!(
        "type Plugin = module {{\n  export pure value(x: Int) -> Int\n}}\nfor name in args {{\n  let plugin = module.load(fp\"{}/{{name}}.xsh\")?.require(Plugin)?\n  print (plugin.value(5))\n}}\n",
        fixture.root.path().display(),
    ));
    let receipt_path = fixture.root.path().join("receipt.jsonl");
    let cache = fixture.cache("qualified-tag-units");
    let cases: [(&str, Option<&Path>, &str, &str, &[(&str, u32)], &[(&str, u32)]); 3] = [
        ("off", None, "disabled", "none", &[("disabled", 2), ("none", 2)], &[("built", 1), ("shared", 1), ("none", 1)]),
        ("cold", Some(&cache), "miss", "stored", &[("miss", 2), ("stored", 2)], &[("built", 1), ("shared", 1), ("stored", 1)]),
        ("warm", Some(&cache), "hit", "none", &[("hit", 2), ("none", 2)], &[("hit", 1), ("shared", 1)]),
    ];
    for (label, setting, lookup, store, modules, units) in cases {
        let (output, line) = xsh_with_receipt(&loader, &["first", "second"], setting, &receipt_path);
        assert!(output.status.success(), "{label}: {}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(output.stdout, b"5\n8\n", "{label}");
        assert!(output.stderr.is_empty(), "{label}: {output:?}");
        let policy = if setting.is_some() { "directory" } else { "off" };
        assert_eq!(line, receipt_with_units(policy, lookup, store, modules, units), "{label}");
    }

    fixture.script("escaped.xsh", r#"##! Plugin.
use common as other

type Tools = module { export pure total(col: other.Column) -> Int }

pure via_tools(tools: Tools, col: other.Column) -> Int { tools.total(col) }

## Pass the whole namespace as a constructor operand's argument.
export pure value(x: Int) -> Int {
  other.total(other.Item(via_tools(other, other.Item(x)))) + other.total(other.Empty)
}
"#);
    fixture.script("shorthand.xsh", r#"##! Plugin.
use common as other

## A list shorthand operand still names the namespace itself as a value.
export pure value(x: Int) -> Int {
  other.total(other.Item([{other}].len() + x - 1)) + other.total(other.Empty)
}
"#);
    for escaped in ["escaped", "shorthand"] {
        let escaped_cache = fixture.cache(escaped);
        let cases: [(&str, Option<&Path>, &str, &str, &[(&str, u32)]); 3] = [
            ("off", None, "disabled", "none", &[("disabled", 1), ("none", 1)]),
            ("cold", Some(&escaped_cache), "miss", "stored", &[("miss", 1), ("stored", 1)]),
            ("warm", Some(&escaped_cache), "hit", "none", &[("hit", 1), ("none", 1)]),
        ];
        for (label, setting, lookup, store, modules) in cases {
            let (output, line) = xsh_with_receipt(&loader, &[escaped], setting, &receipt_path);
            assert!(output.status.success(), "{escaped} {label}: {}", String::from_utf8_lossy(&output.stderr));
            assert_eq!(output.stdout, b"5\n", "{escaped} {label}");
            assert!(output.stderr.is_empty(), "{escaped} {label}: {output:?}");
            let policy = if setting.is_some() { "directory" } else { "off" };
            assert_eq!(line, receipt(policy, lookup, store, modules), "{escaped} {label}: the namespace must not link");
        }
    }
}

#[test]
fn prepared_cache_receipt_counts_each_image_load_phase() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let cache = fixture.cache("phases");
    let counts = |label: &str| {
        let (output, line) = xsh_in(&greet, &[], &cache, &[], None);
        assert!(output.status.success(), "{label}: {output:?}");
        phase_counts(&line)
    };
    let expected = |decode: u32, structure: u32, proof: u32, full: u32| {
        vec![("decode".to_owned(), decode), ("structure".to_owned(), structure), ("proof".to_owned(), proof), ("full".to_owned(), full)]
    };
    assert_eq!(counts("cold"), expected(0, 0, 0, 0));
    assert_eq!(counts("first hit"), expected(1, 1, 0, 1));
    let trusted = if cfg!(any(target_os = "linux", target_os = "macos")) { expected(1, 1, 1, 0) } else { expected(1, 1, 0, 1) };
    assert_eq!(counts("trusted hit"), trusted);
}

fn entry_proof(line: &str) -> &str {
    quoted_after(line, "\"proof\":\"")
}

/// Runs `script` against `cache` with a receipt and extra environment, and
/// returns its output, receipt line and phase counts.
fn xsh_in(script: &Path, args: &[&str], cache: &Path, env: &[(&str, &str)], directory: Option<&Path>) -> (Output, String) {
    let receipt = receipt_path(cache);
    let _ = std::fs::remove_file(&receipt);
    let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
    command.arg(script).args(args).env(CACHE_ENV, cache).env(RECEIPT_ENV, &receipt).envs(env.iter().copied()).stdin(Stdio::null());
    if let Some(directory) = directory {
        command.current_dir(directory);
    }
    let output = command.output().expect("run xsh");
    let text = std::fs::read_to_string(&receipt).unwrap_or_default();
    let [line] = text.lines().collect::<Vec<_>>()[..] else { panic!("expected one receipt line, got {text:?}: {output:?}") };
    (output, line.to_owned())
}

/// The payload of a stored entry, whose length and seal must cover it.
fn entry_payload(bytes: &[u8]) -> std::ops::Range<usize> {
    let payload = envelope(bytes).payload;
    assert_eq!(&bytes[..8], b"XSHPREP1");
    assert_eq!(payload.end + CHECKSUM_BYTES, bytes.len(), "the stored length covers the payload");
    assert_eq!(*blake3::hash(&bytes[payload.clone()]).as_bytes(), bytes[payload.end..], "the entry is sealed");
    payload
}

/// The name of the file that holds the proof of the image `image`.
fn proof_name(image: &str) -> String {
    let (key, tag) = image.split_at(65);
    format!("{key}proof-{tag}")
}

/// The proofs that a hit added to `before`, asserting that it kept every
/// file of `before` as it was, inode included, and added nothing else.
fn added_proofs(label: &str, before: &BTreeMap<String, StoredEntry>, after: &BTreeMap<String, StoredEntry>) -> Vec<String> {
    for (name, entry) in before {
        assert!(after.get(name) == Some(entry), "{label}: the hit rewrote or removed {name}");
    }
    let proofs = before.keys().map(|name| proof_name(name)).collect::<Vec<_>>();
    let added = after.keys().filter(|name| !before.contains_key(*name)).cloned().collect::<Vec<_>>();
    for name in &added {
        assert!(proofs.contains(name), "{label}: the hit added {name}, which is no proof of a stored image");
        let entry = &after[name].bytes;
        assert!(entry[entry_payload(entry)].starts_with(b"XSHPRF01"), "{label}: {name} holds no proof section");
    }
    added
}

fn phase_count(line: &str, phase: &str) -> u32 {
    phase_counts(line).into_iter().find(|(name, _)| name == phase).map(|(_, count)| count).unwrap_or_else(|| panic!("receipt lacks phase {phase}: {line}"))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn image_entries(entries: &BTreeMap<String, StoredEntry>) -> Vec<&String> {
    entries.keys().filter(|name| name.ends_with(".whole.xshprep") || name.contains(".command-")).collect()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn prepared_cache_promotes_an_entry_image_on_its_first_hit_and_trusts_it_after() {
    let fixture = Fixture::new();
    let tool = fixture.script("tool.xsh", TOOL);
    for (label, args) in [("whole", &["--help"][..]), ("command", &["repo", "check", "--repo", "/x"][..])] {
        let expected = xsh(&tool, args, None);
        let cache = fixture.cache(label);
        let (cold, line) = xsh_in(&tool, args, &cache, &[], None);
        assert_same_run(label, &expected, &cold);
        assert_eq!((entry_outcome(&line), entry_proof(&line)), (("miss", "stored"), "none"), "{label} cold: {line}");
        let provisional = stored_entries(&cache);
        let images = image_entries(&provisional);
        assert!(!images.is_empty(), "{label}: the cold run stored no entry image");

        let (first, line) = xsh_in(&tool, args, &cache, &[], None);
        assert_same_run(label, &expected, &first);
        assert_eq!((entry_outcome(&line), entry_proof(&line)), (("hit", "none"), "promoted"), "{label} first hit: {line}");
        assert_eq!((phase_count(&line, "structure"), phase_count(&line, "full"), phase_count(&line, "proof")), (1, 1, 0), "{label}: {line}");
        let promoted = stored_entries(&cache);
        let [proof] = &added_proofs(label, &provisional, &promoted)[..] else { panic!("{label}: the first hit promoted one entry image") };
        assert!(images.iter().any(|image| proof_name(image) == *proof), "{label}: {proof}");
        let metadata = std::fs::metadata(cache.join(proof)).expect("stat the proof");
        assert_eq!((metadata.nlink(), metadata.permissions().mode() & 0o777), (1, 0o600), "{label}: {proof}");

        let (trusted, line) = xsh_in(&tool, args, &cache, &[], None);
        assert_same_run(label, &expected, &trusted);
        assert_eq!((entry_outcome(&line), entry_proof(&line)), (("hit", "none"), "trusted"), "{label} trusted hit: {line}");
        assert_eq!((phase_count(&line, "structure"), phase_count(&line, "full"), phase_count(&line, "proof")), (1, 0, 1), "{label}: {line}");
        assert_eq!(stored_entries(&cache), promoted, "{label}: a trusted hit changed the cache");

        for (mode, env) in [("forced full", &[(VERIFY_ENV, "full")][..]), ("unknown setting", &[(VERIFY_ENV, "fast")][..])] {
            let (forced, line) = xsh_in(&tool, args, &cache, env, None);
            assert_same_run(mode, &expected, &forced);
            assert_eq!((entry_outcome(&line), entry_proof(&line)), (("hit", "none"), "none"), "{label} {mode}: {line}");
            assert_eq!((phase_count(&line, "full"), phase_count(&line, "proof")), (1, 0), "{label} {mode}: {line}");
            assert_eq!(stored_entries(&cache), promoted, "{label} {mode}: the hit changed the cache");
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn prepared_cache_trusted_and_forced_full_hits_match_uncached_runs_under_the_oracle() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint f\"args {args.join(\",\")} {helper.value()}\"\n");
    let failing = fixture.script("failing.xsh", "proc inner(name: Str) -> Result[Int] {\n  fail f\"no value for {name}\"\n}\nprint \"before\"\nprint (inner(\"key\")?)\n");
    let tool = fixture.script("tool.xsh", TOOL);
    let selected = fixture.script("selected.xsh", &format!("# xsh: selected-cli\n{PROJECTED_TOOL}"));
    let scoring = fixture.script("scoring.xsh", r#"proc score(mode: Str, values: List[Int], n: Int, accept_later: Bool) -> Int {
  var total = 0
  for i in range(n) {
    let points = (values[i] + 2) * 3
    if points > 9 and ((accept_later or i < 2) and i != 2) {
      match mode {
        "double" => { total += points * 2 },
        "plain" => { total += points },
        else => { total += 2 }
      }
    } else {
      total += 1
    }
  }
  total
}
print score("double", [1, 2, 3, 4], 4, true)
print score("plain", [1, 2, 3, 4], 4, true)
print score("other", [1, 2, 3, 4], 4, false)
"#);
    let input = fixture.root.path().join("input.txt");
    std::fs::write(&input, "pear\napple\npear\n").expect("write core command input");
    let input = input.to_str().expect("fixture path is UTF-8");
    let core = |name: &str| Path::new(cargo_env!("CARGO_MANIFEST_DIR")).join("core").join(name);
    let (sort, uniq, awk) = (core("sort.xsh"), core("uniq.xsh"), core("awk.xsh"));
    let cases: [(&str, &Path, &[&str]); 9] = [
        ("nested immediate operands and branches", &scoring, &[]),
        ("arguments", &greet, &["a", "b c"]),
        ("traceback", &failing, &[]),
        ("subcommand", &tool, &["repo", "sync-all", "mirror"]),
        ("selected usage error", &selected, &["repo", "check", "--deep-scan=maybe"]),
        ("core sort", &sort, &[input]),
        ("core uniq", &uniq, &["-c", input]),
        ("core awk", &awk, &["{ n += length($0) } END { print n }", input]),
        ("core awk usage error", &awk, &["--no-such-option"]),
    ];
    let other = fixture.root.path().join("elsewhere");
    std::fs::create_dir_all(&other).expect("create another working directory");
    for (index, (label, script, args)) in cases.into_iter().enumerate() {
        let expected = xsh(script, args, None);
        let cache = fixture.cache(&format!("oracle-{index}"));
        let oracle = [(ORACLE_ENV, "1")];
        let states = ["none", "promoted", "trusted", "trusted", "none"];
        for (step, proof) in states.into_iter().enumerate() {
            let env: &[(&str, &str)] = match step {
                3 => &[(ORACLE_ENV, "1"), ("LC_ALL", "C"), ("LANG", "de_DE.UTF-8"), ("XSH_PROOF_DETERMINISM_PROBE", "1")],
                4 => &[(ORACLE_ENV, "1"), (VERIFY_ENV, "full")],
                _ => &oracle,
            };
            let directory = (step == 3).then_some(other.as_path());
            let (output, line) = xsh_in(script, args, &cache, env, directory);
            assert_same_run(&format!("{label} step {step}"), &expected, &output);
            assert_eq!(entry_proof(&line), proof, "{label} step {step}: {line}");
        }
    }
}

/// A cache whose one entry image was promoted by a first hit.
#[cfg(any(target_os = "linux", target_os = "macos"))]
struct Promoted<'a> {
    script: &'a Path,
    args: &'a [&'a str],
    cache: PathBuf,
    expected: Output,
    image: String,
    proof: String,
    entries: BTreeMap<String, StoredEntry>,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl<'a> Promoted<'a> {
    fn new(script: &'a Path, args: &'a [&'a str], cache: PathBuf) -> Self {
        let expected = xsh(script, args, None);
        xsh_in(script, args, &cache, &[], None);
        let provisional = stored_entries(&cache);
        let (_, line) = xsh_in(script, args, &cache, &[], None);
        assert_eq!(entry_proof(&line), "promoted", "{line}");
        let entries = stored_entries(&cache);
        let [proof] = &added_proofs("first hit", &provisional, &entries)[..] else { panic!("one promoted entry image") };
        let image = provisional.keys().find(|name| proof_name(name) == *proof).expect("the promoted image").clone();
        Self { script, args, cache, expected, image, proof: proof.clone(), entries }
    }

    fn image(&self) -> &[u8] {
        &self.entries[&self.image].bytes
    }

    fn proof(&self) -> &[u8] {
        &self.entries[&self.proof].bytes
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.cache.join(name), bytes).expect("write a cache file");
    }

    /// Runs the script, which must behave as it does without a cache, and
    /// returns its lookup, store and proof outcomes.
    fn run(&self, label: &str) -> (String, String, String) {
        let (output, line) = xsh_in(self.script, self.args, &self.cache, &[], None);
        assert_same_run(label, &self.expected, &output);
        let (lookup, store) = entry_outcome(&line);
        (lookup.to_owned(), store.to_owned(), entry_proof(&line).to_owned())
    }

    fn assert_runs(&self, label: &str, (lookup, store, proof): (&str, &str, &str)) {
        assert_eq!(self.run(label), (lookup.to_owned(), store.to_owned(), proof.to_owned()), "{label}");
    }

    /// Asserts that a hit refuses the proof file as it now is, fully
    /// verifies, and stores the honest proof, which the next hit trusts.
    fn assert_proof_replaced(&self, label: &str) {
        self.assert_runs(label, REFUSED);
        self.assert_honest(label);
        self.assert_runs(label, TRUSTED);
    }

    fn assert_honest(&self, label: &str) {
        let left = stored_entries(&self.cache);
        assert_eq!(left.keys().collect::<Vec<_>>(), self.entries.keys().collect::<Vec<_>>(), "{label}: other files are left");
        for (name, entry) in &self.entries {
            assert!(left[name].bytes == entry.bytes, "{label}: {name} is not the honest file");
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
const REFUSED: (&str, &str, &str) = ("hit", "none", "refused");
#[cfg(any(target_os = "linux", target_os = "macos"))]
const TRUSTED: (&str, &str, &str) = ("hit", "none", "trusted");

/// `bytes` with a payload that `edit` changed, under a correct length and
/// seal.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn with_payload(bytes: &[u8], edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let layout = envelope(bytes);
    let mut payload = bytes[layout.payload.clone()].to_vec();
    edit(&mut payload);
    let mut sealed = bytes[..layout.payload.start].to_vec();
    sealed[layout.length].copy_from_slice(&(payload.len() as u64).to_le_bytes());
    sealed.extend_from_slice(&payload);
    sealed.extend_from_slice(&[0; CHECKSUM_BYTES]);
    reseal(sealed)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn prepared_cache_refuses_damaged_promoted_entries_and_proofs_bound_elsewhere() {
    let fixture = Fixture::new();
    let tool = fixture.script("tool.xsh", TOOL);
    let promoted = Promoted::new(&tool, &["repo", "check", "--repo", "/x"], fixture.cache("damaged-promoted"));
    let rebuilt = ("rejected", "stored", "none");
    for (name, original, outcome) in [(&promoted.image, promoted.image(), rebuilt), (&promoted.proof, promoted.proof(), REFUSED)] {
        let layout = envelope(original);
        let middle = layout.payload.start + layout.payload.len() / 2;
        let windows = [(0, "header"), (layout.length.start, "length"), (layout.payload.start, "payload magic"), (middle, "payload"),
            (layout.payload.end, "checksum")];
        let flipped = windows.iter().flat_map(|(start, region)| (0..4).flat_map(move |offset| [0x01, 0x80].map(|bit| {
            let mut damaged = original.to_vec();
            damaged[start + offset] ^= bit;
            (format!("{name} {region} byte {offset} bit {bit:#x}"), damaged)
        })));
        let cut = (1..=64).map(|cut| original.len() * cut / 65).chain([0]).map(|cut| (format!("{name} cut at {cut}"), original[..cut].to_vec()));
        let appended = (format!("{name} appended"), [original, &b"\0"[..]].concat());
        for (label, damaged) in flipped.chain(cut).chain([appended]) {
            promoted.write(name, &damaged);
            promoted.assert_runs(&label, outcome);
            promoted.assert_honest(&label);
        }
        promoted.assert_runs(name, TRUSTED);
    }

    let binding = [(8, "proof format", false), (16, "executable fingerprint", false), (16 + 32, "image digest", true)];
    for (at, region, replaced) in binding {
        let forged = with_payload(promoted.proof(), |proof| proof[at] ^= 0x01);
        promoted.write(&promoted.proof, &forged);
        promoted.assert_runs(region, REFUSED);
        let left = std::fs::read(promoted.cache.join(&promoted.proof)).expect("read the refused proof");
        let expected = if replaced { promoted.proof() } else { &forged };
        assert!(left == *expected, "{region}: a proof of this executable is replaced by the derived one and another executable's is left in place");
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn prepared_cache_derives_a_missing_proof_again() {
    let fixture = Fixture::new();
    let tool = fixture.script("tool.xsh", TOOL);
    let promoted = Promoted::new(&tool, &["status", "a"], fixture.cache("missing-proof"));
    std::fs::remove_file(promoted.cache.join(&promoted.proof)).expect("remove the proof");
    let before = stored_entries(&promoted.cache);
    promoted.assert_runs("missing proof", ("hit", "none", "promoted"));
    added_proofs("missing proof", &before, &stored_entries(&promoted.cache));
    promoted.assert_honest("missing proof");
    promoted.assert_runs("restored proof", TRUSTED);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn prepared_cache_holds_a_proof_that_outlived_its_image_to_the_next_image() {
    let fixture = Fixture::new();
    let tool = fixture.script("tool.xsh", TOOL);
    let promoted = Promoted::new(&tool, &["status", "a"], fixture.cache("orphan-proof"));
    let remove = || std::fs::remove_file(promoted.cache.join(&promoted.image)).expect("remove the image");
    remove();
    promoted.assert_runs("an honest proof without its image", ("miss", "stored", "none"));
    promoted.assert_runs("the image the proof is of, stored again", TRUSTED);
    remove();
    promoted.write(&promoted.proof, &with_payload(promoted.proof(), |proof| proof[16 + 32] ^= 0x01));
    promoted.assert_runs("a proof of another image without its image", ("miss", "stored", "none"));
    promoted.assert_proof_replaced("an image stored beside the proof of another");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn prepared_cache_never_trusts_a_proof_beside_an_image_it_is_not_of() {
    let fixture = Fixture::new();
    let tool = fixture.script("tool.xsh", TOOL);
    let promoted = Promoted::new(&tool, &["status", "a"], fixture.cache("replaced-image"));
    let replaced = with_payload(promoted.image(), |image| {
        let texts = image.windows(9).enumerate().filter(|(_, text)| text == b"TOP-LEVEL").map(|(at, _)| at).collect::<Vec<_>>();
        assert!(!texts.is_empty(), "the image holds the text the script prints");
        for at in texts {
            image[at..at + 9].copy_from_slice(b"TOP-LATER");
        }
    });
    promoted.write(&promoted.image, &replaced);
    let run = || xsh_in(&tool, &["status", "a"], &promoted.cache, &[], None);
    let (output, line) = run();
    assert_eq!(output.stdout, b"TOP-LATER\nstatus a\n", "the replaced image is a valid program of its own: {line}");
    assert_eq!((entry_outcome(&line), entry_proof(&line)), (("hit", "none"), "refused"), "{line}");
    let proof = std::fs::read(promoted.cache.join(&promoted.proof)).expect("read the replaced proof");
    assert_eq!(proof[entry_payload(&proof)][16 + 32..][..32], *blake3::hash(&replaced[entry_payload(&replaced)]).as_bytes());
    assert_eq!(entry_proof(&run().1), "trusted");
    promoted.write(&promoted.image, promoted.image());
    promoted.assert_proof_replaced("the first image beside the proof of the second");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn prepared_cache_refuses_the_proof_file_of_another_entry() {
    let fixture = Fixture::new();
    let tool = fixture.script("tool.xsh", TOOL);
    let other = fixture.script("other.xsh", &TOOL.replace("TOP-LEVEL", "SIBLING"));
    let promoted = Promoted::new(&tool, &["status", "a"], fixture.cache("entry"));
    let sibling = Promoted::new(&other, &["status", "a"], fixture.cache("sibling"));
    for (label, bytes) in [
        ("the proof of another key", sibling.proof().to_vec()),
        ("the image itself", promoted.image().to_vec()),
        ("the section of another proof in this entry's envelope", with_payload(promoted.proof(), |proof| {
            *proof = sibling.proof()[entry_payload(sibling.proof())].to_vec();
        })),
    ] {
        promoted.write(&promoted.proof, &bytes);
        promoted.assert_proof_replaced(label);
    }
    promoted.write(&promoted.image, promoted.proof());
    promoted.assert_runs("a proof file as the image", ("rejected", "stored", "none"));
    promoted.assert_honest("a proof file as the image");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn prepared_cache_refuses_writable_and_linked_proofs() {
    let fixture = Fixture::new();
    let tool = fixture.script("tool.xsh", TOOL);
    let promoted = Promoted::new(&tool, &["status", "a"], fixture.cache("private-proof"));
    let path = promoted.cache.join(&promoted.proof);
    let outside = fixture.root.path().join("outside.xshprep");

    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o620)).expect("loosen the proof");
    promoted.assert_proof_replaced("a group-writable proof");

    std::fs::hard_link(&path, &outside).expect("link the proof");
    promoted.assert_proof_replaced("a linked proof");
    assert_eq!(std::fs::read(&outside).expect("read link"), promoted.proof(), "the linked file was written");

    std::fs::remove_file(&path).expect("remove the proof");
    std::os::unix::fs::symlink(&outside, &path).expect("plant a symlink");
    promoted.assert_proof_replaced("a symlinked proof");
    assert!(std::fs::symlink_metadata(&path).expect("stat the proof").is_file());
    assert_eq!(std::fs::read(&outside).expect("read link target"), promoted.proof(), "the link target was written");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn prepared_cache_evicts_a_proof_with_its_image_and_counts_both() {
    let fixture = Fixture::new();
    let tool = fixture.script("tool.xsh", TOOL);
    let promoted = Promoted::new(&tool, &["status", "a"], fixture.cache("evicted-proof"));
    let dated = |name: &str, megabytes: u64, mtime: u64| {
        let file = std::fs::File::options().create(true).append(true).open(promoted.cache.join(name)).expect("open a cache file");
        if megabytes > 0 {
            file.set_len(megabytes << 20).expect("size a sparse file");
        }
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(mtime);
        file.set_times(std::fs::FileTimes::new().set_accessed(time).set_modified(time)).expect("date a cache file");
    };
    let image = |digit: &str| format!("{}.whole.xshprep", digit.repeat(64));
    let evict = |label: &str| {
        let script = fixture.script("evicting.xsh", &format!("print \"{label}\"\n"));
        assert_eq!(xsh(&script, &[], Some(&promoted.cache)).stdout, format!("{label}\n").as_bytes());
        stored_entries(&promoted.cache).into_keys().collect::<Vec<_>>()
    };

    let (old, recent) = (image("a"), image("b"));
    dated(&old, 1, 2_000);
    dated(&proof_name(&old), 1, 3_000);
    dated(&recent, 1, 1_000);
    dated(&proof_name(&recent), 510, 4_000_000_000);
    let left = evict("first");
    assert!(!left.contains(&old) && !left.contains(&proof_name(&old)), "the oldest image or its proof was kept: {left:?}");
    assert!(left.contains(&recent) && left.contains(&proof_name(&recent)), "an image was evicted before its recent proof: {left:?}");
    assert!(left.contains(&promoted.image) && left.contains(&promoted.proof), "eviction went past the limit: {left:?}");

    dated(&promoted.image, 0, 1_000);
    dated(&promoted.proof, 0, 1_000);
    dated(&proof_name(&recent), 513, 4_000_000_000);
    let left = evict("second");
    assert_eq!(left, [recent], "a proof outlived its image, was not counted, or went after its image");
    promoted.assert_runs("after the eviction", ("miss", "stored", "none"));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn prepared_cache_reports_a_promotion_it_could_not_store() {
    let fixture = Fixture::new();
    let tool = fixture.script("tool.xsh", TOOL);
    let args: &[&str] = &["status", "a"];
    let expected = xsh(&tool, args, None);
    let cache = fixture.cache("read-only-promotion");
    let (_, line) = xsh_in(&tool, args, &cache, &[], None);
    assert_eq!(entry_outcome(&line), ("miss", "stored"), "{line}");
    let provisional = stored_entries(&cache);
    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o500)).expect("make cache read-only");
    if refuses_writes(&cache) {
        for hit in ["first hit", "second hit"] {
            let (output, line) = xsh_in(&tool, args, &cache, &[], None);
            assert_same_run(hit, &expected, &output);
            assert_eq!((entry_outcome(&line), entry_proof(&line)), (("hit", "none"), "promote_failed"), "{hit}: {line}");
            assert_eq!(stored_entries(&cache), provisional, "{hit}: a read-only directory changed");
        }
    }
    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o700)).expect("restore cache directory");
}

#[cfg(target_os = "linux")]
#[test]
fn prepared_cache_never_trusts_the_proof_of_another_executable() {
    let fixture = Fixture::new();
    let tool = fixture.script("tool.xsh", TOOL);
    let args: &[&str] = &["status", "a"];
    let expected = xsh(&tool, args, None);
    let copy = fixture.root.path().join("xsh-copy");
    let mut binary = std::fs::read(cargo_env!("CARGO_BIN_EXE_xsh")).expect("read the xsh executable");
    binary.extend_from_slice(b"\0another build");
    std::fs::write(&copy, binary).expect("write a copied executable");
    std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o700)).expect("make the copy executable");
    let cache = fixture.cache("copied");
    for _ in 0..2 {
        xsh_in(&tool, args, &cache, &[], None);
    }
    let promoted = stored_entries(&cache);
    let receipt = receipt_path(&cache);
    let mut shared = None;
    for round in 0..3 {
        let _ = std::fs::remove_file(&receipt);
        let output = Command::new(&copy).arg(&tool).args(args).env(CACHE_ENV, &cache).env(RECEIPT_ENV, &receipt).stdin(Stdio::null())
            .output().expect("run the copied xsh");
        assert_same_run("copied executable", &expected, &output);
        let line = std::fs::read_to_string(&receipt).expect("read receipt");
        let outcome = (entry_outcome(&line), entry_proof(&line));
        let expected_outcome = match (*shared.get_or_insert(outcome.0.0 == "hit"), round) {
            (true, _) => (("hit", "none"), "refused"),
            (false, 0) => (("miss", "stored"), "none"),
            (false, 1) => (("hit", "none"), "promoted"),
            (false, _) => (("hit", "none"), "trusted"),
        };
        assert_eq!(outcome, expected_outcome, "round {round}: the copied executable: {line}");
        let (output, line) = xsh_in(&tool, args, &cache, &[], None);
        assert_same_run("original executable", &expected, &output);
        assert_eq!((entry_outcome(&line), entry_proof(&line)), (("hit", "none"), "trusted"), "round {round}: the original executable: {line}");
        let entries = stored_entries(&cache);
        for (name, entry) in &promoted {
            assert!(entries.get(name) == Some(entry), "round {round}: alternating executables rewrote {name}");
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn prepared_cache_concurrent_first_hits_publish_one_valid_promotion() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let expected = xsh(&greet, &[], None);
    let cache = fixture.cache("concurrent");
    xsh_in(&greet, &[], &cache, &[], None);
    let provisional = stored_entries(&cache);
    let image = provisional.keys().find(|name| name.ends_with(".whole.xshprep")).expect("a whole image");
    let stale = cache.join(format!(".{}.1.1.tmp", proof_name(image)));
    std::fs::write(&stale, b"XSHPREP1 the leftover of a killed promotion").expect("plant a stale temporary file");
    let runs = (0..8).map(|_| {
        let greet = greet.clone();
        let cache = cache.clone();
        std::thread::spawn(move || Command::new(cargo_env!("CARGO_BIN_EXE_xsh")).arg(&greet).env(CACHE_ENV, &cache).stdin(Stdio::null()).output().expect("run xsh"))
    }).collect::<Vec<_>>();
    for run in runs {
        assert_same_run("concurrent first hit", &expected, &run.join().expect("join run"));
    }
    let entries = entries_matching(&cache, |name| !name.starts_with('.'));
    assert_eq!(added_proofs("concurrent first hits", &provisional, &entries), [proof_name(image)]);
    for name in entries.keys() {
        assert_eq!(std::fs::metadata(cache.join(name)).expect("stat entry").nlink(), 1, "{name}");
    }
    assert_eq!(std::fs::read(&stale).expect("read stale file"), b"XSHPREP1 the leftover of a killed promotion");
    let (output, line) = xsh_in(&greet, &[], &cache, &[], None);
    assert_same_run("after the concurrent hits", &expected, &output);
    assert_eq!(entry_proof(&line), "trusted", "{line}");
}
