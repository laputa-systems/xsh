use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use xsh::ir::{compile_browser_module, compile_browser_predicate};

type Compiler = fn(&str) -> Result<String, Box<dyn std::error::Error + Send + Sync>>;

fn compile(input: &Path, output: &Path, compiler: Compiler) -> Result<(), String> {
    let source = std::fs::read_to_string(input).map_err(|error| format!("{}: {error}", input.display()))?;
    let js = compiler(&source)
        .map_err(|error| format!("{}: {error}", input.display()))?;
    let write_error = |error| format!("{}: {error}", output.display());
    let mut file = tempfile::NamedTempFile::new_in(output.parent().unwrap_or(Path::new("."))).map_err(write_error)?;
    file.write_all(js.as_bytes()).map_err(write_error)?;
    file.persist_noclobber(output).map_err(|error| write_error(error.error))?;
    Ok(())
}

fn main() -> ExitCode {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let (input, output, compiler): (_, _, Compiler) = match args.as_slice() {
        [flag, input, output] if flag == "--module" => (input, output, compile_browser_module),
        [input, output] if input != "--module" => (input, output, compile_browser_predicate),
        _ => {
            eprintln!("usage: checked-browser [--module] MODULE.xsh NEW.js");
            return ExitCode::from(2);
        }
    };
    match compile(input.as_ref(), output.as_ref(), compiler) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("checked-browser: {error}");
            ExitCode::FAILURE
        }
    }
}

#[test]
fn publish_only_to_a_fresh_file_after_checking() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("lookup.xsh");
    let output = dir.path().join("lookup.js");
    let source = "export pure has(needle: Str, values: List[Str]) -> Bool { needle in values }";
    std::fs::write(&input, source.replace("needle in", "missing in")).unwrap();
    assert!(compile(&input, &output, compile_browser_predicate).is_err());
    assert!(!output.exists());
    std::fs::write(&input, format!("{source}\nexport pure bad(s: Str) -> Str {{ s.upper() }}")).unwrap();
    assert!(compile(&input, &output, compile_browser_module).is_err());
    assert!(!output.exists());

    std::fs::write(&input, source).unwrap();
    compile(&input, &output, compile_browser_predicate).unwrap();
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "(p0,p1) => p1.includes(p0)");
    assert!(compile(&input, &input, compile_browser_predicate).is_err());
    assert_eq!(std::fs::read_to_string(&input).unwrap(), source);
}
