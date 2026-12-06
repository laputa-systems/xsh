use super::common::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::process::Output;

const CACHE_ENV: &str = "XSH_PREPARED_CACHE";
const ENTRY_SUFFIX: &str = ".xshprep";
const MODULE_SUFFIX: &str = ".module.xshprep";
const EXECUTABLE_SUFFIX: &str = ".xshexe";
const CHECKSUM_BYTES: usize = 32;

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

fn xsh(script: &Path, args: &[&str], cache: Option<&Path>) -> Output {
    let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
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

fn stored_entries(cache: &Path) -> BTreeMap<String, StoredEntry> {
    let Ok(entries) = std::fs::read_dir(cache) else { return BTreeMap::new() };
    entries
        .map(|entry| entry.expect("read cache entry"))
        .map(|entry| (entry.file_name().into_string().expect("cache entry names are UTF-8"), entry.path()))
        .filter(|(name, _)| !name.ends_with(EXECUTABLE_SUFFIX))
        .inspect(|(name, _)| assert!(name.ends_with(ENTRY_SUFFIX), "unexpected file left in the cache: {name}"))
        .map(|(name, path)| (name, StoredEntry::read(&path)))
        .collect()
}

fn assert_cached_runs_match(label: &str, script: &Path, args: &[&str], cache: &Path) -> BTreeMap<String, StoredEntry> {
    let expected = xsh(script, args, None);
    let cold = xsh(script, args, Some(cache));
    assert_same_run(&format!("{label} (cold)"), &expected, &cold);
    let stored = stored_entries(cache);
    assert!(!stored.is_empty(), "{label}: the cold run stored no prepared program");
    let warm = xsh(script, args, Some(cache));
    assert_same_run(&format!("{label} (warm)"), &expected, &warm);
    assert_eq!(stored_entries(cache), stored, "{label}: the warm run rebuilt its prepared program");
    stored
}

struct Fixture {
    root: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("create fixture directory");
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
    let selected = fixture.script("selected.xsh", &format!("# xsh: selected-cli\n{TOOL}"));
    let input = fixture.root.path().join("input.txt");
    std::fs::write(&input, "pear\napple\n").expect("write core command input");
    let input = input.to_str().expect("fixture path is UTF-8");
    let sort = Path::new(cargo_env!("CARGO_MANIFEST_DIR")).join("core/sort.xsh");
    let wc = Path::new(cargo_env!("CARGO_MANIFEST_DIR")).join("core/wc.xsh");
    let cases: [(&str, &Path, &[&str]); 13] = [
        ("arguments", &greet, &["a", "b c"]),
        ("traceback", &failing, &[]),
        ("dynamic module", &dynamic, &[]),
        ("subcommand", &tool, &["repo", "check", "--repo", "/x"]),
        ("rest subcommand", &tool, &["status", "a", "b"]),
        ("declared help", &tool, &["--help"]),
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
    let shared = fixture.cache("shared");
    for args in [&["repo", "check"][..], &["status", "z"], &["repo", "check"], &["--help"]] {
        assert_cached_runs_match("shared selected cache", &selected, args, &shared);
    }
}

#[test]
fn prepared_cache_stores_nothing_for_rejected_programs() {
    let fixture = Fixture::new();
    let rejected = fixture.script("rejected.xsh", "let count: Int = \"many\"\nprint count\n");
    let cache = fixture.cache("rejected");
    let expected = xsh(&rejected, &[], None);
    assert_eq!(expected.status.code(), Some(2));
    for _ in 0..2 {
        assert_same_run("rejected", &expected, &xsh(&rejected, &[], Some(&cache)));
        assert!(stored_entries(&cache).is_empty());
    }
}

#[test]
fn prepared_cache_rebuilds_after_a_module_edit() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let cache = fixture.cache("edit");
    let before = assert_cached_runs_match("before edit", &greet, &[], &cache);
    let helper = fixture.root.path().join("helper.xsh");
    let modified = std::fs::metadata(&helper).unwrap().modified().unwrap();
    std::fs::write(&helper, HELPER.replace("{ 1 }", "{ 2 }")).expect("edit helper module");
    std::fs::File::open(&helper).unwrap().set_modified(modified).unwrap();
    let edited = xsh(&greet, &[], Some(&cache));
    assert_same_run("after edit", &xsh(&greet, &[], None), &edited);
    assert_eq!(edited.stdout, b"2\n");
    let after = stored_entries(&cache);
    assert!(after.keys().any(|name| !before.contains_key(name)), "the edited closure reused the old prepared program");
    std::fs::write(fixture.root.path().join("helper.xsh"), HELPER).expect("restore helper module");
    assert_eq!(xsh(&greet, &[], Some(&cache)).stdout, b"1\n");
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
    let body = bytes.len() - CHECKSUM_BYTES;
    let checksum = *blake3::hash(&bytes[..body]).as_bytes();
    bytes[body..].copy_from_slice(&checksum);
    bytes
}

fn assert_damaged_entry_rebuilds(cache: &Path, name: &str, original: &StoredEntry, expected: &Output, run: impl Fn() -> Output) {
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
        std::fs::write(&path, damage(&original.bytes)).expect("damage cache entry");
        let damaged_inode = std::fs::metadata(&path).expect("stat damaged entry").ino();
        assert_same_run(label, expected, &run());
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
    assert_damaged_entry_rebuilds(&cache, &manifest, &stored[&manifest], &expected, || xsh(&greet, &["x"], Some(&cache)));
    let (name, original) = stored.into_iter().find(|(name, _)| name.ends_with(".whole.xshprep")).expect("missing whole-entry image");
    let path = cache.join(&name);
    assert_damaged_entry_rebuilds(&cache, &name, &original, &expected, || xsh(&greet, &["x"], Some(&cache)));

    let elsewhere = fixture.root.path().join("elsewhere.xshprep");
    std::fs::write(&elsewhere, &original.bytes).expect("copy entry");
    std::fs::remove_file(&path).expect("remove entry");
    std::os::unix::fs::symlink(&elsewhere, &path).expect("plant symlink");
    assert_same_run("symlinked entry", &expected, &xsh(&greet, &["x"], Some(&cache)));
    assert!(std::fs::symlink_metadata(&path).expect("stat replaced entry").file_type().is_file());

    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o770)).expect("share cache directory");
    std::fs::remove_file(&path).expect("remove entry");
    std::fs::remove_file(cache.join(manifest)).expect("remove manifest");
    assert_same_run("shared directory", &expected, &xsh(&greet, &["x"], Some(&cache)));
    assert!(stored_entries(&cache).is_empty(), "a group-writable cache directory received an entry");
    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o700)).expect("restore cache directory");
}

#[test]
fn prepared_cache_is_disabled_by_an_empty_setting() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "print \"plain\"\n");
    let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
    let output = command.arg(&greet).env(CACHE_ENV, "").current_dir(fixture.root.path()).output().expect("run xsh");
    assert_same_run("empty setting", &xsh(&greet, &[], None), &output);
    let names = std::fs::read_dir(fixture.root.path()).expect("list fixture").map(|entry| entry.unwrap().file_name()).collect::<Vec<_>>();
    assert_eq!(names.len(), 3, "an empty cache setting wrote files: {names:?}");
}

#[test]
fn prepared_cache_defaults_to_the_user_cache_directory_and_turns_off_by_setting() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let home = fixture.root.path().join("home");
    let xdg = fixture.root.path().join("xdg");
    std::fs::create_dir(&home).expect("create home");
    let run = |setting: Option<&str>, xdg_cache: Option<&Path>| {
        let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
        command.arg(&greet).env("HOME", &home).env_remove("XDG_CACHE_HOME").env_remove(CACHE_ENV).stdin(Stdio::null());
        if let Some(setting) = setting {
            command.env(CACHE_ENV, setting);
        }
        if let Some(xdg_cache) = xdg_cache {
            command.env("XDG_CACHE_HOME", xdg_cache);
        }
        command.output().expect("run xsh")
    };
    let expected = xsh(&greet, &[], None);
    let default = if cfg!(target_os = "macos") { home.join("Library/Caches/xsh/prepared") } else { home.join(".cache/xsh/prepared") };
    for setting in ["off", "", "relative/cache"] {
        assert_same_run(setting, &expected, &run(Some(setting), None));
        assert!(!home.join(".cache").exists() && !home.join("Library").exists() && !fixture.root.path().join("relative").exists(), "{setting:?} wrote a cache");
    }
    assert_same_run("default cold", &expected, &run(None, None));
    let stored = stored_entries(&default);
    assert!(!stored.is_empty(), "the default run stored nothing in {}", default.display());
    assert_eq!(std::fs::metadata(&default).expect("stat default cache").permissions().mode() & 0o777, 0o700);
    assert_same_run("default warm", &expected, &run(None, None));
    assert_eq!(stored_entries(&default), stored, "the warm default run rebuilt its prepared program");
    if !cfg!(target_os = "macos") {
        assert_same_run("xdg cold", &expected, &run(None, Some(&xdg)));
        assert!(!stored_entries(&xdg.join("xsh/prepared")).is_empty(), "XDG_CACHE_HOME was not used");
    }
}

#[test]
fn prepared_cache_never_creates_a_missing_home() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "print \"plain\"\n");
    let home = fixture.root.path().join("missing-home");
    let output = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"))
        .arg(&greet)
        .env("HOME", &home)
        .env_remove("XDG_CACHE_HOME")
        .env_remove(CACHE_ENV)
        .stdin(Stdio::null())
        .output()
        .expect("run xsh");
    assert_same_run("missing home", &xsh(&greet, &[], None), &output);
    assert!(!home.exists(), "the prepared cache created the missing home {}", home.display());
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
        let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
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
fn prepared_cache_refuses_a_directory_readable_by_others() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let expected = xsh(&greet, &[], None);
    let cache = fixture.cache("readable");
    let stored = assert_cached_runs_match("private", &greet, &[], &cache);
    for mode in [0o755, 0o750, 0o701] {
        std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(mode)).expect("loosen cache directory");
        let watch = DirectoryWatch::new(&cache);
        assert_same_run(&format!("mode {mode:o}"), &expected, &xsh(&greet, &[], Some(&cache)));
        assert_eq!(watch.touched_names(), Vec::<String>::new(), "a {mode:o} cache directory was used");
        assert_eq!(stored_entries(&cache), stored, "a {mode:o} cache directory changed");
    }
    for (name, _) in &stored {
        std::fs::remove_file(cache.join(name)).expect("remove entry");
    }
    assert_same_run("mode 701 without entries", &expected, &xsh(&greet, &[], Some(&cache)));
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
        assert_writable_and_linked_image_rebuilds(&cache.join(name), original, fixture.root.path(), &expected, || xsh(&greet, &[], Some(&cache)));
    }
}

fn assert_writable_and_linked_image_rebuilds(
    path: &Path,
    original: &StoredEntry,
    outside_cache: &Path,
    expected: &Output,
    run: impl Fn() -> Output,
) {
    for mode in [0o660, 0o602] {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("loosen entry");
        let loose_inode = std::fs::metadata(path).expect("stat entry").ino();
        assert_same_run(&format!("entry mode {mode:o}"), expected, &run());
        let rebuilt = std::fs::metadata(path).expect("stat rebuilt entry");
        assert_ne!(rebuilt.ino(), loose_inode, "a {mode:o} entry was reused");
        assert_eq!(rebuilt.permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read(path).expect("read rebuilt entry"), original.bytes);
    }
    let outside = outside_cache.join(path.file_name().unwrap());
    std::fs::hard_link(path, &outside).expect("link entry");
    assert_same_run("linked entry", expected, &run());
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
    let files = assert_cached_runs_match("private", &loader, &[], &cache);
    let manifests = files.iter().filter(|(name, _)| name.ends_with(".manifest.xshprep") && !entry_files.contains_key(*name)).collect::<Vec<_>>();
    let [(manifest, original)] = manifests[..] else { panic!("expected the plugin closure manifest") };
    assert_writable_and_linked_image_rebuilds(&cache.join(manifest), original, fixture.root.path(), &expected, || xsh(&loader, &[], Some(&cache)));
    let [(name, original)] = module_images(&cache).into_iter().collect::<Vec<_>>().try_into().expect("one module image");
    assert_writable_and_linked_image_rebuilds(&cache.join(name), &original, fixture.root.path(), &expected, || xsh(&loader, &[], Some(&cache)));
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
fn prepared_cache_rebuilds_damaged_module_images() {
    let fixture = Fixture::new();
    std::fs::write(fixture.root.path().join("recipe.xsh"), RECIPE).expect("write recipe module");
    let loader = recipe_loader(&fixture, "loader.xsh", "");
    let cache = fixture.cache("module-damage");
    let expected = xsh(&loader, &[], None);
    assert_cached_runs_match("undamaged", &loader, &[], &cache);
    let [(name, original)] = module_images(&cache).into_iter().collect::<Vec<_>>().try_into().expect("one module image");
    assert_damaged_entry_rebuilds(&cache, &name, &original, &expected, || xsh(&loader, &[], Some(&cache)));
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
        let invoke = |policy: &Path| Command::new(cargo_env!("CARGO_BIN_EXE_xsh"))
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
        let output = xsh(&script, &[], Some(&cache));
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
    let run = |policy: &Path| Command::new(cargo_env!("CARGO_BIN_EXE_xsh"))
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
    assert_same_run(&format!("{label} (forged)"), &fresh, &xsh(script, &["word"], Some(cache)));
    let rebuilt = stored_entries(cache).remove(name).expect("the rebuilt image");
    assert_ne!(rebuilt.inode, inode, "{label}: the forged image was installed");
    assert_eq!(rebuilt.bytes, original.bytes, "{label}: the rebuilt image differs");
}

fn script_tail_offset(bytes: &[u8]) -> usize {
    let end = envelope(bytes).payload.end;
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(bytes[end - 4], 0, "the image carries no command line");
    let families = (0..64).map(|count| end - 8 - 4 * count).find(|&at| word(at) == (end - 8 - at) / 4).expect("the error family table");
    assert_eq!(word(families - 4), 0, "the image declares no tags");
    families - 5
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
    std::fs::create_dir(root.join("nested")).expect("create a nested directory");
    let loader = fixture.script("spellings.xsh", &format!(
        "type Counted = module {{ export let value: Int }}\nfor file in [p\"{0}/counted.xsh\", p\"{0}/./counted.xsh\", p\"{0}/alias.xsh\", p\"{0}/nested/../counted.xsh\", p\"{0}/counted.xsh\"] {{\n  print module.load(file)?.require(Counted)?.value\n}}\n",
        root.display(),
    ));
    let cache = fixture.cache("spellings");
    let mut stored = BTreeMap::new();
    for (label, setting) in [("off", None), ("cold", Some(&cache)), ("warm", Some(&cache))] {
        let _ = std::fs::remove_file(&count);
        let run = xsh(&loader, &[], setting.map(PathBuf::as_path));
        assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n1\n1\n1\n1\n", "{label}: the module initialized more than once: {run:?}");
        assert!(run.status.success(), "{label}: {run:?}");
        match label {
            "cold" => stored = module_images(&cache),
            "warm" => assert_eq!(module_images(&cache), stored, "the warm run rebuilt the module image"),
            _ => {}
        }
    }
    assert_eq!(stored.len(), 1, "the cold run should store one module image");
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
    std::fs::create_dir(&directory).expect("create a directory whose name is not UTF-8");
    std::fs::write(directory.join("counted.xsh"), format!(
        "##! Counted.\n\nproc bump() [fs, error] -> Result[Int] {{\n  let file = p{count:?}\n  let count = if file.exists() {{ file.read_text()? as Int }} else {{ 0 }}\n  file.write(f\"{{count + 1}}\")?\n  Ok(count + 1)\n}}\n\n## Times initialized.\nexport let value: Int = bump()?\n",
    )).expect("write the module");
    std::fs::write(directory.join("loader.xsh"),
        "type Counted = module { export let value: Int }\nfor file in [p\"counted.xsh\", p\"./counted.xsh\"] {\n  print module.load(file)?.require(Counted)?.value\n}\n",
    ).expect("write the loader");
    let cache = fixture.cache("non-utf8");
    for (label, setting) in [("off", None), ("cold", Some(&cache)), ("warm", Some(&cache))] {
        let _ = std::fs::remove_file(&count);
        let run = Command::new(cargo_env!("CARGO_BIN_EXE_xsh")).arg("loader.xsh").current_dir(&directory)
            .env(CACHE_ENV, setting.map_or(Path::new("off"), PathBuf::as_path)).stdin(Stdio::null())
            .output().expect("run xsh");
        assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n1\n", "{label}: the module initialized more than once: {run:?}");
        assert!(run.status.success(), "{label}: {run:?}");
    }
}

const RECEIPT_ENV: &str = "XSH_PREPARED_CACHE_RECEIPT";

fn xsh_with_receipt(script: &Path, args: &[&str], cache: Option<&Path>, receipt: &Path) -> (Output, String) {
    let _ = std::fs::remove_file(receipt);
    let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
    command.arg(script).args(args).env(CACHE_ENV, cache.map_or(Path::new("off"), |cache| cache)).env(RECEIPT_ENV, receipt).stdin(Stdio::null());
    let output = command.output().expect("run xsh");
    let text = std::fs::read_to_string(receipt).unwrap_or_default();
    let [line] = text.lines().collect::<Vec<_>>()[..] else { panic!("expected one receipt line, got {text:?}") };
    let pid = format!("\"pid\":{},", output_pid(line));
    (output, line.replacen(&pid, "", 1))
}

fn output_pid(line: &str) -> u32 {
    let start = line.find("\"pid\":").expect("receipt names its process") + 6;
    line[start..].split(',').next().and_then(|pid| pid.parse().ok()).expect("numeric pid")
}

fn receipt(policy: &str, lookup: &str, store: &str, modules: &[(&str, u32)]) -> String {
    let names = ["disabled", "hit", "hit_checked", "miss", "rejected", "none", "stored", "store_failed", "store_declined"];
    let counts = names.iter().map(|name| {
        format!("\"{name}\":{}", modules.iter().find(|(key, _)| key == name).map_or(0, |(_, count)| *count))
    }).collect::<Vec<_>>().join(",");
    format!("{{\"receipt\":\"xsh-prepared-cache\",\"version\":1,\"policy\":\"{policy}\",\"entry\":{{\"lookup\":\"{lookup}\",\"store\":\"{store}\"}},\"modules\":{{{counts}}}}}")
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
    run("unwritable", Some(&unwritable), "miss", "store_failed");
    std::fs::set_permissions(&unwritable, std::fs::Permissions::from_mode(0o700)).expect("restore cache directory");
    assert!(stored_entries(&unwritable).is_empty());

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
    let cases: [(&str, Option<&Path>, &str, &str, &[(&str, u32)]); 3] = [
        ("off", None, "disabled", "none", &[("disabled", 1), ("none", 1)]),
        ("cold", Some(&cache), "miss", "stored", &[("miss", 1), ("stored", 1)]),
        ("warm", Some(&cache), "hit", "none", &[("hit", 1), ("none", 1)]),
    ];
    for (label, setting, lookup, store, modules) in cases {
        let (output, line) = xsh_with_receipt(&loader, &[], setting, &receipt_path);
        assert_same_run(label, &expected, &output);
        let policy = if setting.is_some() { "directory" } else { "off" };
        assert_eq!(line, receipt(policy, lookup, store, modules), "{label}");
    }
    let [(name, original)] = module_images(&cache).into_iter().collect::<Vec<_>>().try_into().expect("one module image");
    let mut damaged = original.bytes.clone();
    let middle = damaged.len() / 2;
    damaged[middle] ^= 0x40;
    std::fs::write(cache.join(&name), damaged).expect("damage module image");
    let (output, line) = xsh_with_receipt(&loader, &[], Some(&cache), &receipt_path);
    assert_same_run("damaged module", &expected, &output);
    assert_eq!(line, receipt("directory", "hit", "none", &[("rejected", 1), ("stored", 1)]));
    assert_eq!(module_images(&cache)[&name].bytes, original.bytes, "the rejected module image was not rebuilt");
}

#[test]
fn prepared_cache_receipt_changes_neither_the_run_nor_the_cache() {
    let fixture = Fixture::new();
    std::fs::write(fixture.root.path().join("recipe.xsh"), RECIPE).expect("write recipe module");
    let loader = recipe_loader(&fixture, "loader.xsh", "");
    let plain = fixture.cache("plain");
    let observed = fixture.cache("observed");
    let receipt_path = fixture.root.path().join("receipt.jsonl");
    for label in ["cold", "warm"] {
        let without = xsh(&loader, &[], Some(&plain));
        let (with, _) = xsh_with_receipt(&loader, &[], Some(&observed), &receipt_path);
        assert_same_run(label, &without, &with);
        let names = |cache: &Path| stored_entries(cache).into_iter().map(|(name, entry)| (name, entry.bytes)).collect::<BTreeMap<_, _>>();
        assert_eq!(names(&observed), names(&plain), "{label}: the receipt changed what the cache holds");
    }

    let inside = observed.join("receipt.jsonl");
    let before = stored_entries(&observed);
    let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
    let output = command.arg(&loader).env(CACHE_ENV, &observed).env(RECEIPT_ENV, &inside).stdin(Stdio::null()).output().expect("run xsh");
    assert_same_run("receipt inside the cache", &xsh(&loader, &[], None), &output);
    assert!(!inside.exists(), "a receipt was written inside the cache directory");
    assert_eq!(stored_entries(&observed), before);

    let unwritable = fixture.root.path().join("missing-directory/receipt.jsonl");
    let output = Command::new(cargo_env!("CARGO_BIN_EXE_xsh")).arg(&loader).env(CACHE_ENV, &observed).env(RECEIPT_ENV, &unwritable)
        .stdin(Stdio::null()).output().expect("run xsh");
    assert_same_run("unwritable receipt", &xsh(&loader, &[], None), &output);
}
