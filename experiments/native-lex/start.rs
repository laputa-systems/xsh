//! Prepares the program that a native executable carries, and runs it there.
//!
//! This is a child of `runner` behind the `native-lex` feature, so a native program is prepared,
//! verified and run by the code that `xsh` itself runs.

use super::{
    Arc, CliLowering, OsString, PreparedImage, PreparedRun, RunOptions, ScriptOutput, SourceMap, evaluator_with_script_arguments,
    finish_run_attempt, read_error_output, script_command_name, text_bytes, try_prepare_program_observed,
};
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

/// Optional wall-clock attribution for the checked package preparation.
/// Preparation subphases reuse the runner's existing exclusive slots.
#[derive(Debug, deser::Serialize)]
pub struct PackagePreparationTiming {
    total_wall_ns: u128,
    project_parse_load_ns: Option<u128>,
    check_solve_fact_build_ns: Option<u128>,
    declaration_publication_ns: Option<u128>,
    lower_verify_install_ns: Option<u128>,
    residual_ns: u128,
}

/// Disjoint package construction phases; nested preparation slots are not
/// counted again in the top-level total. Unobserved proof phases are null.
#[derive(Debug, deser::Serialize)]
pub struct PackageTiming {
    pub total_wall_ns: u128,
    preparation: PackagePreparationTiming,
    native_parts_ns: u128,
    sources_pack_restore_ns: u128,
    proof_digests_ns: Option<u128>,
    proof_load_verify_ns: Option<u128>,
    residual_ns: u128,
}

fn elapsed(start: Option<std::time::Instant>) -> u128 {
    start.map_or(0, |start| start.elapsed().as_nanos())
}

fn residual(total: u128, parts: impl IntoIterator<Item = u128>) -> Result<u128, String> {
    parts.into_iter().try_fold(total, u128::checked_sub)
        .ok_or_else(|| "native package phases exceed observed wall time".into())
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

/// The same checked package route with optional non-semantic timing.
pub fn package_observed(script: &str, observe: bool) -> Result<(Package, Option<PackageTiming>), String> {
    package_for_observed(script, embedded_proof_identity().as_deref(), observe)
}

/// Coverage only needs the checked functions, not a persisted startup proof.
pub fn functions_for_coverage(script: &str) -> Result<Vec<read::Function>, String> {
    package_for(script, None).map(|package| package.functions)
}

fn package_for(script: &str, identity: Option<&str>) -> Result<Package, String> {
    package_for_observed(script, identity, false).map(|(package, _)| package)
}

fn package_for_observed(script: &str, identity: Option<&str>, observe: bool) -> Result<(Package, Option<PackageTiming>), String> {
    let total_started = observe.then(std::time::Instant::now);
    let options = RunOptions { script: script.into(), args: Vec::new(), coverage_trace_dir: None };
    let failed = |output: ScriptOutput| String::from_utf8_lossy(&output.stderr).into_owned();
    let prepare_started = observe.then(std::time::Instant::now);
    let mut preparation = observe.then(crate::runtime_stats::RuntimePhaseTimes::default);
    let prepared = match try_prepare_program_observed(&options, preparation.as_mut(), CliLowering::EveryEntry, || {}) {
        Ok(Ok(prepared)) => prepared,
        Ok(Err(attempt)) => return Err(failed(finish_run_attempt(&options, attempt))),
        Err(error) => return Err(failed(read_error_output(&options, error))),
    };
    let preparation_ns = elapsed(prepare_started);
    let native_started = observe.then(std::time::Instant::now);
    let (image, functions) = prepared.evaluator.native_parts(&prepared.plan)?;
    let native_parts_ns = elapsed(native_started);
    let sources_started = observe.then(std::time::Instant::now);
    let sources = prepared.evaluator.into_sources();
    let mut bytes = Vec::new();
    for source in sources.files() {
        put(&mut bytes, source.name());
        put(&mut bytes, source.text());
    }
    let restored = restore(&bytes).ok_or_else(|| format!("{script}: the sources of the program cannot be restored\n"))?;
    let same = restored.files().iter().map(|file| file.id()).eq(sources.files().iter().map(|file| file.id()));
    if !same { return Err(format!("{script}: the sources of the program cannot be restored\n")); }
    let sources_pack_restore_ns = elapsed(sources_started);
    let mut proof_digests_ns = None;
    let mut proof_load_verify_ns = None;
    let proof = match identity {
        Some(identity) => {
            let entry = restored.files().first().ok_or_else(|| format!("{script}: no source\n"))?.id();
            let digest_started = observe.then(std::time::Instant::now);
            let digests = source_digests(&restored);
            let image_digest = *blake3::hash(&image).as_bytes();
            proof_digests_ns = observe.then(|| elapsed(digest_started));
            let verify_started = observe.then(std::time::Instant::now);
            let (_, outcome) = PreparedImage::load(
                &image, image_digest, None, &Arc::new(restored), &digests, entry,
                ProofPolicy::Trust { executable: identity.as_bytes(), oracle: true },
            ).ok_or_else(|| format!("{script}: the packaged image does not verify\n"))?;
            let ImageProof::Derived(proof) = outcome else {
                return Err(format!("{script}: the packaged image did not derive a semantic proof\n"));
            };
            proof_load_verify_ns = observe.then(|| elapsed(verify_started));
            proof
        }
        None => Vec::new(),
    };
    let package = Package { image, proof, proof_identity: identity.map(str::to_owned), sources: bytes, functions };
    let timing = if let Some(preparation) = preparation {
        let wall = preparation.wall_time_ns;
        let subphases = [wall.project_parse_load_exclusive, wall.check_solve_fact_build_exclusive,
            wall.declaration_publication_exclusive, wall.lower_verify_install_exclusive];
        let preparation = PackagePreparationTiming {
            total_wall_ns: preparation_ns,
            project_parse_load_ns: subphases[0], check_solve_fact_build_ns: subphases[1],
            declaration_publication_ns: subphases[2], lower_verify_install_ns: subphases[3],
            residual_ns: residual(preparation_ns, subphases.into_iter().flatten())?,
        };
        let total_wall_ns = elapsed(total_started);
        let parts = [preparation_ns, native_parts_ns, sources_pack_restore_ns,
            proof_digests_ns.unwrap_or(0), proof_load_verify_ns.unwrap_or(0)];
        Some(PackageTiming { total_wall_ns, preparation, native_parts_ns, sources_pack_restore_ns,
            proof_digests_ns, proof_load_verify_ns, residual_ns: residual(total_wall_ns, parts)? })
    } else { None };
    Ok((package, timing))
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
    fn observation_preserves_package_and_accounts_for_wall() {
        let directory = tempfile::tempdir().expect("tempdir");
        let script = directory.path().join("probe.xsh");
        std::fs::write(&script, "proc twice(n: Int) -> Int { n * 2 }\nprint (twice(21))\n").expect("write script");
        let script = script.to_str().expect("utf8 path");
        for identity in [Some(REVISION), None] {
            let (plain, disabled) = package_for_observed(script, identity, false).expect("plain package");
            let (observed, enabled) = package_for_observed(script, identity, true).expect("observed package");
            assert!(disabled.is_none());
            assert_eq!(plain.image, observed.image);
            assert_eq!(plain.sources, observed.sources);
            assert_eq!(plain.proof, observed.proof);
            assert_eq!(plain.proof_identity, observed.proof_identity);
            assert_eq!(plain.functions.iter().map(|function| (function.index, &function.name)).collect::<Vec<_>>(),
                observed.functions.iter().map(|function| (function.index, &function.name)).collect::<Vec<_>>());
            let timing = enabled.expect("observed timing");
            let p = timing.preparation;
            assert_eq!(p.total_wall_ns, p.residual_ns + [p.project_parse_load_ns, p.check_solve_fact_build_ns,
                p.declaration_publication_ns, p.lower_verify_install_ns].into_iter().flatten().sum::<u128>());
            assert_eq!(timing.total_wall_ns, timing.residual_ns + p.total_wall_ns + timing.native_parts_ns
                + timing.sources_pack_restore_ns + timing.proof_digests_ns.unwrap_or(0) + timing.proof_load_verify_ns.unwrap_or(0));
            assert_eq!(timing.proof_digests_ns.is_some(), identity.is_some());
            assert_eq!(timing.proof_load_verify_ns.is_some(), identity.is_some());
        }
        assert!(residual(2, [1, 2]).is_err());
        assert!(residual(u128::MAX, [u128::MAX, 1]).is_err());
        assert_eq!(residual(2, [1, 1]), Ok(0));
        std::fs::write(script, "let bad: Int = \"no\"\n").expect("write invalid script");
        let plain_error = package_for_observed(script, Some(REVISION), false).err().expect("plain refusal");
        let observed_error = package_for_observed(script, Some(REVISION), true).err().expect("observed refusal");
        assert_eq!(plain_error, observed_error);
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
