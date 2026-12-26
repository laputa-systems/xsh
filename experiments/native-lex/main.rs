//! Runs XSH programs in the interpreter and as code translated from their verified IR.

#[allow(clippy::all, clippy::pedantic, unused)]
mod generated;
#[allow(clippy::all, clippy::pedantic, unused)]
mod generated_cases;
#[allow(clippy::all, clippy::pedantic, unused)]
mod generated_inventory;
mod program;
mod translate;

use std::process::ExitCode;
use std::time::{Duration, Instant};
use xsh::native_lex::{Case, Interruption, Program, RuntimeError, V};

#[cfg(target_os = "linux")]
#[global_allocator]
static ALLOCATOR: xsh::product_allocator::Allocator = xsh::product_allocator::Allocator;

const LEX: &str = "dev/source_metrics.xsh";
const INVENTORY: &str = "experiments/native-lex/inventory.xsh";
const CASES: &str = "experiments/native-lex/cases.xsh";

/// Texts that reach every `Err` of `lex`, its one fault, and the ends of its loops.
const TEXTS: [&str; 34] = [
    "", "\"\\", "r#fn", "br##\"x\"##", "'a", "\"\\x41\\u{1_F600}\\\n\"", "é", "/*/**/*/ a", "// a", "([{}])", "\"\"\"",
    "/* a", "c'a'", "'ab'", "\"\\q\"", "'\\\n'", "b'\\u{41}'", "'\\u41'", "'\\u{4g}'", "'\\u{}'", "'\\u{1234567}'",
    "'\\u{d800}'", "'\\xg1'", "'\\x9f'", "b'é'", "'\n'", "\"abc", "''", ")", "(]", "(", "r#\"a\"", "a\n\n (",
    "'\\u{fffffffffffffffff}'",
];

/// An inventory in which every kind of record appears.
const DOCUMENT: &str = r#"{"repository": "a", "tags": ["b"], "inputs": [{"path": "c", "blob": "d"}], "inputs_fingerprint": "e",
"projects": [{"id": "f", "ecosystem": "cargo", "directory": "g"}],
"components": [{"purl": "h", "ecosystem": "npm", "name": "i", "display_name": "j"}],
"instances": [{"id": "k", "purl": "l", "component": "m", "version": "1", "source_kind": "registry", "context": "n",
"registry_url": null, "repository_url": "o", "vcs_url": null, "first_party": true}],
"edges": [{"from": "p", "to": "q", "relation": "direct", "scope": "dev", "optional": false, "constraint": "^1",
"condition": null, "source_kind": "git", "resolution": "resolved", "evidence": [{"path": "r", "locator": "s"}]}],
"issues": [{"kind": "parse_error", "message": "t", "path": "u"}]}"#;

/// Edits of `DOCUMENT` that reach each failure, and the values that may be missing.
const EDITS: [(&str, &str); 22] = [
    ("", ""), ("{\"repository\": \"a\"", "{\"repository\": 1"), ("[\"b\"]", "[1]"), ("[\"b\"]", "[]"), ("[\"b\"]", "null"),
    ("[{\"path\": \"c\", \"blob\": \"d\"}]", "{}"), ("{\"path\": \"c\", \"blob\": \"d\"}", "[]"), ("\"blob\": \"d\"", "\"blob\": null"),
    ("\"e\"", "true"), ("\"cargo\"", "\"cargo \""), ("\"npm\"", "null"), ("\"version\": \"1\"", "\"version\": 1"),
    ("\"first_party\": true", "\"first_party\": \"yes\""), ("\"registry\"", "\"\""), ("\"direct\"", "\"indirect\""),
    ("\"dev\"", "\"de\""), ("[{\"path\": \"r\", \"locator\": \"s\"}]", "null"), ("[{\"path\": \"r\", \"locator\": \"s\"}]", "1.5"),
    ("{\"path\": \"r\", \"locator\": \"s\"}", "{\"path\": \"r\"}"), ("\"parse_error\"", "\"error\""), ("\"path\": \"u\"", "\"path\": [\"u\"]"),
    ("\"path\": \"u\"", "\"extra\": {}"),
];

/// Functions that the translator must refuse, and what it must name.
const REFUSED: [(&str, &str); 12] = [
    ("var counter = 0\nproc f(n: Int) [] -> Int { counter += n; counter }", "captured variable counter"),
    ("pure f(n: UInt) -> Int { n - 1 }", "a parameter of UInt"),
    ("pure g(n: UInt) -> Int { n }\npure f(n: Int) -> Int { g(n) }", "an argument Int for a parameter UInt"),
    ("pure f(n: Int) -> UInt { n }", "a UInt result"),
    ("type P = {x: UInt}\npure f(n: Int) -> Int { let p: P = {x: n}; p.x }", "UInt inside another value"),
    ("pure f(n: Int) -> Int { let all: List[UInt] = [n]; all[0] }", "UInt inside another value"),
    ("pure f(n: Int) -> Int { if n < 1 { 0 } else { f(n - 1) } }", "ExprSelfCall"),
    ("pure f(...rest: List[Int]) -> Int { rest.len() }", "rest parameter"),
    ("type Narrow = {x: Int}\npure f(n: Int) -> Narrow { let wide = {x: n, y: n}; wide }", "non-identical native record"),
    ("pure f(n: Int) -> Int { let rows = [{x: n}]; let row = rows[0]; row.x }", "boxed value without exact native record provenance"),
    ("type Pair = {left: Int, right: Int}\npure arg(row: Pair, offset: Int) -> Int { row.left + offset }\npure f(n: Int) -> Int { var row = {left: n, right: 0}; arg(row, { row = {left: 0, right: 0}; 1 }) }", "a write inside an operand"),
    ("type Narrow = {x: Int}\npure g(n: Int) -> Result[Narrow] { let wide = {x: n, y: n}; Ok(wide) }\npure f(n: Int) -> Result[List[Narrow]] { Ok([g(i)? for i in [n]]) }", "non-identical native record"),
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
}

type Outcome = Result<V, RuntimeError>;

struct Compiled<I> { program: Program, image: I }

fn load<I>(
    path: &str,
    image: impl FnOnce(&xsh::native_lex::Runtime<'_>) -> Result<I, String>,
) -> Result<Compiled<I>, String> {
    let mut program = Program::load(path, &read(path)?)?;
    let image = program.with_runtime(|runtime| image(runtime))?;
    Ok(Compiled { program, image })
}

impl<I> Compiled<I> {
    fn shown(&mut self, run: impl FnOnce(&mut Self) -> Outcome) -> (bool, String) {
        let outcome = run(self);
        self.program.shown(&outcome)
    }
}

impl Compiled<generated::Image> {
    fn run(&mut self, engine: Engine, path: &str, source: &str) -> Outcome {
        match engine {
            Engine::Interpreter => self.program.interpret("lex_scalars", vec![V::str(path), V::str(source)]),
            Engine::Native => self.program.native("lex_scalars", true, |runtime| {
                generated::xsh_lex_scalars(runtime, &self.image, path, source).map(|value| value.into_v(&self.image))
            }),
        }
    }
}

impl Compiled<generated_inventory::Image> {
    fn run(&mut self, engine: Engine, document: &V) -> Outcome {
        match engine {
            Engine::Interpreter => self.program.interpret("parse_repository", vec![document.clone()]),
            Engine::Native => self.program.native("parse_repository", true, |runtime| {
                generated_inventory::xsh_parse_repository(runtime, &self.image, document.borrow()).map(|value| value.into_v(&self.image))
            }),
        }
    }
}

fn run_case(
    Compiled { program, image }: &mut Compiled<generated_cases::Image>,
    engine: Engine,
    case: &Case<generated_cases::Image>,
    number: i64,
    text: &str,
) -> Outcome {
    match engine {
        Engine::Interpreter => program.interpret(case.name, vec![V::int(number), V::str(text)]),
        Engine::Native => program.native(case.name, case.fallible, |runtime| (case.run)(runtime, image, number, text)),
    }
}

fn read(path: &str) -> Result<String, String> { std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}")) }

/// Compares whole results: values, errors, payloads, spans and tracebacks.
#[derive(Default)]
struct Comparison { inputs: usize, failures: usize, differences: usize }

impl Comparison {
    fn record(&mut self, input: &str, mut run: impl FnMut(Engine) -> (bool, String)) {
        let ((failed, expected), (_, actual)) = (run(Engine::Interpreter), run(Engine::Native));
        self.failures += usize::from(failed);
        self.check(input, &expected, &actual);
    }

    fn check(&mut self, input: &str, expected: &str, actual: &str) {
        self.inputs += 1;
        if expected != actual {
            self.differences += 1;
            println!("{input:.200} differs\n  interpreter: {expected:.2000}\n  native: {actual:.2000}");
        }
    }

    fn finish(self) -> Result<(), String> {
        println!("{} inputs, {} of them fail, {} differ", self.inputs, self.failures, self.differences);
        if self.differences == 0 { Ok(()) } else { Err("the engines differ".into()) }
    }
}

/// The names of the functions of a module that are cases.
fn case_names(source: &str) -> Vec<String> {
    source.lines()
        .filter_map(|line| line.strip_prefix("pure ").or(line.strip_prefix("proc ")))
        .filter(|line| line.starts_with("case_"))
        .filter_map(|line| line.split_once('('))
        .map(|(name, _)| name.to_owned())
        .collect()
}

/// Translates each case on its own, then those that the translator covers together.
fn translate_cases(path: &str) -> Result<(String, Vec<String>), String> {
    let source = read(path)?;
    let program = Program::load(path, &source)?;
    let mut covered = Vec::new();
    let mut refusals = Vec::new();
    for name in case_names(&source) {
        let roots = [name];
        match translate::translate(&program.read()?, &roots, &[]) {
            Ok(_) => covered.extend(roots),
            Err(refusal) => refusals.push(refusal),
        }
    }
    Ok((translate::translate(&program.read()?, &covered, &covered)?, refusals))
}

fn translate_function(path: &str, function: &str) -> Result<String, String> {
    let roots = [function.to_owned()];
    translate::translate(&Program::load(path, &read(path)?)?.read()?, &roots, &[])
}

fn compare_cases(path: &str, comparison: &mut Comparison) -> Result<(), String> {
    let mut cases = load(path, generated_cases::Image::new)?;
    let long = "a".repeat(5000);
    for case in generated_cases::CASES {
        for number in [-1, 0, 1, 2, 3, 7, i64::MAX] {
            for text in ["", "ab", "a,b,,é", &long] {
                let input = format!("{}({number}, {:.8?})", case.name, text);
                comparison.record(&input, |engine| cases.shown(|cases| run_case(cases, engine, case, number, text)));
            }
        }
    }
    Ok(())
}

/// Stops an endless loop of each engine. Where in the loop the stop lands is a matter of time, so spans are not compared.
fn compare_interruptions(comparison: &mut Comparison) -> Result<(), String> {
    let case = generated_cases::CASES.iter().find(|case| case.name == "case_spin").ok_or("no case_spin")?;
    for by in [Interruption::Deadline, Interruption::Signal] {
        let stop = |engine| {
            let mut cases = load(CASES, generated_cases::Image::new)?;
            let start = Instant::now();
            let stop = cases.program.interrupt(by, Duration::from_millis(50));
            let stopped = run_case(&mut cases, engine, case, 0, "spin");
            drop(stop);
            let Err(error) = stopped else { return Err(format!("{by:?} did not stop {engine:?}")) };
            println!("{by:?} stops {engine:?} after {} ms", start.elapsed().as_millis());
            Ok(format!("{}: {} {:?}", error.kind, error.message, error.abort))
        };
        comparison.check(&format!("{by:?}"), &stop(Engine::Interpreter)?, &stop(Engine::Native)?);
    }
    Ok(())
}

fn compare(paths: &[String]) -> Result<(), String> {
    let (cases, refusals) = translate_cases(CASES)?;
    if !refusals.is_empty() { return Err(refusals.join("\n")); }
    for (name, translated, committed) in [
        ("lex_scalars", translate_function(LEX, "lex_scalars")?, include_str!("generated.rs")),
        ("parse_repository", translate_function(INVENTORY, "parse_repository")?, include_str!("generated_inventory.rs")),
        ("the cases", cases, include_str!("generated_cases.rs")),
    ] {
        if translated != committed { return Err(format!("the committed translation of {name} is out of date")); }
    }
    for (source, construct) in REFUSED {
        let refusal = Program::load("refused.xsh", source)
            .and_then(|program| {
                let roots = ["f".to_owned()];
                translate::translate(&program.read()?, &roots, &[])
            });
        if !refusal.as_ref().is_err_and(|refusal| refusal.contains(construct)) {
            return Err(format!("{source}\nis not refused for {construct}: {refusal:?}"));
        }
    }
    let mut comparison = Comparison::default();
    compare_cases(CASES, &mut comparison)?;
    compare_interruptions(&mut comparison)?;
    let mut inventory = load(INVENTORY, generated_inventory::Image::new)?;
    for document in ["null", "[]", "{}"] {
        let value = V::json(document)?;
        comparison.record(document, |engine| inventory.shown(|inventory| inventory.run(engine, &value)));
    }
    for (from, to) in EDITS {
        if !DOCUMENT.contains(from) { return Err(format!("no {from} in the document")); }
        let value = V::json(&DOCUMENT.replacen(from, to, 1))?;
        comparison.record(&format!("{from} as {to}"), |engine| inventory.shown(|inventory| inventory.run(engine, &value)));
    }
    let mut lex = load(LEX, generated::Image::new)?;
    let raw = format!("r{}\"", "#".repeat(256));
    for text in TEXTS.into_iter().chain([raw.as_str()]) {
        comparison.record(text, |engine| lex.shown(|lex| lex.run(engine, "input.rs", text)));
    }
    for path in paths {
        let source = read(path)?;
        if path.ends_with(".json") {
            let value = V::json(&source)?;
            comparison.record(path, |engine| inventory.shown(|inventory| inventory.run(engine, &value)));
        } else {
            comparison.record(path, |engine| lex.shown(|lex| lex.run(engine, path, &source)));
        }
    }
    comparison.finish()
}

/// Times the engine alone: inputs are read and decoded before the clock starts.
fn measure(engine: Engine, repeat: usize, paths: &[String]) -> Result<(), String> {
    let mut lex = load(LEX, generated::Image::new)?;
    let mut inventory = load(INVENTORY, generated_inventory::Image::new)?;
    let mut sources = Vec::new();
    let mut documents = Vec::new();
    for path in paths {
        let source = read(path)?;
        if path.ends_with(".json") { documents.push((path, V::json(&source)?)); } else { sources.push((path, source)); }
    }
    let start = Instant::now();
    for _ in 0..repeat {
        for (path, source) in &sources {
            std::hint::black_box(lex.run(engine, path, source)).map_err(|error| format!("{path}: {error:?}"))?;
        }
        for (path, document) in &documents {
            std::hint::black_box(inventory.run(engine, document)).map_err(|error| format!("{path}: {error:?}"))?;
        }
    }
    let elapsed = start.elapsed().as_micros();
    println!("{elapsed} us");
    #[cfg(target_os = "linux")]
    if let Some(peak) = read("/proc/self/status")?.lines().find_map(|line| line.strip_prefix("VmHWM:")) {
        println!("peak {}", peak.trim());
    }
    Ok(())
}

fn run(arguments: &[String]) -> Result<(), String> {
    match arguments {
        [command, script, directory] if command == "emit-program" => program::emit(script, std::path::Path::new(directory)),
        [command] if command == "seal-native-runtime" => program::seal(),
        [command, directory] if command == "probe-native-runtime" => program::probe(std::path::Path::new(directory)),
        [command, script, output] if command == "build-program" => program::build(script, std::path::Path::new(output)),
        [command, module, function] if command == "translate" => {
            print!("{}", translate_function(module, function)?);
            Ok(())
        }
        [command, module] if command == "translate-cases" => {
            let (code, refusals) = translate_cases(module)?;
            print!("{code}");
            for refusal in refusals { eprintln!("{refusal}"); }
            Ok(())
        }
        [command, module] if command == "compare-cases" => {
            let mut comparison = Comparison::default();
            compare_cases(module, &mut comparison)?;
            comparison.finish()
        }
        [command, paths @ ..] if command == "compare" => compare(paths),
        [command, engine, repeat, paths @ ..] if command == "run" => {
            let repeat = repeat.parse().map_err(|_| format!("not a count: {repeat}"))?;
            measure(Engine::parse(engine)?, repeat, paths)
        }
        _ => Err("usage: native-lex run ENGINE COUNT FILE.. | compare FILE.. | compare-cases MODULE \
            | translate MODULE FUNCTION | translate-cases MODULE".into()),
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
