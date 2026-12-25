//! Runs `lex` of `dev/source_metrics.xsh` in the interpreter and as code translated from its verified IR.

#[allow(clippy::all, clippy::pedantic, unused)]
mod generated;
#[allow(clippy::all, clippy::pedantic, unused)]
mod generated_cases;
mod translate;

use std::process::ExitCode;
use std::time::Instant;
use xsh::native_lex::{Program, RuntimeError, V};

#[cfg(target_os = "linux")]
#[global_allocator]
static ALLOCATOR: xsh::product_allocator::Allocator = xsh::product_allocator::Allocator;

const LEX: &str = "dev/source_metrics.xsh";
const CASES: &str = "experiments/native-lex/cases.xsh";

/// Texts that reach every `Err` of `lex`, its one fault, and the ends of its loops.
const TEXTS: [&str; 34] = [
    "", "\"\\", "r#fn", "br##\"x\"##", "'a", "\"\\x41\\u{1_F600}\\\n\"", "é", "/*/**/*/ a", "// a", "([{}])", "\"\"\"",
    "/* a", "c'a'", "'ab'", "\"\\q\"", "'\\\n'", "b'\\u{41}'", "'\\u41'", "'\\u{4g}'", "'\\u{}'", "'\\u{1234567}'",
    "'\\u{d800}'", "'\\xg1'", "'\\x9f'", "b'é'", "'\n'", "\"abc", "''", ")", "(]", "(", "r#\"a\"", "a\n\n (",
    "'\\u{fffffffffffffffff}'",
];

#[derive(Clone, Copy, Debug)]
enum Engine { Interpreter, Native }

impl Engine {
    fn parse(name: &str) -> Result<Self, String> {
        match name {
            "interpreter" => Ok(Self::Interpreter),
            "native" => Ok(Self::Native),
            _ => Err(format!("no engine named {name}")),
        }
    }

    fn lex(self, program: &mut Program, path: &str, source: &str) -> Result<V, RuntimeError> {
        match self {
            Self::Interpreter => program.interpret("lex", vec![V::str(path), V::str(source)]),
            Self::Native => program.native(|runtime| {
                let image = generated::Image::new(runtime);
                generated::xsh_lex(runtime, &image, path, source)
            }),
        }
    }
}

fn load(path: &str) -> Result<Program, String> { Program::load(path, &read(path)?) }

fn read(path: &str) -> Result<String, String> { std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}")) }

/// Compares whole results: values, errors, payloads and spans.
#[derive(Default)]
struct Comparison { inputs: usize, failures: usize, differences: usize }

impl Comparison {
    fn record(&mut self, input: &str, expected: &Result<V, RuntimeError>, actual: &Result<V, RuntimeError>) {
        let failed = usize::from(!expected.as_ref().is_ok_and(V::is_ok));
        let (expected, actual) = (format!("{expected:?}"), format!("{actual:?}"));
        self.inputs += 1;
        self.failures += failed;
        if expected != actual {
            self.differences += 1;
            println!("{input:?} differs\n  interpreter: {expected}\n  native: {actual}");
        }
    }
}

fn compare(paths: &[String]) -> Result<(), String> {
    let mut comparison = Comparison::default();
    let mut program = load(LEX)?;
    let mut cases = load(CASES)?;
    for (program, function, committed) in [
        (&program, "lex", include_str!("generated.rs")),
        (&cases, "copies", include_str!("generated_cases.rs")),
    ] {
        if translate::translate(&program.read(function)?)? != committed {
            return Err(format!("the committed translation of {function} is out of date"));
        }
    }
    let raw = format!("r{}\"", "#".repeat(256));
    for text in TEXTS.into_iter().chain([raw.as_str()]) {
        let expected = Engine::Interpreter.lex(&mut program, "input.rs", text);
        comparison.record(text, &expected, &Engine::Native.lex(&mut program, "input.rs", text));
    }
    for path in paths {
        let source = read(path)?;
        let expected = Engine::Interpreter.lex(&mut program, path, &source);
        comparison.record(path, &expected, &Engine::Native.lex(&mut program, path, &source));
    }
    let long = "a".repeat(5000);
    for text in ["", "ab", &long] {
        for case in ["value first", "key first", "left first", "copies"] {
            let expected = cases.interpret("copies", vec![V::str(case), V::str(text)]);
            let actual = cases.native(|runtime| {
                let image = generated_cases::Image::new(runtime);
                generated_cases::xsh_copies(runtime, &image, case, text)
            });
            comparison.record(case, &expected, &actual);
        }
    }
    println!("{} inputs, {} of them fail, {} differ", comparison.inputs, comparison.failures, comparison.differences);
    if comparison.differences == 0 { Ok(()) } else { Err("the engines differ".into()) }
}

fn run(arguments: &[String]) -> Result<(), String> {
    match arguments {
        [command, module, function] if command == "translate" => {
            print!("{}", translate::translate(&load(module)?.read(function)?)?);
            Ok(())
        }
        [command, paths @ ..] if command == "compare" => compare(paths),
        [command, engine, repeat, paths @ ..] if command == "run" => {
            let engine = Engine::parse(engine)?;
            let repeat: usize = repeat.parse().map_err(|_| format!("not a count: {repeat}"))?;
            let mut program = load(LEX)?;
            let sources = paths.iter().map(|path| Ok((path, read(path)?))).collect::<Result<Vec<_>, String>>()?;
            let start = Instant::now();
            for _ in 0..repeat {
                for (path, source) in &sources {
                    std::hint::black_box(engine.lex(&mut program, path, source)).map_err(|error| format!("{path}: {error:?}"))?;
                }
            }
            let elapsed = start.elapsed().as_micros();
            let status = read("/proc/self/status")?;
            let peak = status.lines().find_map(|line| line.strip_prefix("VmHWM:")).unwrap_or_default().trim();
            println!("{elapsed} us, peak {peak}");
            Ok(())
        }
        _ => Err("usage: native-lex run ENGINE COUNT FILE.. | compare FILE.. | translate MODULE FUNCTION".into()),
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("native-lex: {message}");
            ExitCode::FAILURE
        }
    }
}
