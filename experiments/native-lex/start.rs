//! Prepares the program that a native executable carries, and runs it there.
//!
//! This is a child of `runner` behind the `native-lex` feature, so a native program is prepared,
//! verified and run by the code that `xsh` itself runs.

use super::{
    Arc, CliLowering, OsString, PreparedImage, PreparedRun, RunOptions, ScriptOutput, SourceMap, evaluator_with_script_arguments,
    finish_run_attempt, read_error_output, script_command_name, text_bytes, try_prepare_program_observed_with_manifest,
};
pub use super::EntryManifestWitness;
pub use crate::loader::{ImportAbsenceKind, ImportAbsenceObservation, ImportAbsenceRoute};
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

/// Non-authorizing evidence from the same preparation as the returned package.
/// The sidecar is an in-memory JSON observation, not an enrollment record.
/// It asserts neither runtime eligibility nor kit/build/executable authority.
/// The ordinary package path and package member bytes are unchanged.
pub fn package_with_entry_observation(script: &str) -> Result<(Package, Vec<u8>), String> {
    let (package, witness) = package_with_entry_manifest(script)?;
    let observation = encode_entry_observation(&package, &witness)?;
    Ok((package, observation))
}

#[derive(Debug, deser::Serialize)]
#[cfg_attr(test, derive(deser::Deserialize))]
struct EntryObservationSource {
    name: String,
    blake3: String,
}

#[derive(Debug, deser::Serialize)]
#[cfg_attr(test, derive(deser::Deserialize))]
struct EntryObservation {
    format: String,
    authority: String,
    kit_identity: String,
    runtime_eligibility: String,
    observed_proof_identity: String,
    operand: String,
    canonical: String,
    importer: String,
    cwd: String,
    module_search: String,
    project_config_observation: String,
    project_config_probes: Vec<String>,
    manifest_hex: String,
    manifest_sha256: String,
    sources_sha256: String,
    image_sha256: String,
    proof_sha256: String,
    source_digests: Vec<EntryObservationSource>,
}

fn observation_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes { let _ = write!(output, "{byte:02x}"); }
    output
}

fn observation_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    observation_hex(&Sha256::digest(bytes))
}

fn observation_path(path: &std::path::Path) -> Result<String, String> {
    path.to_str().filter(|text| !text.is_empty() && text.len() <= 4096).map(str::to_owned)
        .ok_or_else(|| "entry observation has an unsupported path".into())
}

fn encode_entry_observation(package: &Package, witness: &EntryManifestWitness) -> Result<Vec<u8>, String> {
    let refused = |reason: &str| format!("entry observation refused: {reason}");
    if witness.schema != 1 || !crate::prepared_cache::entry_observation_absolute_spelling(&witness.operand)
        || witness.operand.as_os_str() != witness.canonical.as_os_str()
        || witness.operand.as_os_str() != witness.importer.as_os_str()
        || !crate::prepared_cache::entry_observation_absolute_spelling(&witness.cwd)
        || witness.module_search.is_some() || !witness.module_roots.is_empty()
    {
        return Err(refused("entry or preparation context outside initial observation scope"));
    }
    let config = &witness.project_config;
    let parent = witness.operand.parent().ok_or_else(|| refused("entry has no parent"))?;
    // Reconstruct only the expected ancestor spellings, not file metadata.
    let paths: Vec<_> = parent.ancestors().map(|path| path.join(crate::project::PROJECT_CONFIG_FILE_NAME)).collect();
    if !config.probes.iter().map(|probe| probe.path.as_os_str()).eq(paths.iter().map(|path| path.as_os_str()))
        || config.cwd.is_some() || config.cwd_error.is_some() || config.selected.is_some()
        || !config.reached_filesystem_root || config.resolution != Some(ProjectConfigResolution::NoSelectedConfig)
        || config.probes.is_empty() || config.probes.len() > 256
        || config.probes.iter().any(|probe| !probe.path.is_absolute()
            || probe.followed != ProjectConfigProbeKind::NotFound
            || probe.no_follow_after_not_found != Some(ProjectConfigProbeKind::NotFound))
    {
        return Err(refused("project-config observation outside initial scope"));
    }
    // entry_manifest emits one f/s/l row for each retained non-entry
    // source, in source order. The stricter export rejects every other row.
    if witness.source_digests.is_empty() || witness.source_digests.len() > 4096 {
        return Err(refused("source digest inventory outside observation bounds"));
    }
    if witness.manifest.len() > (1 << 20)
        || !crate::prepared_cache::entry_manifest_observation_supported(&witness.manifest, witness.source_digests.len() - 1)
    {
        return Err(refused("incomplete or unqualified import-resolution rows"));
    }
    let identity = package.proof_identity.as_deref().ok_or_else(|| refused("unrevisioned package"))?;
    if package.proof.is_empty() || !identity.strip_prefix("xsh-native-embedded-v1:").is_some_and(|revision|
        revision.len() == 40 && revision.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')))
    {
        return Err(refused("no exact observed revision proof identity"));
    }
    let mut names = std::collections::BTreeSet::new();
    if witness.source_digests.iter().any(|(name, _)| name.is_empty() || name.len() > 4096 || !names.insert(name)) {
        return Err(refused("invalid or repeated source digest name"));
    }
    // Restore only the already loaded package bytes, never read the source
    // paths again. The sidecar and exact original package share the load.
    let restored = restore(&package.sources).ok_or_else(|| refused("invalid source bundle"))?;
    if witness.source_digests != source_digests(&restored) {
        return Err(refused("package and witness source digests differ"));
    }
    let record = EntryObservation {
        format: "xsh-native-entry-observation/1".into(),
        authority: "none".into(),
        kit_identity: "not-checked".into(),
        runtime_eligibility: "not-checked".into(),
        observed_proof_identity: identity.to_owned(),
        operand: observation_path(&witness.operand)?,
        canonical: observation_path(&witness.canonical)?,
        importer: observation_path(&witness.importer)?,
        cwd: observation_path(&witness.cwd)?,
        module_search: "observed-absent".into(),
        project_config_observation: "no-selected-config; observed dual not-found; not atomic".into(),
        project_config_probes: config.probes.iter().map(|probe| observation_path(&probe.path)).collect::<Result<_, _>>()?,
        manifest_hex: observation_hex(&witness.manifest),
        manifest_sha256: observation_sha256(&witness.manifest),
        sources_sha256: observation_sha256(&package.sources),
        image_sha256: observation_sha256(&package.image),
        proof_sha256: observation_sha256(&package.proof),
        source_digests: witness.source_digests.iter().map(|(name, digest)| EntryObservationSource {
            name: name.clone(), blake3: observation_hex(digest),
        }).collect(),
    };
    deser_json::to_string(&record).map(String::into_bytes).map_err(|error| error.to_string())
}

/// Historical observation for the fixed Stuff path-filter utility only. The
/// expected digests must be obtained independently from the intended checkout,
/// not from an earlier sidecar. They are consistency checks, not authority.
/// This API never enrolls, selects, or executes an artifact.
pub fn package_with_stuff_path_filter_observation(
    project_root: &std::path::Path, expected_cwd: &std::path::Path,
    expected_config_blake3: [u8; 32], expected_source_blake3: [u8; 32],
) -> Result<(Package, Vec<u8>), String> {
    let script = project_root.join("xsh/ci/path_filter.xsh");
    let (package, witness) = package_with_entry_manifest(&observation_path(&script)?)?;
    let observation = encode_stuff_path_filter_observation(
        &package, &witness, project_root, expected_cwd, expected_config_blake3, expected_source_blake3,
    )?;
    Ok((package, observation))
}

#[derive(Debug, deser::Serialize)]
#[cfg_attr(test, derive(deser::Deserialize))]
struct StuffPathFilterObservation {
    format: String,
    authority: String,
    kit_identity: String,
    runtime_eligibility: String,
    observed_proof_identity: String,
    operand: String,
    canonical: String,
    importer: String,
    cwd: String,
    project_root: String,
    module_search: String,
    module_roots: Vec<String>,
    project_config_observation: String,
    project_config_probes: Vec<String>,
    selected_config: String,
    selected_config_blake3: String,
    selected_config_bytes: u64,
    selected_config_device: u64,
    selected_config_inode: u64,
    selected_config_mode: u32,
    selected_config_mtime: i64,
    selected_config_mtime_nsec: i64,
    selected_config_ctime: i64,
    selected_config_ctime_nsec: i64,
    manifest_hex: String,
    manifest_sha256: String,
    sources_sha256: String,
    image_sha256: String,
    proof_sha256: String,
    source_digests: Vec<EntryObservationSource>,
}

fn encode_stuff_path_filter_observation(
    package: &Package, witness: &EntryManifestWitness,
    project_root: &std::path::Path, expected_cwd: &std::path::Path,
    expected_config_blake3: [u8; 32], expected_source_blake3: [u8; 32],
) -> Result<Vec<u8>, String> {
    let refused = |reason: &str| format!("stuff path-filter observation refused: {reason}");
    let script = project_root.join("xsh/ci/path_filter.xsh");
    let expected_root = project_root.join("xsh");
    if witness.schema != 1
        || !crate::prepared_cache::entry_observation_absolute_spelling(project_root)
        || !crate::prepared_cache::entry_observation_absolute_spelling(expected_cwd)
        || witness.cwd.as_os_str() != expected_cwd.as_os_str()
        || witness.operand.as_os_str() != script.as_os_str()
        || witness.canonical.as_os_str() != script.as_os_str()
        || witness.importer.as_os_str() != script.as_os_str()
        || witness.module_search.is_some()
        || !witness.module_roots.iter().map(|root| root.as_os_str()).eq([expected_root.as_os_str()])
    {
        return Err(refused("entry or preparation context outside fixed scope"));
    }
    let config = &witness.project_config;
    let selected = config.selected_config_observation(&script, &witness.module_roots)
        .ok_or_else(|| refused("missing qualified same-load selected-config observation"))?;
    if config.selected.as_deref().map(|path| path.as_os_str()) != Some(project_root.as_os_str())
        || !selected.module_roots.iter().map(|root| root.as_os_str()).eq([expected_root.as_os_str()])
        || config.probes.len() != 3 || config.reached_filesystem_root
        || selected.path.as_os_str() != project_root.join(crate::project::PROJECT_CONFIG_FILE_NAME).as_os_str()
        || selected.blake3 != expected_config_blake3
    {
        return Err(refused("selected config differs from fixed checkout"));
    }
    // Complete scope, no module/alias/missing rows, no retained imports.
    if witness.source_digests.len() != 1 || !witness.absence_observations.is_empty()
        || witness.manifest.len() != 33
        || !crate::prepared_cache::entry_manifest_observation_supported(&witness.manifest, 0)
    {
        return Err(refused("source closure outside fixed scope"));
    }
    let identity = package.proof_identity.as_deref().ok_or_else(|| refused("unrevisioned package"))?;
    if package.proof.is_empty() || !identity.strip_prefix("xsh-native-embedded-v1:").is_some_and(|revision|
        revision.len() == 40 && revision.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')))
    {
        return Err(refused("no exact observed revision proof identity"));
    }
    // Interpret only already loaded package bytes; no second source/config scan.
    let restored = restore(&package.sources).ok_or_else(|| refused("invalid source bundle"))?;
    let source = restored.files().first().ok_or_else(|| refused("missing packaged source"))?;
    if restored.files().len() != 1
        || source.name() != observation_path(&script)?
        || *blake3::hash(source.text().as_bytes()).as_bytes() != expected_source_blake3
        || witness.source_digests != source_digests(&restored)
    {
        return Err(refused("package and expected source closure differ"));
    }
    let record = StuffPathFilterObservation {
        format: "xsh-native-stuff-path-filter-observation/1".into(),
        authority: "none".into(),
        kit_identity: "not-checked".into(),
        runtime_eligibility: "not-checked".into(),
        observed_proof_identity: identity.to_owned(),
        operand: observation_path(&witness.operand)?,
        canonical: observation_path(&witness.canonical)?,
        importer: observation_path(&witness.importer)?,
        cwd: observation_path(&witness.cwd)?,
        project_root: observation_path(project_root)?,
        module_search: "observed-absent".into(),
        module_roots: witness.module_roots.iter().map(|path| observation_path(path)).collect::<Result<_, _>>()?,
        project_config_observation: "selected same-read; two observed dual not-found; non-atomic historical evidence".into(),
        project_config_probes: config.probes.iter().map(|probe| observation_path(&probe.path)).collect::<Result<_, _>>()?,
        selected_config: observation_path(&selected.path)?,
        selected_config_blake3: observation_hex(&selected.blake3),
        selected_config_bytes: selected.stamp.bytes,
        selected_config_device: selected.stamp.device,
        selected_config_inode: selected.stamp.inode,
        selected_config_mode: selected.stamp.mode,
        selected_config_mtime: selected.stamp.mtime,
        selected_config_mtime_nsec: selected.stamp.mtime_nsec,
        selected_config_ctime: selected.stamp.ctime,
        selected_config_ctime_nsec: selected.stamp.ctime_nsec,
        manifest_hex: observation_hex(&witness.manifest),
        manifest_sha256: observation_sha256(&witness.manifest),
        sources_sha256: observation_sha256(&package.sources),
        image_sha256: observation_sha256(&package.image),
        proof_sha256: observation_sha256(&package.proof),
        source_digests: witness.source_digests.iter().map(|(name, digest)| EntryObservationSource {
            name: name.clone(), blake3: observation_hex(digest),
        }).collect(),
    };
    deser_json::to_string(&record).map(String::into_bytes).map_err(|error| error.to_string())
}

/// Diagnostic-only same-load observation. A successful result carries the
/// ordinary package and a separate versioned nested checker receipt.
pub fn package_with_checker_phases(script: &str) -> Result<(Package, CheckerPhaseObservation), String> {
    package_for_with_checker_phases(script, embedded_proof_identity().as_deref())
}

/// Diagnostic-only module-check partition inside the original checker phase.
pub fn package_with_checker_module_phases(script: &str) -> Result<(Package, CheckerPhaseObservation), String> {
    package_for_with_checker_detail(script, embedded_proof_identity().as_deref(), true)
}

/// Elapsed preparation observation only; never authorizes artifact reuse.
pub struct CheckerPhaseObservation {
    phases: crate::runtime_stats::RuntimePhaseTimes,
    source_bundle_sha256: String,
    image_sha256: String,
    proof_sha256: String,
    proof_identity: Option<String>,
}

impl CheckerPhaseObservation {
    /// Finish using the exact generated Rust bytes from the normal package
    /// writer. Other member observations were bound to the original package.
    pub fn receipt(self, compiled: &[u8]) -> Result<Vec<u8>, String> {
        self.phases.checker_phase_report(
            self.source_bundle_sha256,
            self.image_sha256,
            self.proof_sha256,
            observation_sha256(compiled),
            self.proof_identity,
        )
    }
}

fn package_for_with_checker_phases(script: &str, identity: Option<&str>) -> Result<(Package, CheckerPhaseObservation), String> {
    package_for_with_checker_detail(script, identity, false)
}

fn package_for_with_checker_detail(script: &str, identity: Option<&str>, module_phases: bool) -> Result<(Package, CheckerPhaseObservation), String> {
    let mut detail = crate::runtime_stats::CheckerPhaseDetail::default();
    if module_phases {
        detail.module_detail = Some(crate::runtime_stats::ModulePhaseDetail::default());
    }
    let mut phases = crate::runtime_stats::RuntimePhaseTimes {
        checker_detail: Some(detail),
        ..Default::default()
    };
    let package = package_for_observed(script, identity, None, Some(&mut phases))?;
    let observation = CheckerPhaseObservation {
        phases,
        source_bundle_sha256: observation_sha256(&package.sources),
        image_sha256: observation_sha256(&package.image),
        proof_sha256: observation_sha256(&package.proof),
        proof_identity: package.proof_identity.clone(),
    };
    Ok((package, observation))
}

fn package_for(script: &str, identity: Option<&str>) -> Result<Package, String> {
    package_for_with_manifest(script, identity, None)
}

fn package_for_with_manifest(
    script: &str, identity: Option<&str>, manifest_capture: Option<&mut Option<EntryManifestWitness>>,
) -> Result<Package, String> {
    package_for_observed(script, identity, manifest_capture, None)
}

fn package_for_observed(
    script: &str, identity: Option<&str>, mut manifest_capture: Option<&mut Option<EntryManifestWitness>>,
    phases: Option<&mut crate::runtime_stats::RuntimePhaseTimes>,
) -> Result<Package, String> {
    let options = RunOptions { script: script.into(), args: Vec::new(), coverage_trace_dir: None };
    let failed = |output: ScriptOutput| String::from_utf8_lossy(&output.stderr).into_owned();
    let prepared = match try_prepare_program_observed_with_manifest(
        &options, phases, CliLowering::EveryEntry, || {}, manifest_capture.as_deref_mut(),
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
        let (observed, receipt) = package_for_with_checker_phases(script.to_str().expect("path"), Some(REVISION))
            .expect("observed package");
        assert_eq!(observed.image, plain.image);
        assert_eq!(observed.proof, plain.proof);
        assert_eq!(observed.sources, plain.sources);
        assert_eq!(format!("{:?}", observed.functions), format!("{:?}", plain.functions));
        // The translator itself supplies actual compiled.rs in the CLI gate.
        // This library-level control exercises exact receipt serialization.
        let compiled_fixture = b"receipt digest control";
        let bytes = receipt.receipt(compiled_fixture).expect("complete checker receipt");
        crate::runtime_stats::assert_checker_phase_report(&bytes, [
            &observation_sha256(&plain.sources), &observation_sha256(&plain.image),
            &observation_sha256(&plain.proof), &observation_sha256(compiled_fixture),
        ], Some(REVISION));
        let (module_observed, module_receipt) = package_for_with_checker_detail(script.to_str().expect("path"), Some(REVISION), true)
            .expect("module-observed package");
        assert_eq!(module_observed.image, plain.image);
        assert_eq!(module_observed.proof, plain.proof);
        assert_eq!(module_observed.sources, plain.sources);
        assert_eq!(format!("{:?}", module_observed.functions), format!("{:?}", plain.functions));
        let bytes = module_receipt.receipt(compiled_fixture).expect("complete module checker receipt");
        crate::runtime_stats::assert_checker_module_phase_report(&bytes, [
            &observation_sha256(&plain.sources), &observation_sha256(&plain.image),
            &observation_sha256(&plain.proof), &observation_sha256(compiled_fixture),
        ], Some(REVISION));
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
        std::fs::write(&script, "let rejected: Int = \"not an integer\"\n").expect("write rejected entry");
        let plain_error = package_for(script.to_str().expect("path"), Some(REVISION)).err().expect("ordinary check rejection");
        let observed_error = package_for_with_checker_phases(script.to_str().expect("path"), Some(REVISION)).err().expect("observed check rejection");
        assert_eq!(observed_error, plain_error);
        let module_error = package_for_with_checker_detail(script.to_str().expect("path"), Some(REVISION), true).err().expect("module-observed check rejection");
        assert_eq!(module_error, plain_error);
        assert!(!plain_error.is_empty());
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
        let blocked = root.join("blocked");
        std::fs::write(&blocked, "not a directory").expect("blocked module root");
        let blocked_candidate = blocked.join("capture_helper.xsh");
        std::fs::write(root.join(crate::project::PROJECT_CONFIG_FILE_NAME), "module_path = blocked\n  lib\n").expect("config");
        let mut witness = None;
        package_for_with_manifest(script.to_str().expect("path"), None, Some(&mut witness)).expect("package");
        let witness = witness.expect("entry witness");
        let entry = || crate::loader::entry_source_from_path(&script, std::fs::read(&script).expect("read entry")).sources;
        let replay = || crate::prepared_cache::replay_manifest(entry(), &witness.manifest, crate::loader::EntryScope::Complete);
        let (sources, _) = replay().expect("original search path");
        assert_eq!(witness.source_digests, source_digests(&sources));
        let own_events = |witness: &EntryManifestWitness| witness.absence_observations.iter()
            .filter(|event| event.path.as_os_str() == helper.as_os_str() || event.path.as_os_str() == blocked_candidate.as_os_str())
            .map(|event| (event.path.clone(), event.kind, event.route))
            .collect::<Vec<_>>();
        assert_eq!(own_events(&witness), [
            (helper.clone(), ImportAbsenceKind::NotFound, ImportAbsenceRoute::UserLookup),
            (blocked_candidate.clone(), ImportAbsenceKind::NotADirectory, ImportAbsenceRoute::UserLookup),
        ]);
        // Change only the absence class, without creating the candidate. The
        // original witness is immutable and the legacy replay still merges
        // these classes; a new raw observation distinguishes the new lookup.
        std::fs::remove_file(&blocked).expect("remove blocking file");
        std::fs::create_dir(&blocked).expect("make absent candidate parent directory");
        assert!(replay().is_some());
        let mut again = None;
        package_for_with_manifest(script.to_str().expect("path"), None, Some(&mut again)).expect("package after absence changed");
        let again = again.expect("new entry witness");
        assert_eq!(again.manifest, witness.manifest);
        assert_eq!(again.source_digests, witness.source_digests);
        assert_eq!(own_events(&again), [
            (helper.clone(), ImportAbsenceKind::NotFound, ImportAbsenceRoute::UserLookup),
            (blocked_candidate.clone(), ImportAbsenceKind::NotFound, ImportAbsenceRoute::UserLookup),
        ]);
        assert_eq!(own_events(&witness)[1].1, ImportAbsenceKind::NotADirectory);
        assert!(!crate::prepared_cache::entry_manifest_observation_supported(&witness.manifest, witness.source_digests.len() - 1));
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
            || {
                std::fs::write(&inner, "module_path = new\n").expect("nearer config after loading");
                std::fs::write(&outer, "module_path = edited\n").expect("selected config after loading");
            },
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
        let selected_read = witness.project_config.selected_config_observation(&nested, &witness.module_roots)
            .expect("same-load selected-config read witness");
        assert_eq!(selected_read.path, outer);
        assert_eq!(selected_read.blake3, *blake3::hash(b"module_path = old\n").as_bytes());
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

#[cfg(test)]
mod real_stuff_observation_qualification {
    use super::*;

    // Deliberately excluded from ordinary unit runs; the dedicated checked
    // full native-program driver must explicitly run this exact ignored test.
    #[test]
    #[ignore = "requires the independently pinned real Stuff checkout"]
    fn actual_stuff_path_filter_package_witness() {
        let cwd = std::env::current_dir().expect("cwd");
        let root = cwd.join(".work/native-program/stuff");
        assert_eq!(root.canonicalize().expect("real Stuff checkout").as_os_str(), root.as_os_str());
        let path = root.join("xsh/ci/path_filter.xsh");
        let config = root.join(crate::project::PROJECT_CONFIG_FILE_NAME);
        let table = root.join(".github/ci-changed-paths.txt");
        // Exact pins derived before the candidate ran, from Git object bytes.
        let script_digest = *blake3::Hash::from_hex("1798acffce68a30d57f26ef736e6b183b1c07639072d0271e79a5b41cc47ae76").expect("source pin").as_bytes();
        let config_digest = *blake3::Hash::from_hex("a428370a164bcc535f497dc5c9d0e394b8f1184973d5f17c8207be6dc9f530ba").expect("config pin").as_bytes();
        let verify_checkout_files = || {
            for (file, len, sha) in [
                (&path, 20740, "1c3ccefb776bc1cfdf48624a7e849b1351028c0083f41f90e5a9eccbb72a401f"),
                (&config, 9527, "3b75a493f8a704636d167436289fa250a284815f6624820aaf73f28f96df2d2c"),
                (&table, 2646, "8cb3f89231df299c59e6f7dd6ca671956fd534f39ca6344ca574a7bec18f83eb"),
            ] {
                let metadata = std::fs::symlink_metadata(file).expect("tracked input metadata");
                assert!(metadata.is_file());
                let bytes = std::fs::read(file).expect("tracked input");
                assert_eq!(bytes.len(), len);
                assert_eq!(observation_sha256(&bytes), sha);
            }
        };
        verify_checkout_files();
        let revision = std::env::var("XSH_SOURCE_REVISION").expect("tested source revision");
        let expected_identity = format!("xsh-native-embedded-v1:{revision}");
        let (observed, sidecar) = package_with_stuff_path_filter_observation(
            &root, &cwd, config_digest, script_digest
        ).expect("actual same-load Stuff package witness");
        let record: StuffPathFilterObservation =
            deser_json::from_str(std::str::from_utf8(&sidecar).expect("JSON")).expect("record");
        assert_eq!(record.format, "xsh-native-stuff-path-filter-observation/1");
        assert_eq!(record.authority, "none");
        assert_eq!(record.kit_identity, "not-checked");
        assert_eq!(record.runtime_eligibility, "not-checked");
        assert_eq!(record.observed_proof_identity, expected_identity);
        assert_eq!(record.selected_config_bytes, 9527);
        assert_eq!(record.selected_config_blake3, observation_hex(&config_digest));
        assert_eq!(record.source_digests.len(), 1);
        assert_eq!(record.source_digests[0].blake3, observation_hex(&script_digest));
        assert_eq!(record.manifest_hex.len(), 66);
        assert_eq!(record.sources_sha256, observation_sha256(&observed.sources));
        assert_eq!(record.image_sha256, observation_sha256(&observed.image));
        assert_eq!(record.proof_sha256, observation_sha256(&observed.proof));
        let plain = package(path.to_str().expect("absolute entry")).expect("ordinary package");
        assert_eq!(observed.image, plain.image);
        assert_eq!(observed.proof, plain.proof);
        assert_eq!(observed.proof_identity, plain.proof_identity);
        assert_eq!(observed.sources, plain.sources);
        assert_eq!(format!("{:?}", observed.functions), format!("{:?}", plain.functions));
        verify_checkout_files();
        use std::io::Write;
        let output = cwd.join(".work/native-program/real-stuff-observation.json");
        let mut receipt = std::fs::OpenOptions::new().write(true).create_new(true)
            .open(output).expect("new private observation receipt");
        receipt.write_all(&sidecar).expect("write receipt");
    }
}

#[cfg(test)]
mod entry_observation_sidecar_tests {
    use super::*;

    const REVISION: &str = "xsh-native-embedded-v1:0123456789abcdef0123456789abcdef01234567";

    fn observed_fixture() -> (tempfile::TempDir, Package, EntryManifestWitness) {
        let directory = tempfile::tempdir().expect("tempdir");
        let root = directory.path().canonicalize().expect("canonical root");
        let script = root.join("entry.xsh");
        let helper = root.join("helper.xsh");
        std::fs::write(&script, "use helper\nlet value = helper.label(\"ok\")\nprint ${value}\n").expect("entry");
        std::fs::write(&helper, "##! Observation helper fixture.\n## Return the label unchanged.\nexport pure label(value: Str) -> Str { return value }\n").expect("helper");
        let mut witness = None;
        let package = package_for_with_manifest(script.to_str().expect("path"), Some(REVISION), Some(&mut witness)).expect("package");
        (directory, package, witness.expect("same-load witness"))
    }

    #[test]
    fn entry_observation_binds_existing_package_without_another_load() {
        let (_directory, package, witness) = observed_fixture();
        let plain = package_for(witness.operand.to_str().expect("path"), Some(REVISION)).expect("ordinary package");
        assert_eq!(package.image, plain.image);
        assert_eq!(package.proof, plain.proof);
        assert_eq!(package.sources, plain.sources);
        assert_eq!(format!("{:?}", package.functions), format!("{:?}", plain.functions));
        let bytes = encode_entry_observation(&package, &witness).expect("observation");
        let record: EntryObservation = deser_json::from_str(std::str::from_utf8(&bytes).expect("JSON")).expect("observation record");
        assert_eq!(record.format, "xsh-native-entry-observation/1");
        assert_eq!(record.authority, "none");
        assert_eq!(record.kit_identity, "not-checked");
        assert_eq!(record.runtime_eligibility, "not-checked");
        assert_eq!(record.observed_proof_identity, REVISION);
        assert_eq!(record.sources_sha256, observation_sha256(&package.sources));
        assert_eq!(record.image_sha256, observation_sha256(&package.image));
        assert_eq!(record.proof_sha256, observation_sha256(&package.proof));
        assert_eq!(record.manifest_sha256, observation_sha256(&witness.manifest));
        assert_eq!(record.manifest_hex, observation_hex(&witness.manifest));
        assert_eq!(record.project_config_probes.len(), witness.project_config.probes.len());
        assert_eq!(record.source_digests.len(), witness.source_digests.len());
        for (row, (name, digest)) in record.source_digests.iter().zip(&witness.source_digests) {
            assert_eq!(&row.name, name);
            assert_eq!(row.blake3, observation_hex(digest));
        }
        // Removing original sources cannot turn this into a second scan.
        // The sidecar is an observation of the old captured source, not a
        // new cache hit or a statement that the current source still exists.
        std::fs::remove_file(witness.operand.parent().expect("parent").join("helper.xsh")).expect("remove helper");
        assert_eq!(encode_entry_observation(&package, &witness).expect("existing observation"), bytes);
    }

    #[test]
    fn fixed_stuff_observation_is_historical_and_v1_still_refuses() {
        let directory = tempfile::tempdir().expect("tempdir");
        let root = directory.path().canonicalize().expect("canonical root");
        let cwd = std::env::current_dir().expect("cwd");
        let script = root.join("xsh/ci/path_filter.xsh");
        std::fs::create_dir_all(script.parent().expect("parent")).expect("directories");
        let config = root.join(crate::project::PROJECT_CONFIG_FILE_NAME);
        let config_text = "module_path = xsh\n";
        let source = "print ok\n";
        std::fs::write(&config, config_text).expect("config");
        std::fs::write(&script, source).expect("source");
        let config_digest = *blake3::hash(config_text.as_bytes()).as_bytes();
        let source_digest = *blake3::hash(source.as_bytes()).as_bytes();
        let mut captured = None;
        let mut package = package_for_with_manifest(
            script.to_str().expect("path"), Some(REVISION), Some(&mut captured),
        ).expect("package");
        let witness = captured.expect("same-load witness");
        let encode = |package: &Package, witness: &EntryManifestWitness| {
            encode_stuff_path_filter_observation(package, witness, &root, &cwd, config_digest, source_digest)
        };
        assert!(encode_entry_observation(&package, &witness).is_err());
        let bytes = encode(&package, &witness).expect("selected observation");
        let record: StuffPathFilterObservation =
            deser_json::from_str(std::str::from_utf8(&bytes).expect("JSON")).expect("record");
        assert_eq!(record.format, "xsh-native-stuff-path-filter-observation/1");
        assert_eq!(record.authority, "none");
        assert_eq!(record.kit_identity, "not-checked");
        assert_eq!(record.runtime_eligibility, "not-checked");
        assert_eq!(record.observed_proof_identity, REVISION);
        assert_eq!(record.selected_config_blake3, observation_hex(&config_digest));
        assert_eq!(record.selected_config_bytes, config_text.len() as u64);
        assert_eq!(record.project_config_probes, vec![
            observation_path(&root.join("xsh/ci/xsht-config.ini")).unwrap(),
            observation_path(&root.join("xsh/xsht-config.ini")).unwrap(),
            observation_path(&config).unwrap(),
        ]);
        assert_eq!(record.module_roots, vec![observation_path(&root.join("xsh")).unwrap()]);
        assert_eq!(record.source_digests.len(), 1);
        assert_eq!(record.manifest_hex, observation_hex(&witness.manifest));
        assert_eq!(record.manifest_sha256, observation_sha256(&witness.manifest));
        assert_eq!(record.sources_sha256, observation_sha256(&package.sources));
        assert_eq!(record.image_sha256, observation_sha256(&package.image));
        assert_eq!(record.proof_sha256, observation_sha256(&package.proof));
        assert!(encode_stuff_path_filter_observation(&package, &witness, &root, &cwd, [0; 32], source_digest).is_err());
        assert!(encode_stuff_path_filter_observation(&package, &witness, &root, &cwd, config_digest, [0; 32]).is_err());
        assert!(encode_stuff_path_filter_observation(&package, &witness, &root, &root, config_digest, source_digest).is_err());
        let plain = package_for(script.to_str().expect("path"), Some(REVISION)).expect("ordinary package");
        assert_eq!(plain.image, package.image);
        assert_eq!(plain.proof, package.proof);
        assert_eq!(plain.sources, package.sources);
        assert_eq!(format!("{:?}", plain.functions), format!("{:?}", package.functions));

        // A new observation refuses config drift even when module roots agree.
        std::fs::write(&config, "module_path = xsh\n# changed\n").expect("new config");
        let mut changed = None;
        let newer = package_for_with_manifest(
            script.to_str().expect("path"), Some(REVISION), Some(&mut changed),
        ).expect("new package");
        let mut changed = changed.expect("new witness");
        assert!(encode(&newer, &changed).is_err());
        // The old historical observation is not a new scan or a reuse proof.
        assert_eq!(encode(&package, &witness).expect("historical"), bytes);
        std::fs::write(&config, config_text).expect("restore config");

        let near = root.join("xsh/ci/xsht-config.ini");
        std::fs::write(&near, "module_path = ..\n").expect("near config");
        let mut nearer = None;
        let near_package = package_for_with_manifest(
            script.to_str().expect("path"), Some(REVISION), Some(&mut nearer),
        ).expect("nearer package");
        assert!(encode(&near_package, &nearer.expect("near witness")).is_err());
        std::fs::remove_file(&near).expect("remove near config");

        // PathBuf equality treats these alternate root spellings as equal.
        // Even when the caller's digest matches that exact config, refuse.
        for alternate in ["xsh/.", "xsh//"] {
            let alternate_text = format!("module_path = {alternate}\n");
            std::fs::write(&config, &alternate_text).expect("alternate config");
            let mut different = None;
            let alternate_package = package_for_with_manifest(
                script.to_str().expect("path"), Some(REVISION), Some(&mut different),
            ).expect("alternate package");
            let different = different.expect("alternate witness");
            assert_eq!(different.module_roots.as_slice(), [root.join("xsh")]);
            assert_ne!(different.module_roots[0].as_os_str(), root.join("xsh").as_os_str());
            let selected = different.project_config.selected_config_observation(&script, &different.module_roots)
                .expect("actual same-load alternate config read");
            let alternate_digest = *blake3::hash(alternate_text.as_bytes()).as_bytes();
            assert_eq!(selected.blake3, alternate_digest);
            assert_ne!(selected.module_roots[0].as_os_str(), root.join("xsh").as_os_str());
            assert!(encode_stuff_path_filter_observation(
                &alternate_package, &different, &root, &cwd, alternate_digest, source_digest,
            ).is_err());
        }
        std::fs::write(&config, config_text).expect("restore config");

        // A real retained module is outside the singleton no-import closure,
        // even with an independent digest matching the new entry's bytes.
        let helper = script.parent().expect("parent").join("helper.xsh");
        std::fs::write(&helper, "##! Observation helper fixture.\n## Return the label unchanged.\nexport pure label(value: Str) -> Str { return value }\n").expect("helper");
        let imported_text = "use helper\nlet value = helper.label(\"ok\")\nprint ${value}\n";
        std::fs::write(&script, imported_text).expect("importing entry");
        let mut imported = None;
        let imported_package = package_for_with_manifest(
            script.to_str().expect("path"), Some(REVISION), Some(&mut imported),
        ).expect("importing package");
        let imported = imported.expect("importing witness");
        assert_eq!(imported.source_digests.len(), 2);
        assert!(encode_stuff_path_filter_observation(
            &imported_package, &imported, &root, &cwd, config_digest,
            *blake3::hash(imported_text.as_bytes()).as_bytes(),
        ).is_err());
        std::fs::write(&script, source).expect("restore script");
        std::fs::remove_file(&helper).expect("remove helper");

        let mut without_revision = None;
        let unrevisioned = package_for_with_manifest(
            script.to_str().expect("path"), None, Some(&mut without_revision),
        ).expect("unrevisioned package");
        assert!(encode(&unrevisioned, &without_revision.expect("unrevisioned witness")).is_err());
        let old_identity = package.proof_identity.replace("wrong-format".into());
        assert!(encode(&package, &witness).is_err());
        package.proof_identity = old_identity;
        let old_proof = std::mem::take(&mut package.proof);
        assert!(encode(&package, &witness).is_err());
        package.proof = old_proof;
        assert_eq!(encode(&package, &witness).expect("restored observation"), bytes);

        // Aliased entry or selected config is not admitted.
        let alias = root.join("alias");
        std::os::unix::fs::symlink(&root, &alias).expect("alias");
        let alias_script = alias.join("xsh/ci/path_filter.xsh");
        let mut aliased = None;
        let alias_package = package_for_with_manifest(
            alias_script.to_str().expect("path"), Some(REVISION), Some(&mut aliased),
        ).expect("alias package");
        assert!(encode_stuff_path_filter_observation(
            &alias_package, &aliased.expect("alias witness"), &alias, &cwd, config_digest, source_digest,
        ).is_err());
        std::fs::rename(&config, root.join("config-real")).expect("rename config");
        std::os::unix::fs::symlink(root.join("config-real"), &config).expect("config alias");
        let mut linked = None;
        let linked_package = package_for_with_manifest(
            script.to_str().expect("path"), Some(REVISION), Some(&mut linked),
        ).expect("linked package");
        assert!(encode(&linked_package, &linked.expect("linked witness")).is_err());

        // Mixed historical evidence must fail even with the expected digest.
        changed.project_config.selected_read.as_mut().expect("changed read").blake3 = config_digest;
        changed.module_roots.clear();
        assert!(encode(&newer, &changed).is_err());
    }

    #[test]
    fn entry_observation_refuses_unqualified_context_and_resolution_rows() {
        let (_directory, package, mut witness) = observed_fixture();
        assert!(encode_entry_observation(&package, &witness).is_ok());
        let saved = witness.operand.clone();
        witness.operand = std::path::PathBuf::from("entry.xsh");
        assert!(encode_entry_observation(&package, &witness).is_err());
        witness.operand = saved;
        // Path equality normalizes separators and interior dot components.
        // The observation promises exact spellings, not normalized equality.
        let canonical = witness.canonical.clone();
        let parent = canonical.parent().expect("parent");
        let name = canonical.file_name().expect("filename").to_str().expect("UTF8");
        for spelling in [format!("{}//{name}", parent.display()), format!("{}/./{name}", parent.display())] {
            let alternate = std::path::PathBuf::from(spelling);
            assert_eq!(alternate, canonical);
            assert_ne!(alternate.as_os_str(), canonical.as_os_str());
            witness.operand = alternate.clone();
            assert!(encode_entry_observation(&package, &witness).is_err());
            witness.operand = canonical.clone();
            witness.importer = alternate.clone();
            assert!(encode_entry_observation(&package, &witness).is_err());
            witness.importer = canonical.clone();
            witness.canonical = alternate.clone();
            assert!(encode_entry_observation(&package, &witness).is_err());
            witness.canonical = canonical.clone();
            witness.operand = alternate.clone();
            witness.canonical = alternate.clone();
            witness.importer = alternate;
            assert!(encode_entry_observation(&package, &witness).is_err());
            witness.operand = canonical.clone();
            witness.canonical = canonical.clone();
            witness.importer = canonical.clone();
        }
        witness.project_config.selected = Some(witness.cwd.clone());
        assert!(encode_entry_observation(&package, &witness).is_err());
        witness.project_config.selected = None;
        witness.module_search = Some(OsString::from("."));
        assert!(encode_entry_observation(&package, &witness).is_err());
        witness.module_search = None;
        let old = witness.manifest.clone();
        for kind in [b'-', b'a', b'c', b'z'] {
            witness.manifest = old.clone();
            witness.manifest.extend_from_slice(&[kind, b'/', b'x', 0]);
            assert!(encode_entry_observation(&package, &witness).is_err());
        }
        // A raw file row cannot claim two distinct spellings are identical,
        // or claim a jointly redundant spelling is canonical.
        let plain = b"/tmp/observation.xsh".as_slice();
        for alternate in [b"/tmp//observation.xsh".as_slice(), b"/tmp/./observation.xsh".as_slice()] {
            for (path, canonical) in [(alternate, plain), (plain, alternate), (alternate, alternate)] {
                let mut manifest = vec![0; 33];
                manifest.push(b'f');
                manifest.extend_from_slice(path);
                manifest.push(0);
                manifest.extend_from_slice(canonical);
                manifest.push(0);
                assert!(!crate::prepared_cache::entry_manifest_observation_supported(&manifest, 1));
            }
        }
        // Check the row-count rule and duplicate rejection for both kinds
        // of known embedded modules as well as a canonical file winner.
        for row in [
            b"f/tmp/observation.xsh\0/tmp/observation.xsh\0".as_slice(),
            b"s<xsh-stdlib:hash>\0".as_slice(),
            b"l<xsh-library:fuzzy>\0".as_slice(),
        ] {
            let mut manifest = vec![0; 33];
            manifest.extend_from_slice(row);
            assert!(crate::prepared_cache::entry_manifest_observation_supported(&manifest, 1));
            assert!(!crate::prepared_cache::entry_manifest_observation_supported(&manifest, 0));
            manifest.extend_from_slice(row);
            assert!(!crate::prepared_cache::entry_manifest_observation_supported(&manifest, 2));
        }
        witness.manifest = old;
        let first_probe = witness.project_config.probes[0].path.clone();
        let probe_parent = first_probe.parent().expect("probe parent");
        let probe_name = first_probe.file_name().expect("probe filename").to_str().expect("UTF8");
        for spelling in [format!("{}//{probe_name}", probe_parent.display()), format!("{}/./{probe_name}", probe_parent.display())] {
            let alternate_probe = std::path::PathBuf::from(spelling);
            assert_eq!(alternate_probe, first_probe);
            assert_ne!(alternate_probe.as_os_str(), first_probe.as_os_str());
            witness.project_config.probes[0].path = alternate_probe;
            assert!(encode_entry_observation(&package, &witness).is_err());
        }
        witness.project_config.probes[0].path = witness.cwd.join("wrong");
        assert!(encode_entry_observation(&package, &witness).is_err());
        witness.project_config.probes[0].path = first_probe;
        witness.project_config.probes[0].followed = ProjectConfigProbeKind::OtherEntry;
        assert!(encode_entry_observation(&package, &witness).is_err());
        witness.project_config.probes[0].followed = ProjectConfigProbeKind::NotFound;
        witness.project_config.probes[0].no_follow_after_not_found = None;
        assert!(encode_entry_observation(&package, &witness).is_err());
        let script = witness.operand.clone();
        let root = script.parent().expect("parent");
        let config = root.join(crate::project::PROJECT_CONFIG_FILE_NAME);
        std::fs::write(&config, "module_path = .\n").expect("config");
        let mut observed = None;
        let configured = package_for_with_manifest(script.to_str().expect("path"), Some(REVISION), Some(&mut observed)).expect("configured package");
        let configured_witness = observed.expect("configured witness");
        assert!(configured_witness.project_config.selected.is_some());
        assert!(encode_entry_observation(&configured, &configured_witness).is_err());
        std::fs::remove_file(config).expect("remove config");
        let alias = root.join("alias.xsh");
        std::os::unix::fs::symlink(&script, &alias).expect("alias");
        let mut observed = None;
        let aliased = package_for_with_manifest(alias.to_str().expect("path"), Some(REVISION), Some(&mut observed)).expect("aliased package");
        let aliased_witness = observed.expect("aliased witness");
        assert_ne!(aliased_witness.operand.as_os_str(), aliased_witness.canonical.as_os_str());
        assert!(encode_entry_observation(&aliased, &aliased_witness).is_err());
    }

    #[test]
    fn entry_observation_refuses_package_or_proof_identity_mismatch() {
        let (_directory, mut package, witness) = observed_fixture();
        let original = package.sources.clone();
        package.sources.push(0);
        assert!(encode_entry_observation(&package, &witness).is_err());
        package.sources = original.clone();
        let marker = b"Return the label unchanged.";
        let position = package.sources.windows(marker.len()).position(|window| window == marker).expect("captured helper text");
        package.sources[position] = b'r';
        assert!(restore(&package.sources).is_some(), "mutated bundle must remain valid UTF-8 framing");
        assert!(encode_entry_observation(&package, &witness).is_err());
        package.sources = original;
        for malformed in ["foreign", "xsh-native-embedded-v1:short", "xsh-native-embedded-v1:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"] {
            package.proof_identity = Some(malformed.into());
            assert!(encode_entry_observation(&package, &witness).is_err());
        }
        package.proof_identity = None;
        assert!(encode_entry_observation(&package, &witness).is_err());
        package.proof_identity = Some(REVISION.into());
        package.proof.clear();
        assert!(encode_entry_observation(&package, &witness).is_err());
    }
}
