//! Runs XSH programs in the interpreter and as code translated from their verified IR.

#[allow(unused)]
mod generated;
#[allow(unused)]
mod generated_cases;
#[allow(unused)]
mod generated_cases_hybrid;
#[allow(unused)]
mod generated_inventory;
mod translate;

use std::fmt::Write as _;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use xsh::native_lex::read::Function;
use xsh::native_lex::{Interruption, Native, Program, RuntimeError, V};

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

/// Sqlite constructs that the translator must refuse, even with a handle parameter.
const SQLITE_REFUSED: [(&str, &str); 2] = [
    ("use sqlite\nproc f() [fs] -> Result[SqliteDb, Error] { sqlite.memory() }", "a sqlite connection opened in compiled code"),
    ("use sqlite\nproc f(path: Path) [fs] -> Result[SqliteDb, Error] { sqlite.open(path) }", "a sqlite connection opened in compiled code"),
];

/// Functions that the translator must refuse, and what it must name.
const REFUSED: [(&str, &str); 14] = [
    ("var counter: UInt = 0\nproc f() -> UInt { counter }", "captured variable counter of UInt"),
    ("pure f(n: UInt) -> Int { n - 1 }", "a parameter of UInt"),
    ("pure g(n: UInt) -> Int { n }\npure f(n: Int) -> Int { g(n) }", "an argument Int for a parameter UInt"),
    ("pure f(n: Int) -> UInt { n }", "a UInt result"),
    ("type P = {x: UInt}\npure f(n: Int) -> Int { let p: P = {x: n}; p.x }", "UInt inside another value"),
    ("pure f(n: Int) -> Int { let all: List[UInt] = [n]; all[0] }", "UInt inside another value"),
    ("pure f(...rest: List[Int]) -> Int { rest.len() }", "rest parameter"),
    ("proc f() [fs, error] -> Result[Int] { let root = fs.open_root(p\"/\")?; Ok(1) }", "ExprModuleCall[fs.open_root]"),
    ("proc f() [time, error] -> Result[Int] { let value = time.now()?; Ok(value) }", "ExprModuleCall[time.now]"),
    ("pure f(file: FsFile) -> Int { 0 }", "a parameter of FsFile"),
    ("pure f(files: List[FsFile]) -> Int { files.len() }", "a parameter of FsFile"),
    ("proc f() [fs, error] -> Result[Int] { let file = fs.open_file(p\"/x\")?; Ok(1) }", "a result of FsFile"),
    ("type Narrow = {a: Int}\npure f(left: Narrow, right: Narrow) -> Narrow { {...left, a: 4, ...right, a: 9} }", "a second record spread"),
    ("type Narrow = {a: Int}\npure f(row: Narrow) -> Narrow { {a: 4, ...row} }", "a record spread after a field"),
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

/// The compiled function of that name.
fn native<I>(natives: &'static [Native<I>], name: &str) -> &'static Native<I> {
    natives.iter().find(|native| native.name == name).unwrap_or_else(|| panic!("{name} is not compiled"))
}

impl Compiled<generated::Image> {
    fn run(&mut self, engine: Engine, path: &str, source: &str) -> Outcome {
        match engine {
            Engine::Interpreter => self.program.interpret("lex_scalars", vec![V::str(path), V::str(source)]),
            Engine::Native => self.program.native(native(generated::NATIVE, "lex_scalars"), &self.image, &[V::str(path), V::str(source)]),
        }
    }
}

impl Compiled<generated_inventory::Image> {
    fn run(&mut self, engine: Engine, document: &V) -> Outcome {
        match engine {
            Engine::Interpreter => self.program.interpret("parse_repository", vec![document.clone()]),
            Engine::Native => {
                self.program.native(native(generated_inventory::NATIVE, "parse_repository"), &self.image, std::slice::from_ref(document))
            }
        }
    }
}

fn is_sqlite_case(name: &str) -> bool {
    name.starts_with("case_sqlite_") || name.starts_with("case_hybrid_sqlite_")
}

fn is_hv_case(name: &str) -> bool {
    name.starts_with("case_hv_") || name.starts_with("case_hybrid_hv_")
}

fn is_handle_case(name: &str) -> bool {
    name.starts_with("case_handle_") || name.starts_with("case_hybrid_handle_")
}

/// The VM and vCPU handles the interpreted fixture created, or the refusal it
/// met off Apple Silicon.
fn hv_fixture(program: &mut Program) -> Result<(i64, i64), RuntimeError> {
    let value = program.interpret("hv_guest_fixture", Vec::new())?;
    match xsh::native_lex::unwrap(value) {
        Ok(value) => {
            let borrowed = value.borrow();
            let vm = borrowed.field_entry("vm").map(|field| field.int());
            let vcpu = borrowed.field_entry("vcpu").map(|field| field.int());
            match (vm, vcpu) {
                (Some(vm), Some(vcpu)) => Ok((vm, vcpu)),
                _ => Err(RuntimeError::new("hv-fixture", "the fixture did not return vm and vcpu")),
            }
        }
        Err(exit) => Err(RuntimeError::new("hv-fixture", format!("{exit:?}"))),
    }
}

/// A fresh in-memory sqlite handle, opened by the interpreted fixture of the cases module.
fn sqlite_fixture(program: &mut Program) -> Result<V, RuntimeError> {
    let value = program.interpret("sqlite_fixture", Vec::new())?;
    match xsh::native_lex::unwrap(value) {
        Ok(value) => Ok(value),
        Err(exit) => Err(RuntimeError::new("sqlite-fixture", format!("{exit:?}"))),
    }
}

/// A fresh rooted temporary directory, opened by the interpreted fixture of the cases module.
fn handle_fixture(program: &mut Program) -> Result<V, RuntimeError> {
    let value = program.interpret("handle_fixture", Vec::new())?;
    match xsh::native_lex::unwrap(value) {
        Ok(value) => Ok(value),
        Err(exit) => Err(RuntimeError::new("handle-fixture", format!("{exit:?}"))),
    }
}

fn run_case<I>(
    Compiled { program, image }: &mut Compiled<I>,
    engine: Engine,
    case: &Native<I>,
    number: i64,
    text: &str,
) -> Outcome {
    if is_sqlite_case(&case.name) {
        let fixture = sqlite_fixture(program)?;
        let arguments = [fixture, V::int(number), V::str(text)];
        return match engine {
            Engine::Interpreter => program.interpret(case.name, arguments.to_vec()),
            Engine::Native => program.native(case, image, &arguments),
        };
    }
    if is_hv_case(&case.name) {
        let (vm, vcpu) = hv_fixture(program)?;
        let arguments = [V::int(vm), V::int(vcpu), V::int(number), V::str(text)];
        return match engine {
            Engine::Interpreter => program.interpret(case.name, arguments.to_vec()),
            Engine::Native => program.native(case, image, &arguments),
        };
    }
    if is_handle_case(&case.name) {
        let fixture = handle_fixture(program)?;
        let arguments = [fixture, V::int(number), V::str(text)];
        return match engine {
            Engine::Interpreter => program.interpret(case.name, arguments.to_vec()),
            Engine::Native => program.native(case, image, &arguments),
        };
    }
    match engine {
        Engine::Interpreter => program.interpret(case.name, vec![V::int(number), V::str(text)]),
        Engine::Native => program.native(case, image, &[V::int(number), V::str(text)]),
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

fn is_case(name: &str) -> bool { name.starts_with("case_") }

fn compiled_cases<I>(natives: &'static [Native<I>]) -> impl Iterator<Item = &'static Native<I>> {
    natives.iter().filter(|native| is_case(native.name))
}

/// Translates the functions of a module that `root` names, with those they call, and says why it refuses a root.
fn translate_roots_with(path: &str, source: &str, root: impl Fn(&str) -> bool, hybrid: bool) -> Result<(String, Vec<String>), String> {
    let functions = Program::load(path, source)?.read()?;
    let roots: Vec<usize> = functions.iter().filter(|function| root(&function.name)).map(|function| function.index).collect();
    if roots.is_empty() { return Err(format!("{path} has no such function")); }
    let wanted = translate::reachable(&functions, &roots);
    let translation = if hybrid { translate::translate_hybrid(&functions, &wanted)? } else { translate::translate(&functions, &wanted)? };
    let refusals = translation.refusals.into_iter()
        .filter(|(index, _)| roots.contains(index))
        .map(|(index, construct)| format!("{}: not covered: {construct}", functions[index].name))
        .collect();
    Ok((translation.code, refusals))
}

fn translate_roots(path: &str, source: &str, root: impl Fn(&str) -> bool) -> Result<(String, Vec<String>), String> {
    translate_roots_with(path, source, root, false)
}

fn translate_cases(path: &str, hybrid: bool) -> Result<(String, Vec<String>), String> {
    translate_roots_with(path, &read(path)?, |name| is_case(name) || name.starts_with("probe_"), hybrid)
}

fn translate_function(path: &str, function: &str) -> Result<String, String> {
    let (code, refusals) = translate_roots(path, &read(path)?, |name| name == function)?;
    if refusals.is_empty() { Ok(code) } else { Err(refusals.join("\n")) }
}

enum CheckerObservation { Broad, Module }

/// Writes what the executable of a program is built from: its image, its sources and its compiled functions.
fn package(script: &str, directory: &str, hybrid: bool, checker_phases: Option<CheckerObservation>) -> Result<(), String> {
    let (package, checker_receipt) = if let Some(observation) = checker_phases {
        if std::fs::read_dir(directory).map_err(|error| format!("{directory}: {error}"))?.next().is_some() {
            return Err(format!("{directory}: checker phase observation requires an empty package directory"));
        }
        let (package, receipt, name) = match observation {
            CheckerObservation::Broad => {
                let (package, receipt) = xsh::native_program::package_with_checker_phases(script)?;
                (package, receipt, "checker-phases.json")
            }
            CheckerObservation::Module => {
                let (package, receipt) = xsh::native_program::package_with_checker_module_phases(script)?;
                (package, receipt, "checker-module-phases.json")
            }
        };
        (package, Some((receipt, name)))
    } else {
        (xsh::native_program::package(script)?, None)
    };
    let every: Vec<usize> = (0..package.functions.len()).collect();
    let translation = if hybrid {
        translate::translate_hybrid(&package.functions, &every)?
    } else {
        translate::translate(&package.functions, &every)?
    };
    let groups: Vec<(usize, &[xsh::native_lex::Boundary])> = translation.boundaries.iter()
        .map(|(caller, boundaries)| (*caller, boundaries.as_slice()))
        .collect();
    xsh::native_lex::verify_boundaries(&package.functions, &groups)?;
    let fallback_groups: Vec<(usize, &[xsh::native_lex::Boundary])> = translation.fallbacks.iter()
        .map(|(caller, fallbacks)| (*caller, fallbacks.as_slice()))
        .collect();
    xsh::native_lex::verify_boundaries(&package.functions, &fallback_groups)?;
    for (index, construct) in &translation.refusals {
        println!("interpreted: {}: {construct}", package.functions[*index].name);
    }
    if translation.covered == 0 { return Err(format!("{script}: no function can be compiled")); }
    println!("compiled: {} of {} functions", translation.covered, package.functions.len());
    if hybrid {
        let sites: usize = translation.boundaries.iter().map(|(_, boundaries)| boundaries.len()).sum::<usize>()
            + translation.fallbacks.iter().map(|(_, fallbacks)| fallbacks.len()).sum::<usize>();
        let callers: std::collections::BTreeSet<usize> = translation.boundaries.iter().map(|(caller, _)| *caller)
            .chain(translation.fallbacks.iter().map(|(caller, _)| *caller)).collect();
        println!("boundaries: {sites} sites in {} functions", callers.len());
    }
    let mut code = translation.code;
    let _ = writeln!(code, "\npub const EMBEDDED_IMAGE_DIGEST: [u8; 32] = {:?};", blake3::hash(&package.image).as_bytes());
    let _ = writeln!(code, "pub const EMBEDDED_PROOF_DIGEST: [u8; 32] = {:?};", blake3::hash(&package.proof).as_bytes());
    let _ = writeln!(code, "pub const EMBEDDED_PROOF_IDENTITY: Option<&str> = {:?};", package.proof_identity.as_deref());
    for (name, bytes) in [("image", &package.image[..]), ("proof", &package.proof), ("sources", &package.sources), ("compiled.rs", code.as_bytes())] {
        let path = std::path::Path::new(directory).join(name);
        std::fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    if let Some((receipt, name)) = checker_receipt {
        use std::io::Write;
        let path = std::path::Path::new(directory).join(name);
        let receipt = receipt.receipt(code.as_bytes())?;
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        file.write_all(&receipt).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

/// One `pure` or `proc` site of an `xsht profile --json` report: the definition it names and its exclusive time.
struct SiteRecord { name: String, file: String, start: usize, exclusive_ns: u64, calls: u64 }

/// The profile-weighted coverage of a program: what compiles, how much profiled exclusive time
/// that is, and which constructs hold back the uncovered time.
struct Analysis {
    names: Vec<String>,
    blockers: Vec<Option<Vec<String>>>,
    profiled_exclusive: Vec<u64>,
    profiled_calls: Vec<u64>,
    covered_functions: usize,
    total_exclusive: u64,
    covered_exclusive: u64,
    unmatched_sites: usize,
    unmatched_exclusive: u64,
    weights: Vec<(String, u64, usize)>,
    steps: Vec<(String, u64, usize, u64)>,
    hotspots: Vec<usize>,
}

fn share(part: u64, whole: u64) -> f64 { if whole == 0 { 0.0 } else { part as f64 / whole as f64 } }

fn seconds(ns: u64) -> f64 { ns as f64 / 1e9 }

fn canonical(name: &str) -> String {
    std::fs::canonicalize(name).map(|path| path.to_string_lossy().into_owned()).unwrap_or_else(|_| name.to_string())
}

fn escaped(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if (other as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", other as u32)),
            other => out.push(other),
        }
    }
    out
}

/// The `pure` and `proc` sites of a profile report. A site without a definition keeps a start no
/// function has, so it is counted as unmatched.
fn read_sites(text: &str) -> Result<Vec<SiteRecord>, String> {
    let document = V::json(text)?;
    let root = document.borrow();
    let sites = root.field_entry("sites").ok_or("the profile has no sites")?;
    let mut records = Vec::new();
    for at in 0..sites.count() {
        let Some(site) = sites.get(at) else { continue };
        let kind = site.field_entry("kind").map(|kind| kind.text()).unwrap_or("");
        if kind != "pure" && kind != "proc" {
            continue;
        }
        let exclusive_ns = site.field_entry("exclusive_ns").map_or(0, |value| value.int().max(0) as u64);
        let calls = site.field_entry("calls").map_or(0, |value| value.int().max(0) as u64);
        let name = site.field_entry("name").map(|name| name.text().to_string()).unwrap_or_default();
        let (file, start) = match site.field_entry("definition_span") {
            Some(span) if !span.is_null() => (
                span.field_entry("file").map(|file| file.text().to_string()).unwrap_or_default(),
                span.field_entry("start").map_or(usize::MAX, |value| value.int().max(0) as usize),
            ),
            _ => (String::new(), usize::MAX),
        };
        records.push(SiteRecord { name, file, start, exclusive_ns, calls });
    }
    Ok(records)
}

/// Matches profile sites to functions by definition span, sums each function's exclusive time,
/// weights the refusal constructs by the time of the functions they block, and ranks the
/// constructs by the time admitting each alone would unlock.
fn analyze(functions: &[Function], blockers: Vec<Option<Vec<String>>>, covered_functions: usize, sites: &[SiteRecord], top: usize) -> Analysis {
    let mut by_span: std::collections::HashMap<(String, usize), usize> = std::collections::HashMap::new();
    let mut by_start: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    for (position, function) in functions.iter().enumerate() {
        if let Some((file, start, _)) = &function.definition {
            by_span.insert((canonical(file), *start), position);
            by_start.entry(*start).or_default().push(position);
        }
    }
    let mut profiled_exclusive = vec![0u64; functions.len()];
    let mut profiled_calls = vec![0u64; functions.len()];
    let mut total_exclusive = 0u64;
    let mut unmatched_exclusive = 0u64;
    let mut unmatched_sites = 0usize;
    for site in sites {
        total_exclusive += site.exclusive_ns;
        let mut found = by_span.get(&(canonical(&site.file), site.start)).copied();
        if found.is_none() && site.start != usize::MAX && let Some(candidates) = by_start.get(&site.start) {
            let suffix = |left: &str, right: &str| left == right || left.ends_with(&format!("/{right}")) || right.ends_with(&format!("/{left}"));
            found = candidates.iter().copied().find(|position| {
                let own = &functions[*position];
                let own_file = own.definition.as_ref().map(|(file, _, _)| file.as_str()).unwrap_or("");
                suffix(&site.file, own_file) || own.name == site.name || own.name.ends_with(&format!(".{}", site.name))
            });
            if found.is_none() && candidates.len() == 1 {
                found = Some(candidates[0]);
            }
        }
        match found {
            Some(position) => {
                profiled_exclusive[position] += site.exclusive_ns;
                profiled_calls[position] += site.calls;
            }
            None => {
                unmatched_exclusive += site.exclusive_ns;
                unmatched_sites += 1;
            }
        }
    }
    let covered_exclusive: u64 = (0..functions.len())
        .filter(|position| blockers[*position].is_none())
        .map(|position| profiled_exclusive[position])
        .sum();
    let mut weights: Vec<(String, u64, usize)> = Vec::new();
    for position in 0..functions.len() {
        let Some(constructs) = &blockers[position] else { continue };
        for construct in constructs {
            match weights.iter_mut().find(|known| known.0 == *construct) {
                Some(known) => {
                    known.1 += profiled_exclusive[position];
                    known.2 += 1;
                }
                None => weights.push((construct.clone(), profiled_exclusive[position], 1)),
            }
        }
    }
    weights.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
    let mut remaining: Vec<usize> = (0..functions.len()).filter(|position| blockers[*position].is_some()).collect();
    let mut admitted: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut unlocked_total = 0u64;
    let mut steps: Vec<(String, u64, usize, u64)> = Vec::new();
    loop {
        let mut candidates: std::collections::HashMap<String, (u64, usize)> = std::collections::HashMap::new();
        for position in &remaining {
            let constructs = blockers[*position].as_ref().expect("a remaining function is refused");
            let mut pending = constructs.iter().filter(|construct| !admitted.contains(*construct));
            let Some(first) = pending.next() else { continue };
            if pending.next().is_some() {
                continue;
            }
            let entry = candidates.entry(first.clone()).or_default();
            entry.0 += profiled_exclusive[*position];
            entry.1 += 1;
        }
        let Some((construct, (ns, count))) = candidates
            .into_iter()
            .max_by(|left, right| left.1.0.cmp(&right.1.0).then(left.1.1.cmp(&right.1.1)).then(right.0.cmp(&left.0)))
        else {
            break;
        };
        unlocked_total += ns;
        admitted.insert(construct.clone());
        remaining.retain(|position| {
            blockers[*position].as_ref().is_some_and(|constructs| constructs.iter().any(|construct| !admitted.contains(construct)))
        });
        steps.push((construct, ns, count, unlocked_total));
    }
    let mut hotspots: Vec<usize> = (0..functions.len())
        .filter(|position| blockers[*position].is_some() && profiled_exclusive[*position] > 0)
        .collect();
    hotspots.sort_by(|left, right| {
        profiled_exclusive[*right].cmp(&profiled_exclusive[*left]).then(functions[*left].name.cmp(&functions[*right].name))
    });
    hotspots.truncate(top);
    Analysis {
        names: functions.iter().map(|function| function.name.clone()).collect(),
        blockers,
        profiled_exclusive,
        profiled_calls,
        covered_functions,
        total_exclusive,
        covered_exclusive,
        unmatched_sites,
        unmatched_exclusive,
        weights,
        steps,
        hotspots,
    }
}

fn render_json(analysis: &Analysis) -> String {
    let total_functions = analysis.names.len();
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"format\": \"xsh-native-coverage/1\",\n");
    let _ = writeln!(out, "  \"functions\": {{\"total\": {total_functions}, \"covered\": {}, \"ratio\": {:.6}}},", analysis.covered_functions, share(analysis.covered_functions as u64, total_functions as u64));
    let _ = writeln!(out, "  \"exclusive\": {{\"total_ns\": {}, \"covered_ns\": {}, \"ratio\": {:.6}}},", analysis.total_exclusive, analysis.covered_exclusive, share(analysis.covered_exclusive, analysis.total_exclusive));
    let _ = writeln!(out, "  \"unmatched\": {{\"sites\": {}, \"exclusive_ns\": {}}},", analysis.unmatched_sites, analysis.unmatched_exclusive);
    out.push_str("  \"hotspots\": [\n");
    for (at, index) in analysis.hotspots.iter().enumerate() {
        let list: Vec<String> = analysis.blockers[*index].as_ref().expect("an uncovered function is refused").iter().map(|construct| format!("\"{}\"", escaped(construct))).collect();
        let _ = writeln!(
            out,
            "    {{\"name\": \"{}\", \"exclusive_ns\": {}, \"share\": {:.6}, \"calls\": {}, \"blockers\": [{}]}}{}",
            escaped(&analysis.names[*index]), analysis.profiled_exclusive[*index], share(analysis.profiled_exclusive[*index], analysis.total_exclusive), analysis.profiled_calls[*index], list.join(", "), if at + 1 == analysis.hotspots.len() { "" } else { "," }
        );
    }
    out.push_str("  ],\n  \"constructs\": [\n");
    for (at, (construct, ns, count)) in analysis.weights.iter().enumerate() {
        let _ = writeln!(
            out,
            "    {{\"construct\": \"{}\", \"exclusive_ns\": {ns}, \"share\": {:.6}, \"functions\": {count}}}{}",
            escaped(construct), share(*ns, analysis.total_exclusive), if at + 1 == analysis.weights.len() { "" } else { "," }
        );
    }
    out.push_str("  ],\n  \"unlock\": [\n");
    for (at, (construct, ns, count, cumulative)) in analysis.steps.iter().enumerate() {
        let _ = writeln!(
            out,
            "    {{\"construct\": \"{}\", \"unlocked_ns\": {ns}, \"functions\": {count}, \"cumulative_ns\": {cumulative}, \"cumulative_share\": {:.6}}}{}",
            escaped(construct), share(*cumulative, analysis.total_exclusive), if at + 1 == analysis.steps.len() { "" } else { "," }
        );
    }
    out.push_str("  ]\n}\n");
    out
}

fn render_text(analysis: &Analysis) -> String {
    let total_functions = analysis.names.len();
    let mut out = String::new();
    let _ = writeln!(out, "functions: covered {} of {total_functions} ({:.1}%)", analysis.covered_functions, 100.0 * share(analysis.covered_functions as u64, total_functions as u64));
    let _ = writeln!(out, "profile-weighted exclusive: {:.2} s of {:.2} s ({:.2}%) in covered functions", seconds(analysis.covered_exclusive), seconds(analysis.total_exclusive), 100.0 * share(analysis.covered_exclusive, analysis.total_exclusive));
    if analysis.unmatched_sites > 0 {
        let _ = writeln!(out, "unmatched sites: {} ({:.2} s of {:.2} s)", analysis.unmatched_sites, seconds(analysis.unmatched_exclusive), seconds(analysis.total_exclusive));
    }
    let _ = writeln!(out, "top uncovered functions by exclusive time (shown {} of {}):", analysis.hotspots.len(), total_functions - analysis.covered_functions);
    for index in &analysis.hotspots {
        let ns = analysis.profiled_exclusive[*index];
        let _ = writeln!(
            out, "  {:>7.2} s {:>5.1}%  {:<34} {}",
            seconds(ns), 100.0 * share(ns, analysis.total_exclusive), analysis.names[*index],
            analysis.blockers[*index].as_ref().map(|constructs| constructs.join(", ")).unwrap_or_default()
        );
    }
    let _ = writeln!(out, "constructs by exclusive time of uncovered functions:");
    for (construct, ns, count) in &analysis.weights {
        let _ = writeln!(out, "  {:>7.2} s {:>5.1}%  {:>4} fns  {}", seconds(*ns), 100.0 * share(*ns, analysis.total_exclusive), count, construct);
    }
    let _ = writeln!(out, "greedy unlock order (admit one construct at a time, always the most time it alone unlocks):");
    for (at, (construct, ns, count, cumulative)) in analysis.steps.iter().enumerate() {
        let _ = writeln!(
            out, "  {:>2}. +{:.2} s {:>4} fns  cumulative {:.1}%  {}",
            at + 1, seconds(*ns), count, 100.0 * share(*cumulative, analysis.total_exclusive), construct
        );
    }
    out
}

/// Profile-weighted coverage: the compiled function count, the share of profiled exclusive time
/// in compiled functions, and the constructs that block the hottest functions that do not
/// compile, weighted by the time they hold. The profile is an `xsht profile --json` report of
/// `script`; functions match their sites by definition span.
fn coverage(script: &str, profile_path: &str, top: usize, json: bool) -> Result<(), String> {
    let functions = xsh::native_program::functions_for_coverage(script)?;
    let every: Vec<usize> = (0..functions.len()).collect();
    let translation = translate::translate(&functions, &every)?;
    let mut blockers: Vec<Option<Vec<String>>> = vec![None; functions.len()];
    for (index, constructs) in translation.required {
        if let Some(slot) = blockers.get_mut(index) {
            *slot = Some(constructs);
        }
    }
    let sites = read_sites(&read(profile_path)?)?;
    let analysis = analyze(&functions, blockers, translation.covered, &sites, top);
    if json { print!("{}", render_json(&analysis)); } else { print!("{}", render_text(&analysis)); }
    Ok(())
}

/// Checks the coverage ranking on a small program with a synthetic profile.
fn check_coverage() -> Result<(), String> {
    let source = "pure leaf(n: Int) -> Int { n + 1 }\npure caller(n: Int) -> Int { leaf(n) }\npure bytes_param(b: Bytes) -> Int { 0 }\npure unsigned_param(n: UInt) -> Int { 0 }\npure bad_body(n: Int) -> Int { n.bit_and(3) }\npure uses_bad(n: Int) -> Int { bad_body(n) }\n";
    let functions = Program::load("coverage.xsh", source)?.read()?;
    let every: Vec<usize> = (0..functions.len()).collect();
    let translation = translate::translate(&functions, &every)?;
    if translation.covered != 3 {
        return Err(format!("coverage check: {} functions covered, expected 3: {:?}", translation.covered, translation.refusals));
    }
    let mut blockers: Vec<Option<Vec<String>>> = vec![None; functions.len()];
    for (index, constructs) in translation.required {
        if let Some(slot) = blockers.get_mut(index) {
            *slot = Some(constructs);
        }
    }
    let position = |name: &str| -> Result<usize, String> {
        functions.iter().position(|function| function.name == name).ok_or_else(|| format!("coverage check: no function {name}"))
    };
    let site = |name: &str, exclusive_ns: u64| -> Result<SiteRecord, String> {
        let function = &functions[position(name)?];
        let (file, start, _) = function.definition.clone().ok_or_else(|| format!("coverage check: {name} has no definition"))?;
        Ok(SiteRecord { name: name.into(), file, start, exclusive_ns, calls: 1 })
    };
    let mut sites = vec![
        site("leaf", 1_000)?,
        site("caller", 4_000)?,
        site("bytes_param", 20_000)?,
        site("unsigned_param", 9_000)?,
        site("bad_body", 30_000)?,
        site("uses_bad", 2_000)?,
    ];
    sites.push(SiteRecord { name: "ghost".into(), file: "ghost.xsh".into(), start: usize::MAX, exclusive_ns: 500, calls: 1 });
    let analysis = analyze(&functions, blockers, translation.covered, &sites, 10);
    let fail = |message: String| Err(format!("coverage check: {message}"));
    if analysis.total_exclusive != 66_500 || analysis.covered_exclusive != 25_000 {
        return fail(format!("exclusive time {} of {}, expected 25,000 of 66,500", analysis.covered_exclusive, analysis.total_exclusive));
    }
    if analysis.unmatched_sites != 1 || analysis.unmatched_exclusive != 500 {
        return fail(format!("unmatched {} sites with {} ns, expected 1 with 500 ns", analysis.unmatched_sites, analysis.unmatched_exclusive));
    }
    if analysis.hotspots != vec![position("bad_body")?, position("unsigned_param")?, position("uses_bad")?] {
        return fail(format!("hotspots {:?}, expected bad_body, unsigned_param, uses_bad", analysis.hotspots.iter().map(|index| &analysis.names[*index]).collect::<Vec<_>>()));
    }
    let names: Vec<&str> = analysis.steps.iter().map(|step| step.0.as_str()).collect();
    let bit_and = "method bit_and with 1 arguments on Int";
    if names != [bit_and, "a parameter of UInt"] {
        return fail(format!("unlock order {names:?}"));
    }
    if analysis.steps[0].1 != 32_000 || analysis.steps[0].2 != 2 || analysis.steps[0].3 != 32_000
        || analysis.steps[1].1 != 9_000 || analysis.steps[1].2 != 1 || analysis.steps[1].3 != 41_000
    {
        return fail(format!("unlock time {:?}", analysis.steps));
    }
    if analysis.weights.first().map(|known| (known.0.as_str(), known.1, known.2)) != Some((bit_and, 32_000, 2)) {
        return fail(format!("construct weights {:?}", analysis.weights));
    }
    if !render_json(&analysis).starts_with("{\n  \"format\": \"xsh-native-coverage/1\"") {
        return fail("the JSON report has no format header".into());
    }
    Ok(())
}

fn compare_cases_with<I>(
    path: &str,
    natives: &'static [Native<I>],
    image: fn(&xsh::native_lex::Runtime<'_>) -> Result<I, String>,
    comparison: &mut Comparison,
) -> Result<(), String> {
    let mut cases = load(path, image)?;
    let long = "a".repeat(5000);
    for case in compiled_cases(natives) {
        for number in [-1, 0, 1, 2, 3, 7, i64::MAX] {
            for text in ["", "ab", "a,b,,é", &long] {
                let input = format!("{}({number}, {:.8?})", case.name, text);
                comparison.record(&input, |engine| cases.shown(|cases| run_case(cases, engine, case, number, text)));
            }
        }
    }
    Ok(())
}

fn compare_cases(path: &str, hybrid: bool, comparison: &mut Comparison) -> Result<(), String> {
    if hybrid {
        compare_cases_with(path, generated_cases_hybrid::NATIVE, generated_cases_hybrid::Image::new, comparison)
    } else {
        compare_cases_with(path, generated_cases::NATIVE, generated_cases::Image::new, comparison)
    }
}

/// Stops an endless loop of each engine. Where in the loop the stop lands is a matter of time, so spans are not compared.
fn compare_interruptions(comparison: &mut Comparison) -> Result<(), String> {
    let case = compiled_cases(generated_cases::NATIVE).find(|case| case.name == "case_spin").ok_or("no case_spin")?;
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
    let (cases, refusals) = translate_cases(CASES, false)?;
    for refusal in &refusals {
        let name = refusal.split(':').next().unwrap_or("").trim();
        if !name.starts_with("case_hybrid_") {
            return Err(format!("the default translation refused {refusal}"));
        }
    }
    let (hybrid_cases, hybrid_refusals) = translate_cases(CASES, true)?;
    if !hybrid_refusals.is_empty() { return Err(hybrid_refusals.join("\n")); }
    let handle_case_entry = hybrid_cases.lines().find(|line| line.contains("name: \"case_hybrid_handle_boundary\""));
    if !handle_case_entry.is_some_and(|line| line.contains("boundaries: BOUNDARIES_")) {
        return Err("case_hybrid_handle_boundary did not compile with an interpreted boundary".into());
    }
    for helper in ["hybrid_handle_read", "hybrid_handle_pick", "hybrid_handle_present"] {
        if hybrid_cases.contains(&format!("name: {helper:?}")) {
            return Err(format!("{helper} compiled instead of crossing a boundary"));
        }
    }
    for (name, translated, committed) in [
        ("lex_scalars", translate_function(LEX, "lex_scalars")?, include_str!("generated.rs")),
        ("parse_repository", translate_function(INVENTORY, "parse_repository")?, include_str!("generated_inventory.rs")),
        ("the cases", cases, include_str!("generated_cases.rs")),
        ("the hybrid cases", hybrid_cases, include_str!("generated_cases_hybrid.rs")),
    ] {
        if translated != committed { return Err(format!("the committed translation of {name} is out of date")); }
    }
    // Long dynamic lists must not reintroduce a single fallible vec! aggregate.
    for (source, expected) in [
        ("pure f(n: Int) -> List[Int] { [] }", "V::empty_list()"),
        ("pure f(n: Int) -> List[Int] { [n, n, n, n] }", "V::list(vec!["),
        ("pure f(n: Int) -> List[Int] { [n, n + 1, n + 2, n + 3, n + 4] }", "let mut items = Vec::with_capacity(5);"),
        ("pure f(n: Int) -> List[Int] { [n + i for i in range(n)] }", "let mut items: Vec<i64> = Vec::new();"),
        ("pure f(n: Int) -> List[Int] { [n + i for i in range(n)] }", "rt.int_list(items)"),
        ("pure f(n: Int) -> List[Str] { [\"a\" for _ in range(n)] }", "V::list(items)"),
    ] {
        let (code, refusals) = translate_roots("list-emission.xsh", source, |name| name == "f")?;
        if !refusals.is_empty() || !code.contains(expected) {
            return Err(format!("unexpected list emission for {source}: {refusals:?}"));
        }
    }
    // A while loop reports its function's logical call site, which the entry and callers pass on.
    let (call_site_code, refusals) = translate_roots(
        "call-site.xsh",
        "pure spin(text: Str) -> Int {\n  var turn = 0\n  while text == \"spin\" { turn += 1 }\n  turn\n}\npure caller(text: Str) -> Int { spin(text) }\npure plain(n: Int) -> Int { n + 1 }\n",
        |name| name == "caller" || name == "plain",
    )?;
    for expected in [
        "fn xsh_0_spin(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite",
        "rt.poll_while(call_site, ",
        "fn xsh_1_caller(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite",
        "xsh_0_spin(rt, image, call_site.called_at(",
    ] {
        if !refusals.is_empty() || !call_site_code.contains(expected) {
            return Err(format!("unexpected call-site emission, missing {expected:?}: {refusals:?}"));
        }
    }
    if call_site_code.contains("fn xsh_2_plain(rt: &mut Runtime<'_>, image: &Image, call_site") {
        return Err("a function without a while loop or such a callee was given a call site".into());
    }
    for (source, construct) in REFUSED {
        let (_, refusals) = translate_roots("refused.xsh", source, |name| name == "f")?;
        if !refusals.iter().any(|refusal| refusal.contains(construct)) {
            return Err(format!("{source}\nis not refused for {construct}: {refusals:?}"));
        }
    }
    for (source, construct) in SQLITE_REFUSED {
        let (_, refusals) = translate_roots("sqlite-refused.xsh", source, |name| name == "f")?;
        if !refusals.iter().any(|refusal| refusal.contains(construct)) {
            return Err(format!("{source}\nis not refused for {construct}: {refusals:?}"));
        }
    }
    check_coverage()?;
    let functions = Program::load("hybrid.xsh", "pure bad(n: Int) -> Int { n.bit_and(3) }\npure caller(n: Int) -> Int { bad(n) }\n")?.read()?;
    let roots: Vec<usize> = functions.iter().filter(|function| function.name == "caller").map(|function| function.index).collect();
    let wanted = translate::reachable(&functions, &roots);
    let direct = translate::translate(&functions, &wanted)?;
    let bad = functions.iter().find(|function| function.name == "bad").map(|function| function.index).ok_or("no bad")?;
    if !direct.refusals.iter().any(|(index, construct)| *index == roots[0] && construct.contains("a call to bad, which is not covered")) {
        return Err(format!("the default translation did not refuse the caller: {:?}", direct.refusals));
    }
    let hybrid = translate::translate_hybrid(&functions, &wanted)?;
    if hybrid.covered != 1 || hybrid.refusals.iter().any(|(index, _)| *index == roots[0])
        || !hybrid.refusals.iter().any(|(index, _)| *index == bad)
        || hybrid.boundaries.len() != 1 || hybrid.boundaries[0].0 != roots[0] || hybrid.boundaries[0].1.len() != 1
        || hybrid.boundaries[0].1[0].target != bad
    {
        return Err(format!("unexpected hybrid admission: covered {} boundaries {:?} refusals {:?}", hybrid.covered, hybrid.boundaries.iter().map(|(caller, b)| (*caller, b.len())).collect::<Vec<_>>(), hybrid.refusals));
    }
    let groups: Vec<(usize, &[xsh::native_lex::Boundary])> = hybrid.boundaries.iter().map(|(caller, boundaries)| (*caller, boundaries.as_slice())).collect();
    xsh::native_lex::verify_boundaries(&functions, &groups)?;
    let (unpack_code, unpack_refusals) = translate_roots(
        "module-call.xsh",
        "pure f(n: Int) -> Result[Int] { let data = bytes.from_text(\"ab\"); Ok(bytes.unpack_be(data, 2, n)?) }\n",
        |name| name == "f",
    )?;
    if !unpack_refusals.is_empty() || !unpack_code.contains("rt.module_call(RuntimeOp::BytesUnpackBe") {
        return Err(format!("a pure module call was not admitted: {unpack_refusals:?}"));
    }
    let effectful_source = "proc f() [time, error] -> Result[Int] { let value = time.now()?; Ok(value) }\n";
    let (_, effectful_strict) = translate_roots("effectful.xsh", effectful_source, |name| name == "f")?;
    if !effectful_strict.iter().any(|refusal| refusal.contains("ExprModuleCall[time.now]")) {
        return Err(format!("a strict translation admitted an effectful module call: {effectful_strict:?}"));
    }
    let (effectful_hybrid, effectful_refusals) = translate_roots_with("effectful.xsh", effectful_source, |name| name == "f", true)?;
    if !effectful_refusals.is_empty() || !effectful_hybrid.contains("rt.module_call(RuntimeOp::TimeNow") {
        return Err(format!("hybrid translation refused a gated module call: {effectful_refusals:?}"));
    }
    // Every adopted module handle type crosses compiled parameters and results, and a handle
    // method, net.wait_any and its record result are admitted.
    let handle_source = "\
pure pass_root(root: FsRoot) -> FsRoot { root }
pure pass_connection(conn: TcpConnection) -> TcpConnection { conn }
pure pass_socket(sock: UdpSocket) -> UdpSocket { sock }
pure pass_listener(listener: TcpListener) -> TcpListener { listener }
proc close_listener(listener: TcpListener) [net, error] -> Result[Int, Error] {
  let _ = listener.close()?
  Ok(1)
}
proc wait_any(sock: UdpSocket, conn: TcpConnection) [net, error] -> Result[Int, Error] {
  let ready = net.wait_any(udp: [sock], tls_readable: [conn])?
  Ok(ready.udp_readable.len() + ready.readable.len())
}
";
    let (handle_code, handle_refusals) = translate_roots_with("handles-admitted.xsh", handle_source, |name| {
        name.starts_with("pass_") || name == "close_listener" || name == "wait_any"
    }, true)?;
    if !handle_refusals.is_empty()
        || !handle_code.contains("rt.module_call(RuntimeOp::NetSocketClose")
        || !handle_code.contains("rt.module_call(RuntimeOp::NetWaitAny")
    {
        return Err(format!("typed module handles were not admitted: {handle_refusals:?}"));
    }
    let captured = Program::load("captured-hybrid.xsh", "var counter = 0\nproc captured() [] -> Int { counter }\nproc caller() [] -> Int { captured() }\n")?.read()?;
    let captured_roots: Vec<usize> = captured.iter().filter(|function| function.name == "caller").map(|function| function.index).collect();
    let admitted = translate::translate_hybrid(&captured, &translate::reachable(&captured, &captured_roots))?;
    if admitted.covered != captured.len() || !admitted.boundaries.is_empty() || !admitted.refusals.is_empty()
        || !admitted.code.contains("rt.capture_int(")
    {
        return Err(format!("a captured callee was not compiled: covered {} boundaries {:?} refusals {:?}", admitted.covered, admitted.boundaries.len(), admitted.refusals));
    }
    // Interpreted mutation of a captured top-level binding is visible to compiled code at entry
    // and after compiled calls, and compiled writes are visible to interpreted code and later calls.
    let mut state = load(CASES, generated_cases_hybrid::Image::new)?;
    state.program.run_top_level()?;
    let read_probe = native(generated_cases_hybrid::NATIVE, "probe_capture_read");
    let write_probe = native(generated_cases_hybrid::NATIVE, "probe_capture_write");
    let roundtrip_probe = native(generated_cases_hybrid::NATIVE, "probe_capture_roundtrip");
    let int_of = |value: V| value.borrow().int();
    let shown_error = |error: RuntimeError| format!("{error:?}");
    let Compiled { program, image } = &mut state;
    let initial = int_of(program.native(read_probe, image, &[V::int(1)]).map_err(shown_error)?);
    if initial != 1 { return Err(format!("the compiled capture read returned {initial}, expected 1")); }
    let bumped = int_of(program.interpret("captured_add", vec![V::int(41)]).map_err(shown_error)?);
    if bumped != 41 { return Err(format!("the interpreted capture write returned {bumped}, expected 41")); }
    let seen = int_of(program.native(read_probe, image, &[V::int(1)]).map_err(shown_error)?);
    if seen != 42 { return Err(format!("compiled code read {seen} after interpreted code set the captured binding; expected 42")); }
    let interpreted = int_of(program.interpret("probe_capture_read", vec![V::int(1)]).map_err(shown_error)?);
    if interpreted != 42 { return Err(format!("interpreted code read {interpreted} after its own capture write, expected 42")); }
    let written = int_of(program.native(write_probe, image, &[V::int(55)]).map_err(shown_error)?);
    if written != 55 { return Err(format!("the compiled capture write returned {written}, expected 55")); }
    let seen_by_interpreter = int_of(program.interpret("probe_capture_read", vec![V::int(0)]).map_err(shown_error)?);
    if seen_by_interpreter != 55 { return Err(format!("interpreted code read {seen_by_interpreter} after compiled code set the captured binding; expected 55")); }
    let seen_by_compiled = int_of(program.native(read_probe, image, &[V::int(0)]).map_err(shown_error)?);
    if seen_by_compiled != 55 { return Err(format!("compiled code read {seen_by_compiled} after compiled code set the captured binding; expected 55")); }
    program.native(write_probe, image, &[V::int(10)]).map_err(shown_error)?;
    let delta = int_of(program.native(roundtrip_probe, image, &[V::int(5)]).map_err(shown_error)?);
    if delta != 5 { return Err(format!("compiled code read stale capture state across a compiled call: delta {delta}, expected 5")); }
    let after = int_of(program.native(read_probe, image, &[V::int(0)]).map_err(shown_error)?);
    if after != 15 { return Err(format!("compiled code read {after} after a compiled call changed the capture; expected 15")); }
    let row_read = native(generated_cases_hybrid::NATIVE, "probe_capture_row_read");
    let row_store = native(generated_cases_hybrid::NATIVE, "probe_capture_row_store");
    let items_add = native(generated_cases_hybrid::NATIVE, "probe_capture_items_add");
    let items_sum = native(generated_cases_hybrid::NATIVE, "probe_capture_items_sum");
    let check = |value: V, wanted: i64, what: &str| -> Result<(), String> {
        let value = value.borrow().int();
        if value != wanted { return Err(format!("{what} returned {value}, expected {wanted}")); }
        Ok(())
    };
    check(program.native(row_read, image, &[V::int(1)]).map_err(shown_error)?, 1, "the compiled record capture read")?;
    check(program.native(row_store, image, &[V::int(7)]).map_err(shown_error)?, 7, "the compiled record capture field store")?;
    check(program.interpret("probe_capture_row_read", vec![V::int(0)]).map_err(shown_error)?, 7, "an interpreted record capture read")?;
    check(program.native(row_read, image, &[V::int(0)]).map_err(shown_error)?, 7, "a compiled record capture read")?;
    check(program.interpret("probe_capture_row_store", vec![V::int(9)]).map_err(shown_error)?, 9, "the interpreted record capture field store")?;
    check(program.native(row_read, image, &[V::int(0)]).map_err(shown_error)?, 9, "a compiled read after an interpreted record store")?;
    check(program.native(items_add, image, &[V::int(5)]).map_err(shown_error)?, 1, "the compiled list capture push")?;
    check(program.interpret("probe_capture_items_sum", vec![V::int(0)]).map_err(shown_error)?, 1, "an interpreted list capture read")?;
    check(program.native(items_sum, image, &[V::int(0)]).map_err(shown_error)?, 1, "a compiled list capture read")?;
    check(program.interpret("probe_capture_items_add", vec![V::int(6)]).map_err(shown_error)?, 2, "the interpreted list capture push")?;
    check(program.native(items_sum, image, &[V::int(0)]).map_err(shown_error)?, 2, "a compiled read after an interpreted list push")?;
    check(program.native(items_add, image, &[V::int(7)]).map_err(shown_error)?, 3, "a second compiled list capture push")?;
    check(program.interpret("probe_capture_items_sum", vec![V::int(0)]).map_err(shown_error)?, 3, "an interpreted read after a compiled list push")?;
    // Module handles cross compiled and interpreted boundaries: the compiled case reads and
    // writes through the same FsRoot as its interpreted callees, and both engines agree.
    let handle_boundary = native(generated_cases_hybrid::NATIVE, "case_hybrid_handle_boundary");
    let expected = {
        let fixture = handle_fixture(program).map_err(shown_error)?;
        let outcome = program.interpret(handle_boundary.name, vec![fixture, V::int(2), V::str("ab")]);
        program.shown(&outcome)
    };
    let actual = {
        let fixture = handle_fixture(program).map_err(shown_error)?;
        let outcome = program.native(handle_boundary, image, &[fixture, V::int(2), V::str("ab")]);
        program.shown(&outcome)
    };
    if expected != actual {
        return Err(format!("the handle boundary differs: interpreter {expected:?}, compiled {actual:?}"));
    }
    if expected.0 { return Err(format!("the handle boundary case failed: {}", expected.1)); }
    // A value of another type passed to a handle parameter is rejected by the existing
    // boundary validation before the interpreted callee runs.
    match program.native(handle_boundary, image, &[V::int(0), V::int(1), V::str("ab")]) {
        Err(error) if error.kind == "type-error" && error.message.contains("lowered call expected FsRoot") => {}
        Ok(_) => return Err("a forged value crossed the handle boundary".into()),
        Err(error) => return Err(format!("a forged handle was not rejected at the boundary: {error:?}")),
    }
    // A handle another evaluator opened is rejected by the evaluator's ownership check.
    let mut foreign = Program::load("foreign-handle.xsh", "proc handle_fixture() [fs, error] -> Result[FsRoot, Error] { fs.tempdir() }")?;
    let foreign_fixture = handle_fixture(&mut foreign).map_err(shown_error)?;
    let outcome = program.native(handle_boundary, image, &[foreign_fixture, V::int(1), V::str("ab")]);
    let (failed, shown) = program.shown(&outcome);
    if !failed || !shown.contains("root handle is not active") {
        return Err(format!("a foreign handle was not rejected at the boundary: {shown}"));
    }
    let indirect = Program::load("indirect-hybrid.xsh", "pure target(n: Int) -> Int { n }\npure caller(n: Int) -> Int { let f: pure(n: Int) -> Int = target; f(n) }\n")?.read()?;
    let indirect_roots: Vec<usize> = indirect.iter().filter(|function| function.name == "caller").map(|function| function.index).collect();
    let indirect_refused = translate::translate_hybrid(&indirect, &translate::reachable(&indirect, &indirect_roots))?;
    if indirect_refused.covered != 0 || !indirect_refused.boundaries.is_empty()
        || !indirect_refused.refusals.iter().any(|(index, _)| *index == indirect_roots[0])
    {
        return Err(format!("an indirect call crossed a boundary: covered {} boundaries {:?} refusals {:?}", indirect_refused.covered, indirect_refused.boundaries.len(), indirect_refused.refusals));
    }
    let mut comparison = Comparison::default();
    compare_cases(CASES, false, &mut comparison)?;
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
        [command, module, function] if command == "translate" => {
            print!("{}", translate_function(module, function)?);
            Ok(())
        }
        [command, rest @ ..] if matches!(command.as_str(), "package" | "package-checker-phases" | "package-checker-module-phases") => {
            let (hybrid, rest) = match rest {
                [flag, tail @ ..] if flag == "--hybrid" => (true, tail),
                _ => (false, rest),
            };
            match rest {
                [script, directory] => package(script, directory, hybrid, match command.as_str() {
                    "package-checker-phases" => Some(CheckerObservation::Broad),
                    "package-checker-module-phases" => Some(CheckerObservation::Module),
                    _ => None,
                }),
                _ => Err(format!("usage: native-lex {command} [--hybrid] SCRIPT DIRECTORY")),
            }
        }
        [command, script, rest @ ..] if command == "coverage" => {
            let (mut profile, mut top, mut json) = (None, 25usize, false);
            let mut rest: &[String] = rest;
            while let [option, tail @ ..] = rest {
                match option.as_str() {
                    "--profile" => match tail {
                        [path, tail @ ..] => {
                            profile = Some(path.clone());
                            rest = tail;
                        }
                        [] => return Err("--profile needs a report file".into()),
                    },
                    "--top" => match tail {
                        [count, tail @ ..] => {
                            top = count.parse().map_err(|_| format!("not a count: {count}"))?;
                            rest = tail;
                        }
                        [] => return Err("--top needs a count".into()),
                    },
                    "--json" => {
                        json = true;
                        rest = tail;
                    }
                    other => return Err(format!("unknown coverage option: {other}")),
                }
            }
            let profile = profile.ok_or("coverage needs --profile FILE from xsht profile --json")?;
            coverage(script, &profile, top, json)
        }
        [command, rest @ ..] if command == "translate-cases" => {
            let (hybrid, rest) = match rest {
                [flag, tail @ ..] if flag == "--hybrid" => (true, tail),
                _ => (false, rest),
            };
            match rest {
                [module] => {
                    let (code, refusals) = translate_cases(module, hybrid)?;
                    print!("{code}");
                    for refusal in refusals { eprintln!("{refusal}"); }
                    Ok(())
                }
                _ => Err("usage: native-lex translate-cases [--hybrid] MODULE".into()),
            }
        }
        [command, rest @ ..] if command == "compare-cases" => {
            let (hybrid, rest) = match rest {
                [flag, tail @ ..] if flag == "--hybrid" => (true, tail),
                _ => (false, rest),
            };
            match rest {
                [module] => {
                    let mut comparison = Comparison::default();
                    compare_cases(module, hybrid, &mut comparison)?;
                    comparison.finish()
                }
                _ => Err("usage: native-lex compare-cases [--hybrid] MODULE".into()),
            }
        }
        [command, paths @ ..] if command == "compare" => compare(paths),
        [command, engine, repeat, paths @ ..] if command == "run" => {
            let repeat = repeat.parse().map_err(|_| format!("not a count: {repeat}"))?;
            measure(Engine::parse(engine)?, repeat, paths)
        }
        _ => Err("usage: native-lex run ENGINE COUNT FILE.. | compare FILE.. | compare-cases [--hybrid] MODULE \
            | translate MODULE FUNCTION | translate-cases [--hybrid] MODULE | package [--hybrid] SCRIPT DIRECTORY \
            | package-checker-phases [--hybrid] SCRIPT DIRECTORY | package-checker-module-phases [--hybrid] SCRIPT DIRECTORY \
            | coverage SCRIPT --profile FILE [--top N] [--json]".into()),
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
