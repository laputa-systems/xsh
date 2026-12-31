//! Prepares the program that a native executable carries, and runs it there.
//!
//! This is a child of `runner` behind the `native-lex` feature, so a native program is prepared,
//! verified and run by the code that `xsh` itself runs.

use super::{
    Arc, CliLowering, OsString, PreparedImage, PreparedRun, RunOptions, ScriptOutput, SourceMap, evaluator_with_script_arguments,
    finish_run_attempt, read_error_output, script_command_name, text_bytes, try_prepare_program_observed_with_manifest,
};
pub use super::EntryManifestWitness;
pub use crate::project::{ProjectConfigDiscovery, ProjectConfigProbe, ProjectConfigProbeKind, ProjectConfigResolution};
use crate::runtime::eval::{ImageProof, ProofPolicy, source_digests};
use crate::runtime::eval::native_lex::{Native, Runtime, read};

/// A program as its native executable carries it.
pub struct Package {
    pub image: Vec<u8>,
    pub proof: Vec<u8>,
    pub proof_identity: Option<String>,
    pub sources: Vec<u8>,
    /// Every function of the image, each at its own index.
    pub functions: Vec<read::Function>,
}

/// The program that an executable carries, with the functions compiled from it.
#[derive(Debug)]
pub struct Embedded<I: 'static> {
    pub image: &'static [u8],
    pub image_digest: [u8; 32],
    pub proof: &'static [u8],
    pub proof_digest: [u8; 32],
    pub proof_identity: Option<&'static str>,
    pub sources: &'static [u8],
    pub constants: fn(&Runtime<'_>) -> Result<I, String>,
    pub natives: &'static [Native<I>],
}

/// The trusted proof is a build product of a clean, exact source revision.
fn embedded_proof_identity() -> Option<String> {
    crate::version::source_revision().map(|revision| format!("xsh-native-embedded-v1:{revision}"))
}

fn put(bytes: &mut Vec<u8>, text: &str) {
    bytes.extend_from_slice(&(text.len() as u64).to_le_bytes());
    bytes.extend_from_slice(text.as_bytes());
}

fn take<'a>(bytes: &mut &'a [u8]) -> Option<&'a str> {
    let (length, tail) = bytes.split_first_chunk()?;
    let (text, tail) = tail.split_at_checked(usize::try_from(u64::from_le_bytes(*length)).ok()?)?;
    *bytes = tail;
    std::str::from_utf8(text).ok()
}

/// The sources in the order that gives each of them the same identity again.
fn restore(mut bytes: &[u8]) -> Option<SourceMap> {
    let mut sources = SourceMap::new();
    while !bytes.is_empty() {
        let name = take(&mut bytes)?;
        sources.add_file(name, take(&mut bytes)?);
    }
    Some(sources)
}

/// Checks, lowers and verifies a script as a run would, with all of its commands.
/// The error is what the run would have printed.
pub fn package(script: &str) -> Result<Package, String> {
    package_for(script, embedded_proof_identity().as_deref())
}

/// Coverage only needs the checked functions, not a persisted startup proof.
pub fn functions_for_coverage(script: &str) -> Result<Vec<read::Function>, String> {
    package_for(script, None).map(|package| package.functions)
}

/// Research-only opt-in. Returns a normal native package and the static
/// resolution witness from that exact preparation, or refuses if it cannot
/// capture one. It does not establish transparent execution eligibility.
pub fn package_with_entry_manifest(script: &str) -> Result<(Package, EntryManifestWitness), String> {
    let mut witness = None;
    let package = package_for_with_manifest(script, embedded_proof_identity().as_deref(), Some(&mut witness))?;
    Ok((package, witness.ok_or_else(|| format!("{script}: no complete entry resolution witness\n"))?))
}

fn package_for(script: &str, identity: Option<&str>) -> Result<Package, String> {
    package_for_with_manifest(script, identity, None)
}

fn package_for_with_manifest(
    script: &str, identity: Option<&str>, mut manifest_capture: Option<&mut Option<EntryManifestWitness>>,
) -> Result<Package, String> {
    let options = RunOptions { script: script.into(), args: Vec::new(), coverage_trace_dir: None };
    let failed = |output: ScriptOutput| String::from_utf8_lossy(&output.stderr).into_owned();
    let prepared = match try_prepare_program_observed_with_manifest(
        &options, None, CliLowering::EveryEntry, || {}, manifest_capture.as_deref_mut(),
    ) {
        Ok(Ok(prepared)) => prepared,
        Ok(Err(attempt)) => return Err(failed(finish_run_attempt(&options, attempt))),
        Err(error) => return Err(failed(read_error_output(&options, error))),
    };
    let (image, functions) = prepared.evaluator.native_parts(&prepared.plan)?;
    let sources = prepared.evaluator.into_sources();
    if let Some(capture) = manifest_capture {
        let witness = capture.as_ref().ok_or_else(|| format!("{script}: no complete entry resolution witness\n"))?;
        if witness.source_digests != source_digests(&sources) {
            return Err(format!("{script}: the packaged sources differ from their resolution witness\n"));
        }
    }
    let mut bytes = Vec::new();
    for source in sources.files() {
        put(&mut bytes, source.name());
        put(&mut bytes, source.text());
    }
    let restored = restore(&bytes).ok_or_else(|| format!("{script}: the sources of the program cannot be restored\n"))?;
    let same = restored.files().iter().map(|file| file.id()).eq(sources.files().iter().map(|file| file.id()));
    if !same { return Err(format!("{script}: the sources of the program cannot be restored\n")); }
    let proof = match identity {
        Some(identity) => {
            let entry = restored.files().first().ok_or_else(|| format!("{script}: no source\n"))?.id();
            let digests = source_digests(&restored);
            let (_, outcome) = PreparedImage::load(
                &image, *blake3::hash(&image).as_bytes(), None, &Arc::new(restored), &digests, entry,
                ProofPolicy::Trust { executable: identity.as_bytes(), oracle: true },
            ).ok_or_else(|| format!("{script}: the packaged image does not verify\n"))?;
            let ImageProof::Derived(proof) = outcome else {
                return Err(format!("{script}: the packaged image did not derive a semantic proof\n"));
            };
            proof
        }
        None => Vec::new(),
    };
    Ok(Package { image, proof, proof_identity: identity.map(str::to_owned), sources: bytes, functions })
}

impl<I: Send + Sync> Embedded<I> {
    fn verify_image(
        &self, sources: &Arc<SourceMap>, identity: Option<&str>, force_full: bool, oracle: bool,
    ) -> Result<(PreparedImage, ImageProof), &'static str> {
        // A trusted packaged proof is an immutable compiler output, not a cache file.
        // The generated Rust binds its digest and revision independently of the proof.
        if self.proof_identity != identity || self.proof.is_empty() != identity.is_none() {
            return Err("its embedded proof revision does not verify");
        }
        if *blake3::hash(self.image).as_bytes() != self.image_digest {
            return Err("its image digest does not verify");
        }
        if *blake3::hash(self.proof).as_bytes() != self.proof_digest {
            return Err("its embedded proof digest does not verify");
        }
        let entry = sources.files().first().ok_or("no source")?.id();
        let digests = source_digests(sources);
        let trusted = identity.filter(|_| !force_full);
        let policy = match trusted {
            Some(identity) => ProofPolicy::Trust { executable: identity.as_bytes(), oracle },
            None => ProofPolicy::Full,
        };
        let (image, outcome) = PreparedImage::load(
            self.image, self.image_digest, trusted.map(|_| self.proof), sources, &digests, entry, policy,
        ).ok_or("its image does not verify")?;
        if trusted.is_some() && !matches!(outcome, ImageProof::Trusted) {
            return Err("its embedded proof does not verify");
        }
        Ok((image, outcome))
    }

    fn prepare(&self, options: &RunOptions, sources: SourceMap) -> Result<PreparedRun, ScriptOutput> {
        let refused = |reason: &str| ScriptOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(format!("{}: the program in this executable is damaged: {reason}\n", options.script)),
        };
        let source_id = sources.files().first().ok_or_else(|| refused("no source"))?.id();
        let sources = Arc::new(sources);
        let identity = embedded_proof_identity();
        let force_full = std::env::var_os(crate::prepared_cache::PREPARED_CACHE_VERIFY_ENV).is_some_and(|value| !value.is_empty());
        let oracle = std::env::var_os(crate::prepared_cache::PREPARED_CACHE_ORACLE_ENV).is_some_and(|value| value == "1");
        let (image, _) = self.verify_image(&sources, identity.as_deref(), force_full, oracle).map_err(refused)?;
        let mut evaluator = evaluator_with_script_arguments(
            &options.args, image.byte_arguments(), sources, script_command_name(&options.script),
        )?
        .with_script_operand(&options.script)
        .without_harness_control_env()
        .with_shared_stdio();
        let plan = evaluator.install_prepared_image(image).ok_or_else(|| refused("its image does not install"))?;
        evaluator.install_native(self.natives, self.constants).map_err(|reason| refused(&reason))?;
        Ok(PreparedRun { evaluator, plan, source_id, module_roots: Vec::new(), coverage_trace_dir: None, route_witness: None })
    }

    /// Runs the program as this process's program.
    pub fn run(&self, args: Vec<OsString>) -> ScriptOutput {
        let Some(sources) = restore(self.sources) else {
            return ScriptOutput { status: 2, stdout: Vec::new(), stderr: text_bytes("the sources in this executable are damaged\n") };
        };
        let script = sources.files().first().map_or_else(String::new, |source| source.name().to_owned());
        let options = RunOptions { script, args, coverage_trace_dir: None };
        // Report the embedded image's verification phases in the prepared-cache receipt format
        // when the caller asked for a receipt (`xsht profile --hybrid` merges them into its report).
        crate::prepared_cache::receipt::begin_entry_recording();
        let mut output = match self.prepare(&options, sources) {
            Ok(prepared) => {
                let profiling = crate::runtime::eval::native_profile::begin();
                let output = finish_run_attempt(&options, prepared.run());
                if profiling {
                    crate::runtime::eval::native_profile::finish();
                }
                output
            }
            Err(output) => output,
        };
        crate::prepared_cache::receipt::write_if_requested();
        if std::env::var_os("XSH_NATIVE_BOUNDARY_STATS").is_some_and(|value| value != "0") {
            let (calls, ns) = crate::runtime::eval::native_lex::native_boundary_stats();
            let (interpreted_calls, interpreted_ns) = crate::runtime::eval::native_lex::interpreted_boundary_stats();
            let mut stderr = std::mem::take(&mut output.stderr);
            stderr.extend_from_slice(format!(
                "xsh-native-boundary calls={calls} ns={ns} interpreted_calls={interpreted_calls} interpreted_ns={interpreted_ns}\n"
            ).as_bytes());
            output.stderr = stderr;
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REVISION: &str = "xsh-native-embedded-v1:0123456789abcdef0123456789abcdef01234567";
    const FOREIGN: &str = "xsh-native-embedded-v1:fedcba9876543210fedcba9876543210fedcba98";

    fn empty_constants(_: &Runtime<'_>) -> Result<(), String> { Ok(()) }

    fn fixture(identity: Option<&str>) -> Package {
        let directory = tempfile::tempdir().expect("tempdir");
        let script = directory.path().join("probe.xsh");
        std::fs::write(&script, "print \"ok\"\n").expect("write script");
        package_for(script.to_str().expect("utf8 path"), identity).expect("package")
    }

    fn embedded(package: &Package, proof: Vec<u8>, identity: Option<&'static str>) -> Embedded<()> {
        Embedded {
            image: Box::leak(package.image.clone().into_boxed_slice()),
            image_digest: *blake3::hash(&package.image).as_bytes(),
            proof_digest: *blake3::hash(&proof).as_bytes(),
            proof: Box::leak(proof.into_boxed_slice()),
            proof_identity: identity,
            sources: Box::leak(package.sources.clone().into_boxed_slice()),
            constants: empty_constants,
            natives: &[],
        }
    }

    fn closure_fixture() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let directory = tempfile::tempdir().expect("tempdir");
        let root = directory.path().canonicalize().expect("canonical root");
        let script = root.join("entry.xsh");
        let helper = root.join("capture_helper.xsh");
        std::fs::write(&script, "use capture_helper\nlet value = capture_helper.label(\"ok\")\nprint ${value}\n").expect("write script");
        std::fs::write(&helper, "##! Capture helper fixture.\n## Append a label suffix.\nexport pure label(value: Str) -> Str { return value + \"!\" }\n").expect("write helper");
        (directory, script, helper)
    }

    #[test]
    fn package_capture_preserves_native_package_and_replays_exact_sources() {
        let (_directory, script, helper) = closure_fixture();
        let plain = package_for(script.to_str().expect("path"), Some(REVISION)).expect("plain package");
        let mut witness = None;
        let captured = package_for_with_manifest(script.to_str().expect("path"), Some(REVISION), Some(&mut witness))
            .expect("captured package");
        let witness = witness.expect("entry witness");
        assert_eq!(captured.image, plain.image);
        assert_eq!(captured.proof, plain.proof);
        assert_eq!(captured.sources, plain.sources);
        assert_eq!(format!("{:?}", captured.functions), format!("{:?}", plain.functions));
        assert_eq!(witness.schema, 1);
        assert_eq!(witness.operand, script);
        assert_eq!(witness.canonical, script);
        assert_eq!(witness.importer, script);
        assert_eq!(witness.source_digests, source_digests(&restore(&captured.sources).expect("restore")));
        let entry = || crate::loader::entry_source_from_path(&script, std::fs::read(&script).expect("read entry")).sources;
        let replay = || crate::prepared_cache::replay_manifest(entry(), &witness.manifest, crate::loader::EntryScope::Complete);
        let (sources, scope) = replay().expect("replay");
        assert!(matches!(scope, crate::loader::EntryScope::Complete));
        assert_eq!(witness.source_digests, source_digests(&sources));
        std::fs::write(&helper, "##! Capture helper fixture.\n## Append a label suffix.\nexport pure label(value: Str) -> Str { return value + \"?\" }\n").expect("edit helper");
        let (sources, _) = replay().expect("replay changed bytes");
        assert_ne!(witness.source_digests, source_digests(&sources));
        std::fs::remove_file(&helper).expect("remove helper");
        assert!(replay().is_none());
    }

    #[test]
    fn captured_manifest_uses_loaded_bytes_not_a_second_load() {
        let (_directory, script, helper) = closure_fixture();
        let options = RunOptions { script: script.to_str().expect("path").into(), args: Vec::new(), coverage_trace_dir: None };
        let mut witness = None;
        let prepared = try_prepare_program_observed_with_manifest(
            &options, None, CliLowering::EveryEntry,
            || std::fs::write(&helper, "##! Capture helper fixture.\n## Append a label suffix.\nexport pure label(value: Str) -> Str { return value + \"changed\" }\n").expect("edit after load"),
            Some(&mut witness),
        ).expect("read entry").unwrap_or_else(|attempt| {
            let output = finish_run_attempt(&options, attempt);
            panic!("prepare entry: {}", String::from_utf8_lossy(&output.stderr));
        });
        let sources = prepared.evaluator.into_sources();
        let witness = witness.expect("entry witness");
        assert_eq!(witness.source_digests, source_digests(&sources));
        let entry = crate::loader::entry_source_from_path(&script, std::fs::read(&script).expect("read entry"));
        let (replayed, _) = crate::prepared_cache::replay_manifest(
            entry.sources, &witness.manifest, crate::loader::EntryScope::Complete,
        ).expect("replay changed bytes");
        assert_ne!(witness.source_digests, source_digests(&replayed));
    }

    #[test]
    fn captured_shadow_absence_rejects_a_new_earlier_candidate() {
        let (_directory, script, helper) = closure_fixture();
        let root = script.parent().expect("root");
        let lib = root.join("lib");
        std::fs::create_dir(&lib).expect("create lib");
        let winner = lib.join("capture_helper.xsh");
        std::fs::rename(&helper, &winner).expect("move helper to project root");
        std::fs::write(root.join(crate::project::PROJECT_CONFIG_FILE_NAME), "module_path = lib\n").expect("config");
        let mut witness = None;
        package_for_with_manifest(script.to_str().expect("path"), None, Some(&mut witness)).expect("package");
        let witness = witness.expect("entry witness");
        let entry = || crate::loader::entry_source_from_path(&script, std::fs::read(&script).expect("read entry")).sources;
        let replay = || crate::prepared_cache::replay_manifest(entry(), &witness.manifest, crate::loader::EntryScope::Complete);
        let (sources, _) = replay().expect("original search path");
        assert_eq!(witness.source_digests, source_digests(&sources));
        // Even identical bytes at a previously absent earlier path invalidate
        // resolution; source digests alone cannot establish this.
        std::fs::copy(&winner, &helper).expect("create shadow");
        assert!(replay().is_none());
    }

    #[test]
    fn captured_stdlib_copy_must_remain_equal_to_the_embedded_library() {
        let directory = tempfile::tempdir().expect("tempdir");
        let root = directory.path().canonicalize().expect("root");
        let script = root.join("entry.xsh");
        let copies = root.join("stdlib");
        std::fs::create_dir(&copies).expect("create stdlib copies");
        let copy = copies.join("fuzzy.xsh");
        let library = crate::stdlib::library_by_key("<xsh-library:fuzzy>").expect("embedded fuzzy");
        std::fs::write(&copy, library.source.as_bytes()).expect("copy embedded library");
        std::fs::write(&script, "use stdlib.fuzzy\nprint \"ok\"\n").expect("write entry");
        let mut witness = None;
        package_for_with_manifest(script.to_str().expect("path"), None, Some(&mut witness)).expect("package");
        let witness = witness.expect("entry witness");
        let entry = || crate::loader::entry_source_from_path(&script, std::fs::read(&script).expect("read entry")).sources;
        let replay = || crate::prepared_cache::replay_manifest(entry(), &witness.manifest, crate::loader::EntryScope::Complete);
        let (sources, _) = replay().expect("matching library copy");
        assert_eq!(witness.source_digests, source_digests(&sources));
        std::fs::write(&copy, format!("{}\n# changed copy\n", library.source)).expect("edit copy");
        assert!(replay().is_none());
        std::fs::remove_file(&copy).expect("remove copy");
        assert!(replay().is_none());
    }

    #[test]
    fn unavailable_entry_and_help_projection_do_not_capture_a_manifest() {
        let directory = tempfile::tempdir().expect("tempdir");
        let root = directory.path().canonicalize().expect("root");
        // A missing path and a directory are non-executable inputs. Do not
        // test a FIFO by opening it; the normal source reader can block.
        for path in [root.join("missing.xsh"), root.clone()] {
            let mut witness = None;
            assert!(package_for_with_manifest(path.to_str().expect("path"), None, Some(&mut witness)).is_err());
            assert!(witness.is_none());
        }
        let script = root.join("entry.xsh");
        std::fs::write(&script, "print \"ok\"\n").expect("entry");
        let options = RunOptions {
            script: script.to_str().expect("path").into(),
            args: vec![OsString::from("--help")],
            coverage_trace_dir: None,
        };
        let mut witness = None;
        // Even if ordinary preparation falls back to the whole entry, this
        // research request started as a help projection and must not capture.
        let prepared = try_prepare_program_observed_with_manifest(
            &options, None, CliLowering::EveryEntry, || {}, Some(&mut witness),
        ).expect("read entry");
        assert!(prepared.is_ok(), "ordinary help preparation must succeed");
        assert!(witness.is_none());
    }

    #[test]
    fn captured_project_discovery_precedes_parsed_entry_callback() {
        let (_directory, script, helper) = closure_fixture();
        let root = script.parent().expect("root");
        let bin = root.join("bin");
        std::fs::create_dir(&bin).expect("bin");
        let nested = bin.join("entry.xsh");
        std::fs::rename(&script, &nested).expect("move entry");
        std::fs::rename(&helper, bin.join("capture_helper.xsh")).expect("move helper");
        let outer = root.join(crate::project::PROJECT_CONFIG_FILE_NAME);
        let inner = bin.join(crate::project::PROJECT_CONFIG_FILE_NAME);
        std::fs::write(&outer, "module_path = old\n").expect("outer config");
        let options = RunOptions { script: nested.to_str().expect("path").into(), args: Vec::new(), coverage_trace_dir: None };
        let mut witness = None;
        let prepared = try_prepare_program_observed_with_manifest(
            &options, None, CliLowering::EveryEntry,
            || std::fs::write(&inner, "module_path = new\n").expect("nearer config after loading"),
            Some(&mut witness),
        ).expect("read entry").unwrap_or_else(|attempt| {
            let output = finish_run_attempt(&options, attempt);
            panic!("prepare entry: {}", String::from_utf8_lossy(&output.stderr));
        });
        let witness = witness.expect("entry witness");
        assert_eq!(witness.source_digests, source_digests(&prepared.evaluator.into_sources()));
        assert_eq!(witness.module_roots, vec![root.join("old")]);
        assert_eq!(witness.project_config.selected, Some(root.to_owned()));
        assert_eq!(witness.project_config.resolution, Some(ProjectConfigResolution::SelectedReturnedRoots));
        assert_eq!(witness.project_config.probes, vec![
            ProjectConfigProbe { path: inner, followed: ProjectConfigProbeKind::NotFound, no_follow_after_not_found: Some(ProjectConfigProbeKind::NotFound) },
            ProjectConfigProbe { path: outer, followed: ProjectConfigProbeKind::RegularFile, no_follow_after_not_found: None },
        ]);
        assert_eq!(crate::project::project_module_roots(&nested), Ok(vec![bin.join("new")]));
    }

    #[test]
    fn capture_records_project_roots_and_literal_alias_without_admitting_them() {
        let (_directory, script, _helper) = closure_fixture();
        let root = script.parent().expect("root");
        std::fs::create_dir(root.join("lib")).expect("make lib");
        std::fs::write(root.join(crate::project::PROJECT_CONFIG_FILE_NAME), "module_path = lib\n").expect("config");
        let alias = root.join("alias.xsh");
        std::os::unix::fs::symlink(&script, &alias).expect("alias");
        let mut witness = None;
        package_for_with_manifest(alias.to_str().expect("path"), None, Some(&mut witness)).expect("package");
        let witness = witness.expect("entry witness");
        assert_eq!(witness.operand, alias);
        assert_eq!(witness.canonical, script);
        assert_eq!(witness.importer, script);
        assert_eq!(witness.module_roots, vec![root.join("lib")]);
    }

    #[test]
    fn embedded_proof_routes_are_revision_bound_and_fail_closed() {
        let package = fixture(Some(REVISION));
        let valid = embedded(&package, package.proof.clone(), Some(REVISION));
        let sources = Arc::new(restore(valid.sources).expect("restore"));
        for (full, oracle, expected) in [
            (false, false, ImageProof::Trusted),
            (false, true, ImageProof::Trusted),
            (true, false, ImageProof::Absent),
        ] {
            assert_eq!(valid.verify_image(&sources, Some(REVISION), full, oracle).ok().map(|(_, proof)| proof), Some(expected));
        }
        assert!(valid.verify_image(&sources, Some(FOREIGN), false, false).is_err());
        assert!(valid.verify_image(&sources, Some(FOREIGN), true, false).is_err());

        let mut corrupted = valid.proof.to_vec();
        let last = corrupted.len() - 1;
        corrupted[last] ^= 1;
        let bad_digest = Embedded { proof: Box::leak(corrupted.into_boxed_slice()), ..valid };
        assert_eq!(bad_digest.verify_image(&sources, Some(REVISION), false, false).err(), Some("its embedded proof digest does not verify"));

        // A malformed persisted proof or a proof of a different revision is
        // refused even when its own digest is correct.
        let malformed = embedded(&package, b"not a proof".to_vec(), Some(REVISION));
        assert!(malformed.verify_image(&sources, Some(REVISION), false, false).is_err());
        let entry = sources.files().first().expect("source").id();
        let digests = source_digests(&sources);
        let (_, outcome) = PreparedImage::load(
            &package.image, *blake3::hash(&package.image).as_bytes(), None, &sources, &digests, entry,
            ProofPolicy::Trust { executable: FOREIGN.as_bytes(), oracle: true },
        ).expect("derive foreign proof");
        let ImageProof::Derived(foreign_proof) = outcome else { panic!("missing foreign proof") };
        let foreign = embedded(&package, foreign_proof, Some(REVISION));
        assert!(foreign.verify_image(&sources, Some(REVISION), false, false).is_err());

        let mut image = package.image.clone();
        let mid = image.len() / 2;
        image[mid] ^= 1;
        let damaged = Embedded {
            image: Box::leak(image.into_boxed_slice()),
            ..embedded(&package, package.proof.clone(), Some(REVISION))
        };
        assert!(damaged.verify_image(&sources, Some(REVISION), false, false).is_err());
    }

    #[test]
    fn unrevisioned_package_keeps_full_verification() {
        let package = fixture(None);
        assert!(package.proof.is_empty());
        let local = embedded(&package, package.proof.clone(), None);
        let sources = Arc::new(restore(local.sources).expect("restore"));
        assert_eq!(local.verify_image(&sources, None, false, false).ok().map(|(_, proof)| proof), Some(ImageProof::Absent));
        assert!(local.verify_image(&sources, Some(REVISION), false, false).is_err());
    }
}

#[cfg(test)]
mod static_reuse_characterization_tests {
    use super::*;

    fn prepared(source: &str, with_config: bool, helper: Option<&str>) -> (tempfile::TempDir, std::path::PathBuf, Package, PreparedImage) {
        let directory = tempfile::tempdir().expect("tempdir");
        let root = directory.path().canonicalize().expect("root");
        let script = root.join("screen.xsh");
        std::fs::write(&script, source).expect("entry");
        if with_config {
            std::fs::write(root.join(crate::project::PROJECT_CONFIG_FILE_NAME), "module_path = .\n").expect("config");
        }
        if let Some(helper) = helper {
            std::fs::write(root.join("helper.xsh"), helper).expect("helper source");
        }
        let package = package_for(script.to_str().expect("path"), None).expect("ordinary checked package");
        let sources = Arc::new(restore(&package.sources).expect("restore"));
        let digests = source_digests(&sources);
        let entry = sources.files().first().expect("entry source").id();
        let (image, _) = PreparedImage::load(
            &package.image, *blake3::hash(&package.image).as_bytes(), None, &sources, &digests, entry, ProofPolicy::Full,
        ).expect("full verification of ordinary package");
        (directory, script, package, image)
    }

    #[test]
    fn literal_screen_does_not_change_ordinary_package_or_execution() {
        // A parenthesized string is a typed expression, not a command word.
        let (_directory, script, package, image) = prepared("print (\"ok\")\n", false, None);
        let report = image.characterize_static_reuse();
        assert!(report.refusals.is_empty(), "{report:?}");
        assert!(report.runtime_operations.is_empty());
        assert_eq!(report.retained_functions, 0);
        assert_eq!(report.instruction_tags.get("ExprStr"), Some(&1), "{report:?}");
        assert_eq!(report.instruction_tags.get("StmtPrint"), Some(&1), "{report:?}");
        assert!(!report.driver_tags.is_empty());
        let again = package_for(script.to_str().expect("path"), None).expect("same ordinary package");
        assert_eq!(again.image, package.image);
        assert_eq!(again.proof, package.proof);
        assert_eq!(again.sources, package.sources);
        assert_eq!(format!("{:?}", again.functions), format!("{:?}", package.functions));
        let output = super::super::run_script(RunOptions {
            script: script.to_str().expect("path").into(), args: Vec::new(), coverage_trace_dir: None,
        });
        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"ok\n");
        assert!(output.stderr.is_empty());

        // Command words lower through the format-string instruction, even
        // when the word has no interpolation. Neither form is admitted.
        for source in ["print \"ok\"\n", "print \"ok${1}\"\n"] {
            let (_directory, _script, _package, image) = prepared(source, false, None);
            let report = image.characterize_static_reuse();
            assert_eq!(report.instruction_tags.get("ExprFmtString"), Some(&1), "{source}: {report:?}");
            assert!(report.refusals.contains("unsupported-instruction"), "{source}: {report:?}");
        }
    }

    #[test]
    fn screen_reports_source_loading_and_runtime_identity_without_running_them() {
        for (source, op, reason) in [
            ("let _ = module.load(p\"not-opened.xsh\")?\nprint \"ok\"\n", "ModuleLoad", "runtime-source-loading"),
            ("let _ = applet.current_exe()?\nprint \"ok\"\n", "AppletCurrentExe", "runtime-identity"),
            ("let _ = process.script_path()?\nprint \"ok\"\n", "ProcessScriptPath", "runtime-identity"),
        ] {
            let (_directory, _script, _package, image) = prepared(source, false, None);
            let report = image.characterize_static_reuse();
            assert!(report.runtime_operations.contains(op), "{source}: {report:?}");
            assert!(report.refusals.contains(reason), "{source}: {report:?}");
            assert!(report.refusals.contains("runtime-operation"), "{source}: {report:?}");
        }
    }

    #[test]
    fn screen_refuses_retained_uninvoked_and_nested_callable_routes() {
        for source in [
            "pure hidden(value: Int) -> Int { value }\nprint \"ok\"\n",
            "proc hidden() -> Result[Unit] {\n  let _ = process.script_path()?\n  Ok(())\n}\nprint \"ok\"\n",
            "pure helper(value: Int) -> Int { value + 1 }\nprint helper(1)\n",
        ] {
            let (_directory, _script, _package, image) = prepared(source, false, None);
            let report = image.characterize_static_reuse();
            assert!(report.retained_functions > 0, "{source}: {report:?}");
            assert!(report.refusals.contains("function-inventory"), "{source}: {report:?}");
            if source.contains("process.script_path") {
                assert!(report.runtime_operations.contains("ProcessScriptPath"), "{source}: {report:?}");
                assert!(report.refusals.contains("runtime-identity"), "{source}: {report:?}");
            }
        }
    }

    #[test]
    fn screen_refuses_prepared_module_driver_and_byte_main_dispatch() {
        let (_directory, _script, _package, image) = prepared(
            "use helper\nprint helper.label(\"ok\")\n", false,
            Some("##! Characterization helper fixture.\n## Return the label unchanged.\nexport pure label(value: Str) -> Str { value }\n"),
        );
        let report = image.characterize_static_reuse();
        assert!(report.refusals.contains("module-driver"), "{report:?}");
        let (_directory, _script, _package, image) = prepared(
            "proc main(...argv: List[Bytes]) { print argv.len() }\n", false, None,
        );
        let report = image.characterize_static_reuse();
        assert!(report.refusals.contains("argument-or-main-dispatch"), "{report:?}");
    }

    #[test]
    fn static_screen_is_independent_of_project_config_eligibility() {
        let (_directory, script, _package, image) = prepared("print (\"ok\")\n", true, None);
        let report = image.characterize_static_reuse();
        assert_eq!(crate::project::nearest_project_config_dir(&script), script.parent().map(|root| root.to_owned()));
        // The literal structural screen can pass while a project config is
        // present. A future admission decision must separately refuse or
        // completely observe that configuration; this report cannot admit it.
        assert!(report.refusals.is_empty(), "{report:?}");
        assert_eq!(report.instruction_tags.get("ExprStr"), Some(&1), "{report:?}");
        assert_eq!(report.instruction_tags.get("StmtPrint"), Some(&1), "{report:?}");
    }
}
