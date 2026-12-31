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

fn package_for(script: &str, identity: Option<&str>) -> Result<Package, String> {
    let options = RunOptions { script: script.into(), args: Vec::new(), coverage_trace_dir: None };
    let failed = |output: ScriptOutput| String::from_utf8_lossy(&output.stderr).into_owned();
    let prepared = match try_prepare_program_observed(&options, None, CliLowering::EveryEntry, || {}) {
        Ok(Ok(prepared)) => prepared,
        Ok(Err(attempt)) => return Err(failed(finish_run_attempt(&options, attempt))),
        Err(error) => return Err(failed(read_error_output(&options, error))),
    };
    let (image, functions) = prepared.evaluator.native_parts(&prepared.plan)?;
    let sources = prepared.evaluator.into_sources();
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
