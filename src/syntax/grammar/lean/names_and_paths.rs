use crate::diagnostic::DiagnosticCode;
use crate::source::SourceId;
use crate::syntax::parser::Parser;
use crate::syntax::token::Keyword;
use std::fmt::Write as _;
use std::path::Path;

const SPANS: &[(&str, &str, &str)] = &[
    ("src/syntax/literal.rs", "pub(crate) fn scan_bare_path_at(", "pub(crate) fn is_escaped("),
    ("src/syntax/literal.rs", "pub(crate) fn is_bare_path_literal_char(", "/// Removes only source layout"),
    ("src/syntax/parser/expr.rs", "            (TokenTag::Slash, _) => self.parse_removed", "                self.bump();"),
    ("src/syntax/parser/expr.rs", "    fn parse_removed_bare_path_arena_only(", "    fn parse_list_arena_only("),
    ("src/syntax/grammar.rs", "pub const BINDING_NAME:", "pub const TRAILING_TRY_END:"),
    ("src/syntax/token.rs", "    pub fn label_text_at(", "    pub fn keyword("),
    ("src/syntax/parser.rs", "    pub(in crate::syntax::parser) fn expect_ident(", "    pub(in crate::syntax::parser) fn expect_proc_ident("),
    ("src/sema/check.rs", "    pub(crate) fn check_standard_module_shadow(", "    pub(crate) fn reveal_type("),
    ("src/sema/check/scopecheck.rs", "pub(crate) fn reads_standard_module(", "fn merge_binding_map"),
    ("src/sema/check/scopecheck.rs", "        if let ArenaExprKind::Field { base, name: member }\n", "    fn comprehension("),
    ("src/sema/check/command.rs", "    pub(super) fn check_proc_command_arena(", "        if self\n"),
    ("src/sema/check/decl.rs", "        if let Some(key) = resolved {\n            let path_last", "            self.import_user_module("),
];

#[test]
fn lean_names_and_paths_name_the_current_rust_rules() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let digest = super::spans_digest(root, SPANS);
    let lean = std::fs::read_to_string(root.join("formal/Xsh/Syntax/Grammar/NamesAndPaths.lean")).unwrap();
    assert!(lean.contains(&format!("\"{digest}\"")), "revisit NamesAndPaths.lean and rerun its corpus (digest {digest})");
}

// These fixture strings use only printable characters, quotes and line feeds,
// whose Rust debug spelling is also a Lean string literal.
#[test]
#[ignore = "writes .work/NamesAndPathsCorpus.lean for Lean to check"]
fn write_names_and_paths_corpus() {
    let mut out = String::from("import Xsh.Syntax.Grammar.NamesAndPaths\nimport Xsh.Syntax.Grammar.Recognizer\nimport Xsh.Syntax.Grammar.Productions\nopen Xsh.Syntax.Grammar\n");
    let words = Keyword::ALL.into_iter().map(Keyword::as_str).chain([
        "at", "ctx", "exact", "fail", "optional", "as", "on", "replace", "collect", "without",
        "exit", "tempdir", "nominal", "cli", "error", "test", "is", "print", "eprint", "cd",
        "env", "repeat", "times", "where", "ordinary",
    ]);
    for word in words {
        for (position, source) in [
            ("binding", format!("pure f({word}: Int) -> Int {{ 1 }}")),
            ("label", format!("let cfg = {{{word}: 1}}")),
            ("member", format!("let cfg = {{{word}: 1}}\nlet n: Int = cfg.{word}")),
            ("binding", format!("let {{{word}}} = {{{word}: 1}}")),
            ("label", format!("let {{{word}: value}} = {{{word}: 1}}")),
        ] {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            let accepted = parsed.diagnostics.is_empty();
            writeln!(out, "#guard ((lexGrammarTokens binaryOperators {word:?}.toUTF8).bind List.head?).any NamePosition.{position}.accepts == {accepted}").unwrap();
        }
    }
    // Check contextual heads against the existing productions at the same time
    // as their ordinary identifier spellings above.
    for source in [
        "nominal type Count = {n: Int}", "let n: Int = 1 as Int", "let yes = 1 is Int",
        "tempdir work { print ok }", "let values = collect { yield 1 }",
        "exit 0", "test works { assert true }", "let ctx: Str = \"ok\"",
        "pure f(fail: Int) -> Int { fail }", "let items = [1] |> count()",
    ] {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{source}: {:?}", parsed.diagnostics);
        writeln!(out, "#guard (lexGrammarTokens binaryOperators {source:?}.toUTF8).any (fun ts => recognize binaryOperators (Input.ofList grammar ts) 1000000)").unwrap();
    }

    for (operand, before, tail) in [
        (true, "let p: Path = ", "/usr/bin/cc"),
        (true, "let p: Path = ", "./target/build # local"),
        (true, "let n = 1\n  let p: Path = ", "../café"),
        (true, "let ps = [", "/a,p\"b\"]"),
        (true, "let p: Path = ", "p\"./ok\""),
        (false, "run ", "./configure"),
        (false, "let n: Int = 8 ", "/ 2"),
    ] {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), &format!("{before}{tail}"));
        let mut paths = parsed.diagnostics.iter().filter(|d| d.code == Some(DiagnosticCode::ParseBarePathLiteral));
        let diagnostic = paths.next();
        assert!(paths.next().is_none(), "{before}{tail} produced several path diagnostics");
        let expected = diagnostic.map_or_else(|| "none".to_owned(), |d| {
            let span = d.labels[0].span;
            format!("some ({}, {}, {:?})", span.start(), span.end(), d.notes[0])
        });
        writeln!(out, "#guard barePathDiagnostic? {operand} {before:?} {tail:?} == {expected}").unwrap();
    }

    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("main.xsh");
    let check = |source: String, code| {
        let checked = crate::loader::parse_load_check_text(entry.to_str().unwrap(), source, vec![], Default::default());
        assert!(checked.parsed.diagnostics.is_empty(), "{}", checked.render_parse_diagnostics());
        assert!(checked.checked.is_some());
        // A root declaration of args also collides with its predeclared binding.
        assert!(checked.check_diagnostics().iter().all(|d| {
            d.code == Some(code) || (checked.entry_source_text() == Some("let args: Int = 1\n")
                && d.code == Some(DiagnosticCode::CheckDuplicateName))
        }), "{:?}", checked.check_diagnostics());
        checked.check_diagnostics().iter().any(|d| d.code == Some(code))
    };
    for name in ["path", "args", "error", "value"] {
        let standard = crate::modules::api_spec().is_standard_module(name);
        for root in [false, true] {
            let source = if root { format!("let {name}: Int = 1\n") } else {
                format!("pure f({name}: Int) -> Int {{ {name} }}\n")
            };
            let shadow = check(source, DiagnosticCode::CheckStandardModuleShadow);
            writeln!(out, "#guard shadowsStandardModule .binding {name:?} {standard} {root} == {shadow}").unwrap();
        }
        let shadow = check(format!("pure {name}() -> Int {{ 1 }}\n"), DiagnosticCode::CheckStandardModuleShadow);
        writeln!(out, "#guard shadowsStandardModule .declaration {name:?} {standard} true == {shadow}").unwrap();
    }
    for (name, member) in [("path", "absolute"), ("path", "name"), ("env", "HOME"), ("error", "fail"), ("value", "absolute")] {
        let function = crate::modules::api_spec().module_overloads(name, member).is_some();
        let source = format!(
            "type R = {{absolute: Int, name: Int, HOME: Int, fail: Int}}\npure f({name}: R) -> Int {{ {name}.{member} }}\n"
        );
        let read = check(source, DiagnosticCode::CheckStandardModuleShadow);
        writeln!(out, "#guard readsStandardModule {name:?} {function} == {read}").unwrap();
    }
    for (name, member) in [("csv", "decode"), ("csv", "value"), ("env", "HOME"), ("value", "decode")] {
        let function = crate::modules::api_spec().module_overloads(name, member).is_some();
        let source = format!(
            "type R = {{decode: Int, value: Int, HOME: Int}}\npure f({name}: R?) -> Int {{ {name}?.{member} ?? 0 }}\n"
        );
        let read = check(source, DiagnosticCode::CheckStandardModuleShadow);
        writeln!(out, "#guard readsStandardModule {name:?} {function} == {read}").unwrap();
    }
    for (source, bound, reserved, expected_code) in [
        ("json.encode foo\n", false, false, DiagnosticCode::CheckModuleCommandSyntax),
        ("let json = 1\njson.encode foo\n", true, false, DiagnosticCode::CheckUnresolvedProcCommand),
        ("let error = \"bound\"\nerror.fail missing\n", true, true, DiagnosticCode::CheckModuleCommandSyntax),
    ] {
        assert!(check(source.to_owned(), expected_code), "expected {expected_code:?} for {source}");
        let advised = expected_code == DiagnosticCode::CheckModuleCommandSyntax;
        writeln!(out, "#guard moduleCommandAdvice true {bound} {reserved} == {advised}").unwrap();
    }
    for last in ["my-lib", "helper"] {
        std::fs::write(dir.path().join(format!("{last}.xsh")), "##! Test library.\n## A value.\nexport let n: Int = 1\n").unwrap();
        for alias in [false, true] {
            let clause = if alias { " as local_lib" } else { "" };
            let missing = check(format!("use {last}{clause}\n"), DiagnosticCode::CheckHyphenatedModuleAlias);
            writeln!(out, "#guard missingModuleAlias {last:?} {alias} == {missing}").unwrap();
        }
    }
    let work = Path::new(env!("CARGO_MANIFEST_DIR")).join(".work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("NamesAndPathsCorpus.lean"), out).unwrap();
}
