//! Prepares the program that a native executable carries, and runs it there.
//!
//! This is a child of `runner` behind the `native-lex` feature, so a native program is prepared,
//! verified and run by the code that `xsh` itself runs.

use super::{
    Arc, CliLowering, OsString, PreparedImage, PreparedRun, RunOptions, ScriptOutput, SourceMap, evaluator_with_script_arguments,
    finish_run_attempt, read_error_output, script_command_name, text_bytes, try_prepare_program_observed,
};
use crate::runtime::eval::{ProofPolicy, source_digests};
use crate::runtime::eval::native_lex::{Native, Runtime, read};

/// A program as its native executable carries it.
pub struct Package {
    pub image: Vec<u8>,
    pub sources: Vec<u8>,
    /// Every function of the image, each at its own index.
    pub functions: Vec<read::Function>,
}

/// The program that an executable carries, with the functions compiled from it.
#[derive(Debug)]
pub struct Embedded<I: 'static> {
    pub image: &'static [u8],
    pub sources: &'static [u8],
    pub constants: fn(&Runtime<'_>) -> Result<I, String>,
    pub natives: &'static [Native<I>],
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
    let same = restore(&bytes).is_some_and(|restored| {
        restored.files().iter().map(|file| file.id()).eq(sources.files().iter().map(|file| file.id()))
    });
    if !same { return Err(format!("{script}: the sources of the program cannot be restored\n")); }
    Ok(Package { image, sources: bytes, functions })
}

impl<I: Send + Sync> Embedded<I> {
    fn prepare(&self, options: &RunOptions, sources: SourceMap) -> Result<PreparedRun, ScriptOutput> {
        let refused = |reason: &str| ScriptOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(format!("{}: the program in this executable is damaged: {reason}\n", options.script)),
        };
        let source_id = sources.files().first().ok_or_else(|| refused("no source"))?.id();
        let digests = source_digests(&sources);
        let sources = Arc::new(sources);
        let (image, _) = PreparedImage::load(self.image, *blake3::hash(self.image).as_bytes(), None, &sources, &digests, source_id, ProofPolicy::Full)
            .ok_or_else(|| refused("its image does not verify"))?;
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
