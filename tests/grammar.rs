//! The grammar (defined in `formal/Xsh/Syntax/Grammar/Productions.lean`, with
//! its Rust copy in `src/syntax/grammar/productions.rs`) and the parser accept the same
//! language: sentences generated from the productions parse without
//! diagnostics, and every checked-in source the parser accepts is a sentence
//! of the productions.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use xsh::diagnostic::DiagnosticCode;
use xsh::frontend::source::SourceId;
use xsh::frontend::syntax::grammar::earley::{Recognizer, top_level_parts};
use xsh::frontend::syntax::grammar::generate::{Generator, NAMES};
use xsh::frontend::syntax::grammar::{
    BINARY_OPERATORS, Class, EXPORTABLE_KEYWORDS, Grammar, Item, OperatorToken, RUN_FORMS, RunOption,
    STATEMENT_KEYWORDS, STREAM_STAGES, SignalHookOption, effect_names, grammar, lex_grammar_tokens,
    line_continuation_spellings, stream_stage,
};
use xsh::frontend::syntax::parser::Parser;

/// Fixed seeds and depths: shallow sentences cover every production's
/// shortest forms, deeper ones nest them.
const SENTENCE_SEEDS: u64 = 1500;
const SENTENCE_DEPTHS: [u32; 3] = [4, 7, 10];

fn workers() -> usize {
    std::thread::available_parallelism()
        .map_or(2, std::num::NonZeroUsize::get)
        .clamp(1, 4)
}

/// Runs `body` over `items` on a few threads, collecting failure reports.
fn for_each_parallel<T: Sync>(
    items: &[T],
    body: impl Fn(&T) -> Option<String> + Sync,
) -> Vec<String> {
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers() {
            scope.spawn(|| {
                while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Some(failure) = body(item) {
                        failures.lock().unwrap().push(failure);
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    failures
}

fn rule_references(item: &Item, out: &mut Vec<&'static str>) {
    match item {
        Item::Rule(name) => out.push(name),
        Item::Seq(items) | Item::Alt(items) => {
            items.iter().for_each(|item| rule_references(item, out))
        }
        Item::Opt(inner) | Item::Star(inner) | Item::Plus(inner) | Item::Line(inner) | Item::Group(inner) | Item::RunOption(inner) => {
            rule_references(inner, out)
        }
        Item::List { item, .. } => rule_references(item, out),
        Item::Term(_) | Item::Not(_) | Item::Peek(_) | Item::NameStatement(_) | Item::WordStart | Item::NotContextScope | Item::OptionBoundary(_) => {}
    }
}

fn words(item: &Item, out: &mut Vec<&'static str>) {
    let mut terms = Vec::new();
    match item {
        Item::Term(term) => terms.push(*term),
        Item::Not(sequences) | Item::Peek(sequences) => {
            terms.extend(sequences.iter().flatten().copied())
        }
        Item::Seq(items) | Item::Alt(items) => items.iter().for_each(|item| words(item, out)),
        Item::Opt(inner) | Item::Star(inner) | Item::Plus(inner) | Item::Line(inner) | Item::Group(inner) | Item::RunOption(inner) => {
            words(inner, out)
        }
        Item::List { item, .. } => words(item, out),
        Item::Rule(_) | Item::NameStatement(_) | Item::WordStart | Item::NotContextScope | Item::OptionBoundary(_) => {}
    }
    out.extend(terms.into_iter().filter_map(|term| match term.class {
        Class::Word(word) => Some(word),
        _ => None,
    }));
}

#[test]
fn grammar_rules_are_defined_reachable_and_derivable() {
    let grammar = grammar();
    let mut reachable = vec![Grammar::START];
    let mut index = 0;
    while let Some(name) = reachable.get(index).copied() {
        let rule = grammar
            .rule(name)
            .unwrap_or_else(|| panic!("rule `{name}` is referenced but not defined"));
        let mut references = Vec::new();
        rule_references(&rule.body, &mut references);
        for reference in references {
            if !reachable.contains(&reference) {
                reachable.push(reference);
            }
        }
        index += 1;
    }
    let unreachable: Vec<&str> = grammar
        .rules
        .iter()
        .map(|rule| rule.name)
        .filter(|name| !reachable.contains(name))
        .collect();
    assert!(
        unreachable.is_empty(),
        "rules unreachable from `program`: {unreachable:?}"
    );
    assert_eq!(
        Generator::new(grammar).underivable_rules(),
        Vec::<&str>::new(),
        "rules with no finite derivation"
    );
    // Generated names must never spell a contextual word, or a sentence
    // could dispatch differently from the production that built it.
    let mut spelled = Vec::new();
    for rule in &grammar.rules {
        words(&rule.body, &mut spelled);
    }
    let clashes: Vec<&str> = NAMES
        .iter()
        .copied()
        .filter(|name| spelled.contains(name))
        .collect();
    assert!(
        clashes.is_empty(),
        "generator names that the grammar spells as words: {clashes:?}"
    );
    // `stream_stage` indexes the stage table by kind.
    for stage in &STREAM_STAGES {
        assert_eq!(
            stream_stage(stage.kind).name,
            stage.name,
            "the stage table is out of `StreamStageKind` order"
        );
    }
}

fn spelled_terms(item: &Item, out: &mut Vec<&'static str>) {
    let mut terms = Vec::new();
    match item {
        Item::Term(term) => terms.push(*term),
        Item::Not(sequences) | Item::Peek(sequences) => terms.extend(sequences.iter().flatten().copied()),
        Item::Seq(items) | Item::Alt(items) => items.iter().for_each(|item| spelled_terms(item, out)),
        Item::Opt(inner) | Item::Star(inner) | Item::Plus(inner) | Item::Line(inner) | Item::Group(inner) | Item::RunOption(inner) => {
            spelled_terms(inner, out)
        }
        Item::List { item, .. } => spelled_terms(item, out),
        Item::Rule(_) | Item::NameStatement(_) | Item::WordStart | Item::NotContextScope | Item::OptionBoundary(_) => {}
    }
    out.extend(terms.into_iter().filter_map(|term| match term.class {
        Class::Word(word) => Some(word),
        Class::Keyword(keyword) => Some(keyword.as_str()),
        _ => None,
    }));
}

/// The productions are defined in Lean and the parser reads its own tables, so
/// every word those tables name must be spelled somewhere in the productions.
#[test]
fn grammar_spells_every_word_of_the_parser_tables() {
    let mut spelled = Vec::new();
    for rule in &grammar().rules {
        spelled_terms(&rule.body, &mut spelled);
    }
    let mut expected: Vec<(&str, &str)> = Vec::new();
    expected.extend(STREAM_STAGES.iter().flat_map(|stage| stage.name.split('.').map(|part| ("stream stage", part))));
    expected.extend(RunOption::ALL.iter().map(|option| ("run option", option.name())));
    expected.extend(SignalHookOption::ALL.iter().map(|option| ("signal hook option", option.name())));
    expected.extend(effect_names().into_iter().map(|effect| ("effect", effect)));
    expected.extend(STATEMENT_KEYWORDS.iter().map(|(keyword, _)| ("statement keyword", keyword.as_str())));
    expected.extend(EXPORTABLE_KEYWORDS.iter().map(|keyword| ("exportable keyword", keyword.as_str())));
    expected.extend(RUN_FORMS.iter().filter_map(|form| form.member).map(|member| ("run form", member)));
    expected.extend(BINARY_OPERATORS.iter().filter_map(|operator| match operator.first {
        OperatorToken::Keyword(keyword) => Some(("binary operator", keyword.as_str())),
        OperatorToken::Tag(_) => None,
    }));
    let missing: Vec<_> = expected.into_iter().filter(|(_, word)| !spelled.contains(word)).collect();
    assert!(missing.is_empty(), "words the parser tables name but the Lean productions never spell: {missing:?}");
}

/// The parser dispatches statements on the grammar's keyword table, and each
/// form's production begins with its keyword.
#[test]
fn statement_keyword_forms_begin_with_their_keywords() {
    let grammar = grammar();
    let mut generator = Generator::new(grammar);
    for (keyword, form) in STATEMENT_KEYWORDS {
        let Some(rule) = form.rule() else { continue };
        let leads: Vec<&str> = STATEMENT_KEYWORDS
            .iter()
            .filter(|(_, other)| *other == form)
            .map(|(keyword, _)| keyword.as_str())
            .collect();
        assert!(leads.contains(&keyword.as_str()));
        for seed in 0..16 {
            let Some(sentence) = generator.sentence(rule, seed, 3) else {
                continue;
            };
            let first = sentence.split_whitespace().next().unwrap_or("");
            let first = first.split(['.', '(']).next().unwrap_or("");
            assert!(
                leads.contains(&first),
                "`{rule}` sentence does not begin with {leads:?}: {sentence}"
            );
        }
    }
}

/// Seeds per rule for candidates that take the shortest way to that rule,
/// so every production is exercised.
const TARGETED_SEEDS: u64 = 6;

#[test]
fn grammar_generated_sentences_parse_without_diagnostics() {
    generated_sentences_parse(&SENTENCE_DEPTHS, SENTENCE_SEEDS, 4, TARGETED_SEEDS);
}

#[test]
fn grammar_deeper_generated_sentences_parse_without_diagnostics() {
    generated_sentences_parse(&[12, 16], 10_000, 12, 16);
}

fn generated_sentences_parse(depths: &[u32], seeds: u64, targeted_depth: u32, targeted_seeds: u64) {
    let started = Instant::now();
    let grammar = grammar();
    let recognizer = Recognizer::new(grammar);
    let mut jobs: Vec<(u32, u64, Option<&'static str>)> = depths
        .iter()
        .flat_map(|depth| (0..seeds).map(move |seed| (*depth, seed, None)))
        .collect();
    jobs.extend(
        grammar
            .rules
            .iter()
            .flat_map(|rule| (0..targeted_seeds).map(move |seed| (targeted_depth, seed, Some(rule.name)))),
    );
    let sentences = AtomicUsize::new(0);
    let covered = Mutex::new(std::collections::BTreeSet::new());
    let failures = for_each_parallel(&jobs, |&(depth, seed, target)| {
        let mut generator = Generator::new(grammar);
        let source = match target {
            Some(target) => {
                // These expression rules have a shorter route through run
                // option values, whose surrounding command context rejects
                // the generated forms.
                let start = match target {
                    "collect_expression"
                    | "codec_schema_call"
                    | "run_end" => "expression_statement",
                    _ => Grammar::START,
                };
                generator.targeted_sentence(start, target, seed, depth)?
            }
            None => generator.sentence(Grammar::START, seed, depth)?,
        };
        // A candidate that misses a lookahead or lexes differently is not a
        // sentence of the grammar.
        let tokens = lex_grammar_tokens(&source)?;
        recognizer.recognize(&tokens).ok()?;
        sentences.fetch_add(1, Ordering::Relaxed);
        covered
            .lock()
            .unwrap()
            .extend(generator.expanded_rules().iter().copied());
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
        let diagnostic = parsed.diagnostics.first()?;
        Some(format!(
            "depth {depth} seed {seed} target {target:?}: [{}] {} at {:?}\n{source}",
            diagnostic.code.map(DiagnosticCode::name).unwrap_or(""),
            diagnostic.message,
            diagnostic.span
        ))
    });
    let sentences = sentences.into_inner();
    eprintln!(
        "grammar generation: {sentences} sentences of {} candidates in {:?}",
        jobs.len(),
        started.elapsed()
    );
    assert!(
        failures.is_empty(),
        "{} generated sentences failed to parse:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
    assert!(
        sentences * 10 >= jobs.len() * 8,
        "only {sentences} of {} candidates were sentences",
        jobs.len()
    );
    let covered = covered.into_inner().unwrap();
    let missing: Vec<&str> = grammar
        .rules
        .iter()
        .map(|rule| rule.name)
        .filter(|name| !covered.contains(name))
        .collect();
    assert!(
        missing.is_empty(),
        "rules no generated sentence used: {missing:?}"
    );
}

fn xsh_files(root: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(root).expect("read corpus directory") {
        let entry = entry.expect("read corpus entry");
        let path = entry.path();
        if entry.file_type().expect("corpus entry type").is_dir() {
            if !matches!(
                entry.file_name().to_str(),
                Some("target" | ".git" | ".claude" | ".work")
            ) {
                xsh_files(&path, out);
            }
        } else if path.extension().is_some_and(|extension| extension == "xsh") {
            out.push(path);
        }
    }
}

#[cfg(unix)]
struct RestoreDirectoryPermissions(PathBuf);

#[cfg(unix)]
impl Drop for RestoreDirectoryPermissions {
    fn drop(&mut self) {
        std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o700))
            .expect("restore scratch directory permissions");
    }
}

#[cfg(unix)]
#[test]
fn grammar_corpus_discovery_skips_work_tree() {
    let scratch = tempfile::tempdir().expect("scratch directory");
    let root = scratch.path();
    let source = root.join("source.xsh");
    std::fs::write(&source, "print \"source\"\n").expect("write corpus source");
    let blocked = root.join(".work/tmp/blocked");
    std::fs::create_dir_all(&blocked).expect("create unreadable scratch child");
    std::fs::write(blocked.join("scratch.xsh"), "print \"scratch\"\n")
        .expect("write scratch source");
    let _restore = RestoreDirectoryPermissions(blocked.clone());
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o000))
        .expect("make scratch child unreadable");

    let mut paths = Vec::new();
    xsh_files(root, &mut paths);
    paths.sort();
    assert_eq!(paths, vec![source]);
}

/// Every `.xsh` file in the repository that parses without diagnostics.
#[test]
fn grammar_recognizes_every_parsed_repository_source() {
    let started = Instant::now();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut paths = Vec::new();
    xsh_files(root, &mut paths);
    paths.sort();
    let recognizer = Recognizer::new(grammar());
    let recognized = AtomicUsize::new(0);
    let tokens_seen = AtomicUsize::new(0);
    let failures = for_each_parallel(&paths, |path| {
        let source = std::fs::read_to_string(path).ok()?;
        if !Parser::parse_source_arena_only(SourceId::new(0), &source)
            .diagnostics
            .is_empty()
        {
            return None;
        }
        let tokens = lex_grammar_tokens(&source).expect("a parsed source lexes cleanly");
        tokens_seen.fetch_add(tokens.len(), Ordering::Relaxed);
        for part in top_level_parts(&tokens) {
            if let Err(rejection) = recognizer.recognize(part) {
                let near: Vec<&str> = part
                    [rejection.token.saturating_sub(4)..(rejection.token + 3).min(part.len())]
                    .iter()
                    .map(|token| token.text)
                    .collect();
                return Some(format!(
                    "{}: token {:?} near {near:?}; expected {}",
                    path.display(),
                    part.get(rejection.token).map(|token| token.text),
                    rejection.expected.join(" ")
                ));
            }
        }
        recognized.fetch_add(1, Ordering::Relaxed);
        None
    });
    let recognized = recognized.into_inner();
    eprintln!(
        "grammar recognition: {recognized} of {} files, {} tokens, in {:?}",
        paths.len(),
        tokens_seen.into_inner(),
        started.elapsed()
    );
    assert!(
        failures.is_empty(),
        "{} parsed sources are not grammar sentences:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(
        recognized > 500,
        "only {recognized} corpus files were recognized"
    );
}

/// Sources the parser rejects.
const PARSER_REJECTED: [&str; 24] = [
    "let = 1\n",
    "if ready { } else\n",
    "proc build { }\n",
    "let x = 1 +\n",
    "run\n",
    "match x { 1 => f() 2 => g() }\n",
    "cd /tmp\n",
    "if ready { }\nelse { }\n",
    "test inner { test nested { } }\n",
    "export var x = 1\n",
    "run ls | echo\n",
    "on TERM { }\n",
    "enum Empty { }\n",
    "f (x\n",
    "exit when ready\n",
    "fail unless ready\n",
    "exit ?\n",
    "fail ?\n",
    "exit as\n",
    "fail as\n",
    "exit is\n",
    "fail is\n",
    "let invalid = 1/0otmp\n",
    "run printf /tmp/0otmp (1/0o9)\n",
];

/// The recognizer rejects what the parser rejects, so recognition is not
/// vacuous.
#[test]
fn grammar_rejects_sources_the_parser_rejects() {
    let recognizer = Recognizer::new(grammar());
    for source in PARSER_REJECTED {
        assert!(
            !Parser::parse_source_arena_only(SourceId::new(0), source)
                .diagnostics
                .is_empty(),
            "the parser accepts {source:?}"
        );
        let tokens = lex_grammar_tokens(source).expect("lexes");
        assert!(
            recognizer.recognize(&tokens).is_err(),
            "the grammar accepts {source:?}"
        );
    }
}

fn assert_parser_and_grammar_agree(source: &str, accepted: bool) {
    let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
    assert_eq!(parsed.diagnostics.is_empty(), accepted, "{source:?}: {:?}", parsed.diagnostics);
    let tokens = lex_grammar_tokens(source).expect("regression source lexes");
    let recognized = Recognizer::new(grammar()).recognize(&tokens);
    assert_eq!(recognized.is_ok(), accepted, "{source:?}: {recognized:?}");
}

const MEMBER_NEWLINE_REGRESSIONS: &[(&str, &str, bool)] = &[
    ("seed999-no-final-lf", "error FirstError = Invalid\nerror SecondError = Invalid\n\nInvalid check_failure(message: Str) -> FirstError {\n  .Invalid(message)\n\nprint check_failure(\"invalid input\").message", true),
    ("seed999-final-lf", "error FirstError = Invalid\nerror SecondError = Invalid\n\nInvalid check_failure(message: Str) -> FirstError {\n  .Invalid(message)\n\nprint check_failure(\"invalid input\").message\n", true),
    ("original", "error FirstError = Invalid\nerror SecondError = Invalid\n\npure check_failure(message: Str) -> FirstError {\n  .Invalid(message)\n}\n\nprint check_failure(\"invalid input\").message\n", true),
    ("command-brace", "echo {\n.Invalid(message)\n", true),
    ("command-word", "echo literal\n.Invalid(message)\n", true),
    ("command-comment", "echo literal\n# comment\n\n.Invalid(message)\n", true),
    ("block-member", "pure check_failure(message: Str) -> FirstError {\n# comment\n\n.Invalid(message)\n}\n", true),
    ("expression-member", "let value = f()\n  .name\n", true),
    ("expression-member-comment", "let value = f()\n# comment\n\n  .name\n", true),
    ("same-line-member", "let value = f().name\n", true),
    ("tight-call", "f(1, 2)\n", true),
    ("loose-call", "let value = f (1, 2)\n", true),
    ("loose-command-call", "f (1, 2)\n", false),
    ("malformed-dot", "f .\n", false),
    ("direct-tail", "let value = run.text echo x{\n  .name\n", true),
    ("grouped-tail", "let value = (run.text echo x{\n  .name)\n", true),
    ("grouped-target", "let value = (run.text echo{\n  .name)\n", true),
    ("grouped-comment", "let value = (run.text echo x{\n# comment\n\n  .name)\n", true),
    ("try-run", "let value = try run.text echo x{\n  .name\n", true),
    ("grouped-try-run", "let value = (try run.text echo x{\n  .name)\n", true),
    ("spawn-run", "let value = spawn run.text echo x{\n  .name\n", true),
    ("grouped-spawn-run", "let value = (spawn run.text echo x{\n  .name)\n", true),
    ("wait-run-operand", "let value = wait run.text echo x{\n  .name\n", true),
    ("grouped-wait-run", "let value = (wait run.text echo x{\n  .name)\n", true),
    ("grouped-valid-require-type", "let value = (run.text echo x{\n  .require(Str))\n", true),
    ("grouped-malformed-require-type", "let value = (run.text echo x{\n  .require(1))\n", false),
    ("try-malformed-require-type", "let value = try run.text echo x{\n  .require(1)\n", false),
    ("direct-require-item", "let value = run.text echo x{\n  .require(1)\n", true),
    ("grouped-malformed-call", "let value = (run.text echo x{\n  .name(, 1))\n", false),
    ("grouped-closed-brace-receiver", "let value = ({a: 1}\n  .a)\n", true),
    ("require-empty", "let value = (run.text echo x{\n .require())\n", true),
    ("require-exact-malformed", "let value = (run.text echo x{\n .require_exact(1))\n", false),
    ("require-stripped-malformed", "let value = (run.text echo x{\n .require_stripped(1))\n", false),
    ("wait-loose-call", "let value = (wait run.text echo x{\n .name (1))\n", true),
    ("wait-index", "let value = (wait run.text echo x{\n .name [0])\n", true),
    ("wait-dot", "let value = (wait run.text echo x{\n .name .field)\n", true),
    ("wait-multiline-call", "let value = (wait run.text echo x{\n .name (\n 1))\n", true),
    ("wait-malformed-call", "let value = (wait run.text echo x{\n .name(,1))\n", false),
    ("wait-malformed-index", "let value = (wait run.text echo x{\n .name[)\n", false),
    ("opt-timeout-loose-tail", "run --timeout=wait run.text echo x{\n  .name (\n  1\n) true\n", false),
    ("opt-timeout-loose", "run --timeout=wait run.text echo x{\n  .name (\n  1\n)\n", true),
    ("opt-timeout-loose-printf", "run --timeout=wait run.text echo x{\n  .name (\n  printf ready\n)\n", true),
    ("opt-timeout-tight-tail", "run --timeout=wait run.text echo x{\n  .name(\n  1\n) true\n", true),
    ("opt-timeout-no-newline-tail", "run --timeout=wait run.text echo x{\n  .name (1) true\n", true),
    ("opt-timeout-comment-tail", "run --timeout=wait run.text echo x{\n  .name ( # comment\n  1\n) true\n", false),
    ("opt-cpumax-loose-tail", "run --cpumax=wait run.text echo x{\n  .name (\n  1\n) true\n", false),
    ("opt-accept-loose-tail", "run --accept=wait run.text echo x{\n  .name (\n  1\n) true\n", false),
    ("opt-timeout-spawn-wait", "run --timeout=spawn (wait run.text echo x{\n .name (\n 1\n)) true\n", false),
    ("seed208-depth16", "- - ! try { } < x * - { | x |\n}? and ctx ( ) < ( ) and ( ) < y and value |> enumerate\n. type |> batch\n. c? { ; | value | } as pure ( ) -> value . a ? / { [ ( ) <= c ] : Thing for { } in c > ( ) } == env ( ( ) > c ) { ; | Thing , | } not in retry backoff 2m .. 5s within 1h { | a | } % with Thing = y\n{\n} / ctx items { enum y { items } } as Stream [ proc ( ) -> a ] [ proc ( ) -> items , proc ( ) -> a ] ? not in\n- ctx a > ( ) { | x\n| } * ! wait ! y as Stream [ pure ( ) -> items ] [ items ? ] ? & true not in [ ] and ( a or ( ) ) <=\n! - { Thing : a < ( ) for value in ( ) >= b } as pure ( ) -> Set [ c ] ? as proc ( ) -> proc ( ) [ ] -> a %\n{ } unless within c . items { ; | a | } . require_stripped ( ) % [ ] <=\nx? as Set [ a ? ] ?\n", false),
    ("ctx-member-newline", "ctx a\n.c {}\n", false),
    ("ctx-propagated-member-newline", "ctx a\n.c? {}\n", false),
    ("ctx-comment-member-newline", "ctx a # c\n.c? {}\n", false),
    ("ctx-member-same-line", "ctx a .c? {}\n", true),
    ("ctx-nested-continuation", "ctx (a\n .c?) {}\n", true),
    ("ctx-command-member-no-block", "ctx a\n .c?\n", true),
    ("ctx-let-member-newline", "let value = ctx a\n.c? {}\n", false),
    ("ctx-let-member-same-line", "let value = ctx a .c? {}\n", true),
    ("ctx-pipe-member-newline", "- ctx a |> enumerate\n.c? {}\n", false),
    ("ctx-after-depth-close", "ctx (a)\n .c {}\n", false),
    ("ctx-nested-comment", "ctx (a # comment\n .c) {}\n", true),
    ("ctx-nested-call-newline", "ctx a(\n b) {}\n", true),
    ("ctx-nested-call-body-newline", "let value = ctx a(\n b)\n {}\n", false),
    ("ctx-body-separate-statement", "ctx a\n {}\n", true),
    ("ctx-comment-body-separate-statement", "ctx a # comment\n {}\n", true),
    ("ctx-let-body-newline", "let value = ctx a\n {}\n", false),
    ("ctx-top-level-operator-continuation", "ctx a\n + b {}\n", false),
    ("ctx-nested-operator-continuation", "ctx (a\n + b) {}\n", true),
];

#[test]
fn command_statement_separators_and_expression_member_newlines_agree() {
    let recognizer = Recognizer::new(grammar());
    let mut failures = Vec::new();
    for &(name, source, expected) in MEMBER_NEWLINE_REGRESSIONS {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        let parser = parsed.diagnostics.is_empty();
        let recognition = lex_grammar_tokens(source)
            .map(|tokens| recognizer.recognize(&tokens));
        let grammar = recognition.as_ref().is_some_and(Result::is_ok);
        eprintln!(
            "member-newline {name}: expected={expected} parser={parser} grammar={grammar} parser_diagnostics={:?} recognition={recognition:?}",
            parsed.diagnostics,
        );
        if parser != expected || grammar != expected || recognition.is_none() {
            failures.push(name);
        }
    }
    assert!(failures.is_empty(), "member newline failures: {failures:?}");
}

#[test]
fn context_lookahead_preserves_raw_top_level_line_boundaries() {
    use xsh::frontend::syntax::grammar::{NameStatementForm, name_statement_matches};

    for (source, expected) in [
        ("ctx a .c? {}\n", true),
        ("ctx a\n.c? {}\n", false),
        ("ctx a # c\n.c? {}\n", false),
        ("ctx (a\n .c?) {}\n", true),
        ("ctx (a)\n .c {}\n", false),
        ("ctx a(\n b) {}\n", true),
        ("ctx a(\n b)\n {}\n", false),
        ("ctx a\n {}\n", false),
        ("ctx a # comment\n {}\n", false),
        ("ctx a\n + b {}\n", false),
    ] {
        let tokens = lex_grammar_tokens(source).expect("ctx regression lexes");
        assert_eq!(
            name_statement_matches(NameStatementForm::Context, |offset| tokens.get(offset).copied()),
            expected,
            "{source:?}",
        );
    }
}

#[test]
fn quoted_record_labels_are_only_for_keys_that_are_not_identifiers() {
    for source in [
        "let row = {\"a.b\": 1, \"x-y\": 2, \"\": 3}\n",
        "let row = {type: 1, r\"two words\": 2}\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
    for source in [
        "let row = {\"type\": 1}\n",
        "let row = {r\"in\": 2}\n",
        "let row = {\"\"\"size\"\"\": 2}\n",
    ] {
        assert_parser_and_grammar_agree(source, false);
    }
}

#[test]
fn typed_codec_calls_require_ordered_values_and_a_trailing_type() {
    for source in [
        "let value = codec.decode_as(\"ini\", \"value=1\", ValueField[Union[Int, Float]])\n",
        "let value = codec.read_as(format: \"ini\", path: p\"data.ini\", Map[Str, Union[Int, Float]])?\n",
        "let value = codec . decode_as (\nformat: \"ini\",\ntext: \"value=1\",\nValueField[Union[Int, Float]]\n)\n",
        "print codec.decode_as(\"ini\", \"value=1\", ValueField[Union[Int, Float]])\n",
        "let value = codec.decode_as(format: .format, text: .text, Int)\n",
        "run --timeout=codec.decode_as(\"ini\", \"value=1\", Union[Int, Float]) true\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
    for source in [
        "let value = codec.decode_as(\"ini\", \"value=1\")\n",
        "let value = codec.decode_as(text: \"value=1\", format: \"ini\", Int)\n",
        "let value = codec.read_as(format: \"ini\", text: \"value=1\", Int)\n",
        "let value = codec.decode_as(\"ini\", \"value=1\", 1)\n",
        "let value = codec.decode_as(.format, \"value=1\", Int)\n",
        "let value = codec.decode_as(\"ini\", .text, Int)\n",
        "let value = codec.decode_as(@[\"ini\"], \"value=1\", Int)\n",
        "let value = codec.decode_as(\"ini\", \"value=1\", Int,)\n",
        "let value = codec.decode_as(\"ini\", \"value=1\", Int, Str)\n",
        "print codec. decode_as(\"ini\", \"value=1\", Union[Int, Float])\n",
        "cd codec. read_as(b, b, Thing) {}\n",
        "run --timeout=codec.decode_as(\"ini\", \"value=1\") true\n",
    ] {
        assert_parser_and_grammar_agree(source, false);
    }
}

#[test]
fn json_schema_calls_take_exactly_one_type() {
    for source in [
        "let schema = json.schema(Int)\n",
        "let schema = json.schema(List[Map[Str, Union[Int, Float]]]?)\n",
        "let schema = json . schema (\nNonEmpty[Args]\n)\n",
        "let kind = json.schema(m.Args)[\"type\"]\n",
        "print json.schema(Args)\n",
        "run --timeout=json.schema(Args) true\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
    for source in [
        "let schema = json.schema()\n",
        "let schema = json.schema(1)\n",
        "let schema = json.schema(\"Int\")\n",
        "let schema = json.schema(Int,)\n",
        "let schema = json.schema(Int, Str)\n",
        "let schema = json.schema(ty: Int)\n",
        "run --timeout=json.schema(1) true\n",
    ] {
        assert_parser_and_grammar_agree(source, false);
    }
}

#[test]
fn spawned_run_dispatch_does_not_capture_a_run_value_pipeline() {
    assert_parser_and_grammar_agree("let job = spawn run true ?\n", true);
    assert_parser_and_grammar_agree("1 + spawn run true ? |> unique-by() {}\n", false);
}

#[test]
fn fail_and_exit_take_an_expression_over_several_lines() {
    for source in [
        "error E = Newer(found: Int, known: Int)\nproc f() { fail .Newer(\n  found: 2,\n  known: 1,\n) }\n",
        "error E = Bad\nproc f(low: Bool) { fail E.Bad(\n  \"low\",\n) if low }\n",
        "exit code(\n  1,\n)\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
}

#[test]
fn builder_blocks_are_rejected_by_parser_and_grammar() {
    for source in [
        "let plan = process.command { run true }\n",
        "let plan = process.command() { cwd = p\"build\"; run true }\n",
        "process.spawn(process.command { run true })\n",
        "guard process.command {} else {}\n",
    ] {
        assert_parser_and_grammar_agree(source, false);
    }
}

#[test]
fn record_types_accept_comments_between_fields() {
    for source in [
        "type A = {\n  # before\n  a: Int,\n}\n",
        "type A = { # after the brace\n  a: Int, # after a field\n  # between\n  b: Str\n  # last\n}\n",
        "type A = {a: Int # before the comma\n  , b: Str}\n",
        "type A = {\n  # empty\n}\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
}

const PARAMETER_COMMENTS_ACCEPTED: &[&str] = &[
    "proc add(\n  # left operand\n  a: Int,\n  b: Int,\n) -> Int { a + b }\n",
    "pure add(a: Int # before comma\n, b: Int) -> Int { a + b }\n",
    "pure inferred(a, # after comma\n  b) { a }\n",
    "pure empty( # nothing\n) -> Int { 0 }\n",
    "pure defaulted(a = 1 # last\n) { a }\n",
    "pure rest(\n  # values\n  ... values: Int,\n) { values }\n",
    "stream items(\n  # count\n  value: Int,\n) -> Stream[Int] { yield value }\n",
    "cli main(\n  # label\n  value: Str,\n) { print value }\n",
    "type Render = pure(\n  # label\n  value: Str,\n) -> Str\n",
    "type Plugin = module { export pure render(\n  # label\n  value: Str,\n) -> Str }\n",
    "pure invoke(f: pure(\n  # label\n  value: Int,\n) -> Int) -> Int { f(1) }\n",
];

const PARAMETER_COMMENTS_REJECTED: &[&str] = &[
    "pure identity(value # still needs an immediate delimiter\n) { value }\n",
    "pure rest(... values # likewise\n, last: Int) { last }\n",
    "pure missing(a: Int # a comma is required\n  b: Int) { a }\n",
    "type Render = pure(\n  # annotation is required\n  value,\n) -> Str\n",
];

#[test]
fn parameter_lists_accept_comments_at_line_breaks() {
    for (sources, accepted) in [(PARAMETER_COMMENTS_ACCEPTED, true), (PARAMETER_COMMENTS_REJECTED, false)] {
        for source in sources {
            assert_parser_and_grammar_agree(source, accepted);
        }
    }
}

#[test]
fn callable_parameters_allow_inferred_annotations() {
    for source in [
        "pure identity(value) { value }\n",
        "export pure identity(value) { value }\n",
        "pure defaulted(value = 1) { value }\n",
        "pure mixed(first: Int, value, fallback: Str = \"x\") { value }\n",
        "pure choose(value, fallback: Int = 1, ... rest: Int) { value }\n",
        "pure rest(... values) { values }\n",
        "pure nonfinal(... values, last: Int) { last }\n",
        "pure defaults_then_required(first = 1, second) { second }\n",
        "proc defaulted(value = 1) { value }\n",
        "proc identity(value) { value }\n",
        "proc rest(... values) { values }\n",
        "stream defaulted(value = 1) -> Stream[Int] { yield value }\n",
        "stream identity(value) -> Stream[Int] { yield value }\n",
        "stream rest(... values) -> Stream[Int] { yield 1 }\n",
        "type Plugin = module { export pure render(value: Str) -> Str }\n",
        "type Plugin = module { export pure render(value = \"x\") -> Str }\n",
        "type Render = pure(value: Str) -> Str\n",
        "type Render = pure(value = 1) -> Int\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
    for source in [
        "pure rest(... values = 1) { values }\n",
        "pure rest(... values: List[Int] = []) { values }\n",
        "type Plugin = module { export pure render(value) -> Str }\n",
        "type Plugin = module { export pure render(... values) -> Str }\n",
        "type Render = pure(value) -> Str\n",
        "type Render = pure(... values) -> Str\n",
    ] {
        assert_parser_and_grammar_agree(source, false);
    }
}

#[test]
fn unannotated_pure_parameters_require_an_immediate_delimiter() {
    for source in [
        "pure immediate(value,\nother) { value }\n",
        "pure immediate(... values,\nlast: Int) { last }\n",
        "pure annotated(value: Int\n) { value }\n",
        "pure defaulted(value = 1\n) { value }\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
    for source in [
        "pure identity(value\n) { value }\n",
        "pure identity(value\n, other) { value }\n",
        "pure rest(... values\n) { values }\n",
        "pure rest(... values\n, last: Int) { last }\n",
        r#"pure items ( items = b not in y or b & b < b , ... items
) { | c | } loop { | items , | } exit b or items - - b as c >= - Thing
"#,
        r#"pure c ( y
) -> a . Thing [ proc ( ) [ ] -> y . y [ ] ? ] ? { ; error x = Thing (
) }
"#,
        r#"cli main ( ) -> x . x ? { | items , | } test items [ ] { b /= b not in b not in value / b ? ; pure items ( y
) -> b . Thing [ proc ( ) [ ] -> proc ( ) [ ] -> proc ( ) [ ] -> proc ( ) [ ] -> Thing ] ? { } } within 10ms { ; type c = exact module { } }
"#,
    ] {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert_eq!(parsed.diagnostics[0].code, Some(DiagnosticCode::ParseExpectedParamType));
        assert_parser_and_grammar_agree(source, false);
    }
}

#[test]
fn list_rest_bindings_use_binding_names() {
    for source in ["while let [.. tail] = xs { }\n", "while let [.. _] = xs { }\n", "while let [..] = xs { }\n"] {
        assert_parser_and_grammar_agree(source, true);
    }
    assert_parser_and_grammar_agree("while let [.. a-b] = xs { }\n", false);
}

#[test]
fn expression_suffixes_after_stages_allow_spaces() {
    for source in ["xs |> first .name\n", "let selected = xs |> first .name\n", "let selected = xs |> first ?.name\n", "let selected = xs |> first [0]\n"] {
        assert_parser_and_grammar_agree(source, true);
    }
}

#[test]
fn a_brace_after_process_command_in_a_condition_head_is_the_body() {
    for source in [
        "if ready and process.command { }\n",
        "tempdir name at ready and process.command { }\n",
        "with x = ready and process.command { }\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
}

#[test]
fn context_scopes_cannot_supply_an_enclosing_scope_body() {
    assert_parser_and_grammar_agree("let value = with x = true and cd (x) { }\n", false);
}

#[test]
fn mutated_fuzz_cli_source_is_a_grammar_sentence() {
    assert_parser_and_grammar_agree("cli p() { }\n", false);
    assert_parser_and_grammar_agree("cli main() { }\n", true);
    assert_parser_and_grammar_agree("cli main subcommand() { }\n", true);
    let source = r#"use fuzz_paths
cli main(duration: UInt) {
  let messages = run.text cargo build --release -p xsh-fuzz --bin xsh-fuzz --message-format=json-render-diagnostics
  let binary = fuzz_paths.built_binary(messages)?
  let out = fuzz_paths.failure_dir(binary)?
  run $message all --duration $duration --out $out
}
"#;
    assert_parser_and_grammar_agree(source, true);
}

#[test]
fn tempdir_cannot_steal_a_stream_stage_block() {
    assert_parser_and_grammar_agree(
        "let value = tempdir items at Thing |> each |> all { ; return }\n",
        false,
    );
}

#[test]
fn command_argument_spacing_is_preserved() {
    for source in ["f(1, 2)\n", "let value = f (1, 2)\n", "print (f(1, 2))\n", "f().field (1, 2)\n", "f.field(1, 2)\n", "f.field (1)\n", "let value = f ?.name\n", "f.field when ready\n", "f -1\n", "f - 1\n"] {
        assert_parser_and_grammar_agree(source, true);
    }
    for source in ["f (1, 2)\n", "f.field (1, 2)\n", "f ?.name\n", "print = 1 2\n", "eprint = 1 2\n"] {
        assert_parser_and_grammar_agree(source, false);
    }
}

#[test]
fn callable_parameter_defaults_keep_nested_expression_boundaries() {
    for source in [
        "let x = value |> x as pure(b: a = a |> each) -> y\n",
        "let x = value |> x as proc(b = a |> each, c: a = value) -> y |> each\n",
        "let x = value |> x as pure(b: a = value?) -> y\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
}

#[test]
fn command_dot_words_are_recognized() {
    for source in ["f .name\n", "f . name\n", "f.field .name\n", "print .name .field\n", "print. name\n", "ctx \"message\" { f() }\n", "collect { yield 1 }\n"] {
        assert_parser_and_grammar_agree(source, true);
    }
    for source in ["f.field as\n", "f .\n", "cd .name\n"] {
        assert_parser_and_grammar_agree(source, false);
    }
}

#[test]
fn env_without_a_block_uses_proc_command_rules() {
    for source in ["env foo\n", "env . name\n"] {
        assert_parser_and_grammar_agree(source, true);
    }
    for source in ["env . name {}\n", "env foo ({})\n", "env FOO=value { f() }\n"] {
        assert_parser_and_grammar_agree(source, false);
    }
}

#[test]
fn context_scope_calls_end_before_a_trailing_operator() {
    assert_parser_and_grammar_agree("cd (x) { } < []\n", true);
    assert_parser_and_grammar_agree("env (x) { } < []\n", true);
    assert_parser_and_grammar_agree("env (x) { } next\n", false);
}

#[test]
fn cd_at_the_start_of_a_binary_expression_is_not_a_scope() {
    assert_parser_and_grammar_agree(
        "let values = range(16) |> par-map(jobs: 16) { cd|i| i } |> collect()\n",
        true,
    );
}

#[test]
fn bare_exit_and_fail_do_not_end_before_arm_commas() {
    for source in ["match x { else => fail , }\n", "match x { else => exit, }\n"] {
        assert_parser_and_grammar_agree(source, false);
    }
    for source in ["fail\n", "exit\n", "match x { else => fail, }\n", "match x { else => fail \"message\", }\n", "match x { else => exit 1, }\n"] {
        assert_parser_and_grammar_agree(source, true);
    }
}

#[test]
fn stage_arguments_can_precede_grouped_inline_expressions() {
    assert_parser_and_grammar_agree("let ordered = xs |> sort-by(desc: reverse) (if .runtime_seconds <= 0 { 0 } else { .runtime_seconds })\n", true);
}

#[test]
fn bare_minus_command_arguments_preserve_source_adjacency() {
    for source in ["f -\n", "f -#comment\n", "f -1\n", "f - 1\n"] {
        assert_parser_and_grammar_agree(source, true);
    }
    assert_parser_and_grammar_agree("f - \n", false);
    for source in [
        "let result = values |> drop - - b\n",
        "run.bytes --accept= 5s --timeout= y --cpumax= a target ? |> drop - - b\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
}

#[test]
fn unknown_run_option_names_are_command_targets() {
    for source in [
        "run --text\n",
        "let stable = run.text --text \"xsht\" fmt --check $candidate\n",
        "run --timeout=1s --unknown argument\n",
        "run -- unknown argument\n",
        "run -- timeout=1s cmd\n",
        "run --timeout = 1s cmd\n",
        "run -- timeout = 1s cmd\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
    for source in [
        "run --\n",
        "run -- ?\n",
        "run --1\n",
        "run --timeout=1s --timeout=2s cmd\n",
        "run -- timeout cmd\n",
        "run -- timeout=1s -- timeout=2s cmd\n",
    ] {
        assert_parser_and_grammar_agree(source, false);
    }
}

#[test]
fn run_option_values_leave_following_words_as_command_arguments() {
    assert_parser_and_grammar_agree("run --accept= spawn - ! value? (\n@y ) ;\n", true);
    assert_parser_and_grammar_agree(
        "guard let items = run --accept= spawn process.command_argv(a, b) --timeout= 1h --cpumax= a (\ne\"HOME\" ) ? else { }\nexport stream b ( ) -> b { }\n",
        true,
    );
}

#[test]
fn spawn_and_wait_indices_reset_enclosing_expression_boundaries() {
    for source in [
        "run --timeout=spawn xs[x ?] cmd\n",
        "run --timeout=wait xs[x ?] cmd\n",
        "run --timeout=spawn loop {}[x ?] cmd\n",
        "run --timeout=spawn xs[.. x ?] cmd\n",
        "run --timeout=spawn xs[x .. y ?] cmd\n",
        "run --timeout=wait xs[x .. y ?] cmd\n",
    ] {
        let tokens = lex_grammar_tokens(source).expect("regression source lexes");
        Recognizer::new(grammar()).recognize(&tokens).expect(source);
        assert_parser_and_grammar_agree(source, true);
    }
}

#[test]
fn grouped_propagation_in_indices_is_recognized() {
    for source in ["let item = xs[(f()) ?]\n", "let item = xs[.. (f()) ?]\n", "let item = xs[(f())? ..]\n"] {
        assert_parser_and_grammar_agree(source, true);
    }
}

#[test]
fn slice_ranges_do_not_extend_pattern_names() {
    for source in ["let part = xs[y is a .. ]\n", "let part = xs[y is a .. end]\n", "let part = xs[y is Family.Variant .. ]\n"] {
        assert_parser_and_grammar_agree(source, true);
    }
    assert_parser_and_grammar_agree("let part = xs[0 . . end]\n", false);
}

#[test]
fn multiline_block_parameters_are_recognized() {
    assert_parser_and_grammar_agree("let block = { ; | c ,\n value | c }\n", true);
}

#[test]
fn duration_pattern_tests_are_recognized() {
    assert_parser_and_grammar_agree("let matches = value is 10ms\n", true);
}

#[test]
fn last_status_expression_is_rejected_by_parser_and_grammar() {
    assert_parser_and_grammar_agree("$? * $? > 0\n", false);
}

#[test]
fn deeper_generated_counterexamples_have_sound_recognition() {
    let recognizer = Recognizer::new(grammar());
    let mut disagreements = Vec::new();
    for (seed, accepted, source) in [
        ("depth 12 seed 5571 target random", false, r####"fail - b & - b as Thing as value > ! Thing | ! b as Thing as Thing as x * - b as x and items * c - Thing * b - Thing & b * b * b | value not in Thing - b == b in b not in b | b + b because - Thing / - b * Thing? as x as Thing & ! y as c is value ? == - b - - b as value as c and - b | b? < ! b > b as b >= ! b | - a as a as c | value as value as Thing as Thing and - b as items and b + b not in c when a not in

c == b +


b in a not in c is
Module [ a . c [ y ] ? ] ? ==

a in b |> c and
b is

Map [ y ] == b not in b |> b < b and b not in a is _ is items is _ is c is
y [ ] ? and x <=
a ??
b in b != b != a |> bytes.chunks *

b &
a not in Thing == b in value not in
Thing in b
"####),
        ("depth 12 seed 8371 target random", false, r####"fail - x & ! b or b < value? ?? b | b | b in b & b * b % items | x % x - b / b * b != b & x + b not in Thing - a is a . a [ Set [ Stream [ y ] [ ] ? ] [ value [ ] , Module [ a ] [ ] ? , pure ( ) -> c ] ] ? is c ? |> max as items % items | b & b and b & a & b <= y | b + b % items <= b - b + Thing * c & b | value & b <= b - b or b / b % value * b > a < Thing and a | b / Thing - y + y and b + items - b in y - value and b % b % b + b + a / b | value <= b - b because b? * - b < x & b? as y as value >= ! x & b | b * - b as y < b unless a is


value is proc ( Thing : y , ) -> proc ( ) -> c as Thing |> count ( x > x or b < c ? ) . require (

) +
value * x >= y - c * b - b -

b or x in a is _ is Result [ x ] !=

items in b == value and items - b -


b |


b and items + b is Thing . c [ ] and

b <=

b - b ??

b not in y and b != x +
b | b - b and


y + b <=


c or a + b + b +


x <=


x - y +

b |> bytes.chunks? %

Thing - x & items &


x - c > c & b +

Thing |> b in b
"####),
        ("depth 12 seed 9 target set_comprehension", false, r####"guard let items : y [ List [ proc (
) [ ] -> proc ( ) -> proc ( ) -> Thing ] [ proc ( ) [ time ] -> proc (
items : items , ... b : c , ) -> List [ value ] ? , Stream [ proc ( ... b : c , ... x : value ) -> y [ ] ] [ ] ] , pure ( ) -> items , NonEmpty [ pure ( a = c , x : proc (
) -> value , value : pure ( ) -> b ) -> List [ proc ( ) -> value ] ? ] [ ] ? , proc ( a = b and


Thing or Thing > c ??


b and Thing |> b >= value ) -> proc ( b = a |> flat-map ) [ error ] -> proc ( ) [
io ] -> pure ( ) -> b ] ? = run --accept= {

x or
Thing <= y

for x in b >= b |> flat-map } --timeout= c --cpumax= b y = e"HOME" (
( b < Thing |> each ( ) |> Thing >= b ??
b |> b > a and b >= b ?? items >= b and
Thing or value and b >= b and b ) 2>> b"x" ) | run.stream --bytes (
( x - b and


b - y | b >= value +
value ?? b == c in value not in b ?? c not in value and

c is items . x ? or b |


c >


b >=


items -

value <
b +
b |

c and value !=
value not in
b ) ) ? else {
; | x |
}

"####),
        ("depth 12 seed 9 target set_lead", false, r####"guard let items : y [ List [ proc (
) [ ] -> proc ( ) -> proc ( ) -> Thing ] [ proc ( ) [ time ] -> proc (
items : items , ... b : c , ) -> List [ value ] ? , Stream [ proc ( ... b : c , ... x : value ) -> y [ ] ] [ ] ] , pure ( ) -> items , NonEmpty [ pure ( a = c , x : proc (
) -> value , value : pure ( ) -> b ) -> List [ proc ( ) -> value ] ? ] [ ] ? , proc ( a = b and


Thing or Thing > c ??


b and Thing |> b >= value ) -> proc ( b = a |> flat-map ) [ error ] -> proc ( ) [
io ] -> pure ( ) -> b ] ? = run --accept= {

x or
Thing <= y

for x in b >= b |> flat-map } --timeout= c --cpumax= b y = e"HOME" (
( b < Thing |> each ( ) |> Thing >= b ??
b |> b > a and b >= b ?? items >= b and
Thing or value and b >= b and b ) 2>> b"x" ) | run.stream --bytes (
( x - b and


b - y | b >= value +
value ?? b == c in value not in b ?? c not in value and

c is items . x ? or b |


c >


b >=


items -

value <
b +
b |

c and value !=
value not in
b ) ) ? else {
; | x |
}
"####),
        ("depth 16 seed 3908 target random", false, r####"exit spawn run.stream --text c = fp"{a}/x" e"HOME" > & b"x" | run fp"{a}/x"? % - collect { } in - wait value. y?[ y ] & - b as x . x ? as pure ( ) -> pure ( ) -> b |> sort-by
"####),
        ("depth 16 seed 7212 target random", false, r####"a-b p"p"
continue unless ! [ b
for b in b ] | spawn run g"*.x" > & b"x" < b"x" g"*.x" | run.capture --text --cpumax= Thing Thing = e"HOME" (
@g"*.x" ) | run.capture --text (
@g"*.x" ) | run.capture --text --timeout= x --cpumax= 42 --accept= 10ms f"x" e"HOME"? as pure ( ) -> proc ( ) -> x as proc ( ... y : x , a : b
) -> Thing as proc ( ) -> pure ( ) -> value - ! tempdir c at b > b {
} . value (
) ( ) + { } as Union [ Set [ a ] ] ? as proc (
) [ process
] -> pure ( ) -> items as proc ( ) [ net , fs , process ] -> proc ( ) -> y &
! - ! value? <= ! items as b . c [ proc ( ) -> y , Module [ value ] ? , Thing [ ] , c [ ] ] ? >
process.command as pure ( ... x : x ) -> Set [ Thing ] [ ] as pure ( ... value : items , ... items : a , ... c : items ) -> proc ( ) -> Thing and
b? as pure ( ... value : a , b : c , items : x , ) -> proc ( ) -> a as Set [ Module [ a ] [ ] ] [ b , value ] &


! ! ! - b
"####),
        ("depth 16 seed 7311 target random", false, r####"cli main ( ... items : Thing . Thing , value = ! ! a as proc ( ) -> b as proc (
) [ ] -> items is Thing is y . Thing [ ] as y ) [ process ] -> value ? { fail - b >= - b and ! items > ! a % ! b <= - b / b as value as a as b | - b & c - ! b as Thing / ! c & ! b + - b as x as a / y? % y? as x as items & ! b because ! b as x | ! b & Thing as y >= b? + b as a & ! c as c > b as x unless Thing * b >= value >= b or value & b & b +

b - value is Map [ proc ( ) [ ] -> Thing , Result [ value ] ] [ ] and
y is x . b ? is Union [ x . x , b ] and
x % items - value <= x >= y } ; cli main ( ) { }
"####),
        ("depth 16 seed 8347 target random", false, r####"var { .. , x , .. } : proc ( b : proc ( ) -> Result [ NonEmpty [ pure ( ) -> items ] ? , Set [ items [ c ] ] ] [ ] ? = y | b / a >= c &
value & items >=

b %


value |

b % Thing |> max %
b != Thing not in b is

( . a ) as items as Thing is Result [ items ] [ ] and a + b + b + b is

_ is proc ( ) -> y and b >= b ) -> Stream [ pure ( ) -> Stream [ proc ( ) -> pure ( ) -> c ] [ ] ? ] ? = run.stream --bytes --accept= Thing[ y |> b ? ] items = $a @value | run --cpumax= 2m --timeout= {


value <= x and
x ?

, a >= b and b > b and c |> b |> flat-map (
) |> x < b ? }( b : a ? , ) --accept= 0o7 a = ( c |

b < c *

b or
Thing % items / y and
b -
y and b >=
b / b % b % b and

b <=
y /
b <= b +
b &
b % a | b or
a + x in y |
b != b -

a in
b -

c not in c |
b | Thing |
b not in Thing ??
c in

b |


b - b ==
Thing | b ) (
( b in items & b %


value & x - b not in

b |


a | b -
a & b or b | a * c % Thing & value in b in


c == b % items not in b not in
items |
a | b +


b / b and

b %
b & b - b %
b % a %


b >= value >


b and

b - b |
b % b <=
b +
items ?? c <=
b %
x % x > b / a |> b not in b != x in b !=
b in b != a not in Thing ?? Thing >
value and
items < b >=
b >=
b and b <= b ??
value is c . a as c ?? c >
b ) ) ?
"####),
        ("depth 16 seed 9215 target random", false, r####"on 1 [ process ,
error ] { | value , x , items
| enum y { y ( ) } ; tempdir value { } ; } run.bytes --timeout= { a <=


x |

c >=

Thing and


c == b not in items in
Thing and b <= a and b |> first >=

b >=

b and
b for b in b in b is


x [ ] ? == b not in items is b"x" as items as b as x or b in b ?? Thing is b [ ] and b <= b and b is

Set [ items ] [ ] ? and
b not in c or
a not in y is
Module [ value ] [ ] ? and b and


b <

b }?. require ( a . items [ x [ x [ a ] ? , b [ b ] ] ] ? )? --accept= x (
( - - y as proc ( ) -> items %


. value?[ .. ] (
) ( ) as pure ( ) -> y is Thing . b . y { c , .. , ..
} as c is
value ? |> sort [ b >= b |> group-by { } ?. require ( ) or
x or c ?? a >= b ] ?. require ( ) or Thing *
b &
y in items %
b /
Thing / b - b / b * b not in


a is items . value ? != b &
b *
value * y |
c not in

items / b % b is 1.5 ) ) ? |> tee ( )
"####),
        ("normal depth 7 seed 1419", false, r####"cli main ( ) [ ] { ; exit b >= b when Thing } run.status --cpumax= 2m --timeout= 0o7 --accept= a (
""?.match?.y?[ .. ]
) | run y = ( b >= b ) c = ( b >= b ) b = p"p"? (
f"x"?[ .. ] ) < b"x" ( b ) )
"####),
    ] {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        let tokens = lex_grammar_tokens(source).expect("counterexample lexes");
        let recognizes = recognizer.recognize(&tokens).is_ok();
        let parses = parsed.diagnostics.is_empty();
        eprintln!("{seed}: parses={parses}, recognizes={recognizes}, expected={accepted}");
        if parses != accepted || recognizes != accepted {
            disagreements.push(seed);
        }
    }
    assert!(disagreements.is_empty(), "counterexamples: {disagreements:?}");
}

#[test]
fn discarded_lookahead_attempts_do_not_change_generated_derivations() {
    use xsh::frontend::syntax::grammar::{Rule, Section, Term};
    use xsh::frontend::syntax::token::TokenTag;
    let terminal = |tag, glued| Item::Term(Term { class: Class::Tag(tag), glued });
    let grammar = Grammar { rules: vec![
        Rule { section: Section::Programs, name: "program", body: Item::Seq(vec![
            Item::Not(vec![vec![Term { class: Class::Tag(TokenTag::Ident), glued: false }]]),
            Item::Alt(vec![Item::Rule("discarded"), Item::Rule("retained")]),
            terminal(TokenTag::Newline, false),
        ]) },
        Rule { section: Section::Expressions, name: "discarded", body: Item::Seq(vec![terminal(TokenTag::Ident, false), terminal(TokenTag::Ident, true)]) },
        Rule { section: Section::Expressions, name: "retained", body: terminal(TokenTag::Int, false) },
    ] };
    let recognizer = Recognizer::new(&grammar);
    for seed in 0..32 {
        let mut generator = Generator::new(&grammar);
        let source = generator.sentence(Grammar::START, seed, 4).expect("a retained derivation is spellable");
        recognizer.recognize(&lex_grammar_tokens(&source).expect("retained derivation lexes")).expect("retained derivation is recognized");
        assert!(generator.expanded_rules().contains("retained"));
        assert!(!generator.expanded_rules().contains("discarded"));
        assert!(generator.targeted_sentence(Grammar::START, "discarded", seed, 4).is_none());
    }
}

#[test]
fn multiline_command_word_boundaries_are_recognized() {
    for source in ["run --timeout= spawn (x) cmd\n", "asrunsert seen == []\n", "f []\n", "f )\n", "pure f() { e { }\n", "let value = (spawn run fp\"{a}/x\")? % - collect {}\n", "f(spawn run a?)\n", "(f(spawn run a))\n", "let value = { f\ng }\n"] {
        assert_parser_and_grammar_agree(source, true);
    }
    for source in ["env {}\n", "let values = {x or\ny for a in xs}\n", "let values = {x +\ny, 1}\n", "let values = {x\n+ y, 1}\n", "run --timeout={x or\ny for a in xs} f\n", "run --timeout={x +\ny, 1}(b: 1) f\n", "fail - 1 because 2\n", "let value = spawn run fp\"{a}/x\"? % - collect {}\n", "continue unless spawn run e\"HOME\"? as pure () -> Int\n", "f(spawn run a)\n", "f a-b(1)\n", "run (\n cmd ) out )\n", "run --timeout=fp\"x\"[] cmd\n", "run --timeout= spawn (x)\n", "guard let items = run -- ? else { }\n", "{ } ; cd { { }\n", "let value = match x { E => \"\" 0 => 4 }\n"] {
        assert_parser_and_grammar_agree(source, false);
    }
}

#[test]
fn reduced_mutant_counterexamples_have_sound_recognition() {
    for (seed, accepted, source) in [
        (198, false, r####"env {}
"####),
        (535, true, r####"asrunsert seen == []
"####),
        (420, false, r####"pure f()->R[]{match 3{0=>{match 0{0=>{(match 3{E=>""0=>4})}}}}}
"####),
        (500, true, r####"proc u()->t[]{{for i in{[""]:"",[""]:""}{}match 1{V=>{for i in[""or 3in 0]{R=if m{}else{for i in[]{}E{
v=if([[]]){}else{if 0{}else{}}}}}}}}
"####),
        (678, true, r####"proc f()->t[]{{match(""){(2)=>{if.{e]}}}}}
"####),
    ] {
        eprintln!("mutant seed {seed}");
        assert_parser_and_grammar_agree(source, accepted);
    }
}

/// The continuation tokens the parser joins lines on are the grammar's.
#[test]
fn line_continuation_spellings_come_from_the_operator_table() {
    let spellings = line_continuation_spellings();
    for spelling in [
        "??", "or", "and", "==", "!=", "<", "<=", ">", ">=", "in", "not in", "+", "*", "%", ".",
        "|>",
    ] {
        assert!(
            spellings.contains(&spelling),
            "{spelling} does not continue a line"
        );
    }
    assert!(
        !spellings.contains(&"-") && !spellings.contains(&"/"),
        "a line starting with `-` or `/` begins a statement"
    );
}

#[test]
fn qualified_constructor_patterns_accept_multiple_arguments() {
    assert_parser_and_grammar_agree("match v { pair.Both(a, b) => a + b }\n", true);
    assert_parser_and_grammar_agree("if v is pair.Both(_, 2,) { f() }\n", true);
    assert_parser_and_grammar_agree("if v is pair.Both(_, , 2) { f() }\n", false);
}

/// A target-typed `.Name` pattern is accepted inside patterns and after `is`,
/// and never as the head of a match arm; the parser and the productions agree.
#[test]
fn inferred_variant_patterns_are_parsed_and_recognized_alike() {
    let recognizer = Recognizer::new(grammar());
    for source in [
        "match r {\n  Err(.Usage {message}) => f(message)\n  Ok(.Tree(depth, _)) => g(depth)\n  Ok(k.File | .Binary) => h()\n  else => i()\n}\n",
        "let found = kind is .Binary\n",
        "if kind is .Binary {\n  f()\n}\n",
        "if failure is .Rejected {status: 1, ..} {\n  f()\n}\n",
        "if let .Rejected {status, ..} = failure {\n  f(status)\n}\n",
        "let v = match r { [.A, .B] => 1, {kind: .A} => 2, else => 3 }\n",
        "let v = match level {\n  Warn if box\n    .ok => 1\n  else => 2\n}\n",
    ] {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(
            parsed.diagnostics.is_empty(),
            "the parser rejects {source:?}: {:?}",
            parsed.diagnostics
        );
        let tokens = lex_grammar_tokens(source).expect("lexes");
        assert!(
            recognizer.recognize(&tokens).is_ok(),
            "the grammar rejects {source:?}"
        );
    }
    for source in [
        "match kind {\n  .File => f()\n  else => g()\n}\n",
        "match kind {\n  File => f()\n  .Binary => g()\n}\n",
        "let v = match kind { .File => 1, else => 2 }\n",
        "let v = match kind {\n  File => 1\n  .Tree(depth) => depth\n}\n",
    ] {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == Some(DiagnosticCode::ParseInferredVariantArm)),
            "the parser does not report the arm head of {source:?}: {:?}",
            parsed.diagnostics
        );
        let tokens = lex_grammar_tokens(source).expect("lexes");
        assert!(
            recognizer.recognize(&tokens).is_err(),
            "the grammar accepts {source:?}"
        );
    }
}

/// An error family is written with `=` and `|`, and a line may break after
/// each `|`; the parser and the productions agree on it and on the braced
/// spelling that was removed.
#[test]
fn error_family_forms_are_parsed_and_recognized_alike() {
    let recognizer = Recognizer::new(grammar());
    for source in [
        "error E = A(file: Path) : NotFound | B(file: Path, message: Str) | C\n",
        "error E = A\n",
        "error E =\n    A |\n    B(code: Int) : NotFound, Timeout |\n    C : Timeout\n",
        "export error E =\n    A(file: Path,\n      message: Str) |\n    B\n",
        "error E = A\nlet x = 1\n",
        "error E = | A | B\n",
    ] {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(
            parsed.diagnostics.is_empty(),
            "the parser rejects {source:?}: {:?}",
            parsed.diagnostics
        );
        let tokens = lex_grammar_tokens(source).expect("lexes");
        assert!(
            recognizer.recognize(&tokens).is_ok(),
            "the grammar rejects {source:?}"
        );
    }
    for source in [
        "error E { A }\n",
        "error E {\n    A\n}\n",
        "export error E {\n    A\n    B\n}\n",
        "error E { }\n",
        "error E = A |\n",
        "error E = A | # note\n",
        "error E = A | | B\n",
        "error E = A |\n\nlet x = 1\n",
    ] {
        assert!(
            !Parser::parse_source_arena_only(SourceId::new(0), source)
                .diagnostics
                .is_empty(),
            "the parser accepts {source:?}"
        );
        let tokens = lex_grammar_tokens(source).expect("lexes");
        assert!(
            recognizer.recognize(&tokens).is_err(),
            "the grammar accepts {source:?}"
        );
    }
    assert!(
        !Parser::parse_source_arena_only(SourceId::new(0), "error E =\n")
            .diagnostics
            .is_empty(),
        "the parser accepts a family without a variant"
    );
}

/// `else =>` is the catch-all arm of a `match` statement or expression: the
/// parser and the productions agree that it is the last arm, takes no guard,
/// and is not a pattern.
#[test]
fn match_else_arm_forms_are_parsed_and_recognized_alike() {
    let recognizer = Recognizer::new(grammar());
    for source in [
        "match x { else => f() }\n",
        "match x {\n  1 => f()\n  else => g()\n}\n",
        "match x {\n  1 => f(),\n  else => g(),\n}\n",
        "match x {\n  1 => { f() }\n  else => { g() }\n\n}\n",
        "match x { 1 => f(), else => {} }\n",
        "match x {\n  1 => if y { f() }\n  else => g()\n}\n",
        "match x { 1 => if y { f() } else => g() }\n",
        "match x {\n  _ if y => f()\n  else => return 1\n}\n",
        "let v = match x { 1 => 2, else => 3 }\n",
        "let v = match x {\n  1 => 2\n  else => 3\n}\n",
        "let v = match x {\n  1 => 2,\n  else => { 3 },\n\n}\n",
        "let v = match x { else => {a: 1} }\n",
    ] {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(
            parsed.diagnostics.is_empty(),
            "the parser rejects {source:?}: {:?}",
            parsed.diagnostics
        );
        let tokens = lex_grammar_tokens(source).expect("lexes");
        assert!(
            recognizer.recognize(&tokens).is_ok(),
            "the grammar rejects {source:?}"
        );
    }
    for source in [
        "match x {\n  else => f()\n  1 => g()\n}\n",
        "match x {\n  else => f()\n  else => g()\n}\n",
        "match x {\n  1 => f()\n  else if y => g()\n}\n",
        "match x { Some(else) => f() }\n",
        "match x { 1 | else => f() }\n",
        "let v = match x { else => 1, 2 => 3 }\n",
        "let v = match x { 1 => 2, else if y => 3 }\n",
    ] {
        assert!(
            !Parser::parse_source_arena_only(SourceId::new(0), source)
                .diagnostics
                .is_empty(),
            "the parser accepts {source:?}"
        );
        let tokens = lex_grammar_tokens(source).expect("lexes");
        assert!(
            recognizer.recognize(&tokens).is_err(),
            "the grammar accepts {source:?}"
        );
    }
}

/// A statement that begins `name as` or `name.field as` is a conversion, as
/// one that begins `name is` is a test; neither is a command. The parser and
/// the productions agree, and a quoted `"as"` is still a command argument.
#[test]
fn statement_start_conversions_are_parsed_and_recognized_alike() {
    use xsh::frontend::syntax::arena::{ArenaExprKind, ArenaStmtKind};
    let recognizer = Recognizer::new(grammar());
    for (source, converts) in [
        ("count as UInt\n", true),
        ("row.cell as Int\n", true),
        ("row.cell.text as Int\n", true),
        ("count as UInt as Int\n", true),
        ("count as Int + 1\n", false),
        // `exit` and `fail` are names wherever they do not begin their
        // statements, and an `as` after one continues an expression.
        ("fail as Int\n", true),
        ("exit as Int\n", true),
        ("fail is Int\n", false),
        ("exit is Int\n", false),
        ("exit as Int when ready\n", false),
        ("proc f(count: Str) {\n  count as Int\n}\n", false),
        ("let kept = try { count as Int }\n", false),
        ("count \"as\" UInt\n", false),
        ("row.cell \"as\" Int\n", false),
        ("print $as\n", false),
        ("print $is\n", false),
    ] {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(
            parsed.diagnostics.is_empty(),
            "the parser rejects {source:?}: {:?}",
            parsed.diagnostics
        );
        let first = parsed
            .arena
            .statement_ids()
            .next()
            .map(|stmt| parsed.arena.arena.stmt(stmt).kind);
        let arena = &parsed.arena.arena;
        let converted = matches!(
            first,
            Some(ArenaStmtKind::Expr(expr))
                if matches!(arena.expr(expr).kind, ArenaExprKind::Convert { .. })
        );
        assert_eq!(converted, converts, "{source:?}: {first:?}");
        assert!(
            !source.contains(['"', '$']) || matches!(first, Some(ArenaStmtKind::Command(_))),
            "{source:?}: {first:?}"
        );
        let tokens = lex_grammar_tokens(source).expect("lexes");
        assert!(
            recognizer.recognize(&tokens).is_ok(),
            "the grammar rejects {source:?}"
        );
    }
    // The word after `as` is a type, never a second command argument.
    for source in ["count as\n", "count as 4\n", "row.cell as \"Int\"\n"] {
        assert!(
            !Parser::parse_source_arena_only(SourceId::new(0), source)
                .diagnostics
                .is_empty(),
            "the parser accepts {source:?}"
        );
        let tokens = lex_grammar_tokens(source).expect("lexes");
        assert!(
            recognizer.recognize(&tokens).is_err(),
            "the grammar accepts {source:?}"
        );
    }
}

#[test]
fn a_run_form_that_propagates_takes_no_call_suffix() {
    for source in [
        "let value = run a? ( )\n",
        "let value = run a < b\"x\"? ( )\n",
        "let value = spawn run a < b\"x\"? ( )\n",
    ] {
        assert_parser_and_grammar_agree(source, false);
    }
    assert_parser_and_grammar_agree("let value = run a?.lines()\n", true);
}

#[test]
fn bytes_redirection_targets_leave_the_run_its_propagation() {
    assert_parser_and_grammar_agree("atomically replace run.bytes x > b\"x\"? as y { }\n", false);
    assert_parser_and_grammar_agree("let a = run.bytes x > b\"x\"?\n", true);
}

#[test]
fn context_scopes_followed_by_conversions_and_pattern_tests_are_values() {
    for source in ["env (t)\n{ } as L\n", "cd (t)\n{ } is L\n", "env (t) { }? as L\n"] {
        assert_parser_and_grammar_agree(source, true);
    }
    assert_parser_and_grammar_agree("env (t)\n{ } as L { }\n", false);
}

#[test]
fn within_scopes_followed_by_an_operator_or_postfix_are_values() {
    for source in [
        "within y { ; } in . ( )\n",
        "within 10ms { } ?. y\n",
        "within x { } + 1\n",
        "within 1h { } [ 0 ]\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
}

#[test]
fn a_test_name_head_is_a_declaration_never_a_command() {
    assert_parser_and_grammar_agree("test b { }\n", true);
    assert_parser_and_grammar_agree("test -f x\n", true);
    assert_parser_and_grammar_agree("test b ( a < c )\n", false);
    assert_parser_and_grammar_agree("test b\n", false);
}

#[test]
fn a_wait_operand_reads_a_typed_codec_call() {
    assert_parser_and_grammar_agree("let x = wait codec.read_as(f, p, Str)\n", true);
    assert_parser_and_grammar_agree("let x = wait codec.read_as(f, p, Str).items\n", true);
    assert_parser_and_grammar_agree(
        r####"export stream y (
) { ; ; ; | x , Thing , value | e"HOME" = run ( c is Thing ? ) | run.status (
( b ) ) ? } e"HOME" = run.status -- timeout = 0o7 -- accept = items -- cpumax = wait codec . read_as ( format : y > Thing ? , path : c <= Thing ? ,
pure ( ) -> proc ( ) -> a ). items @g"*.x" ? unless ! c < ! ! - Thing
"####,
        true,
    );
}

#[test]
fn a_run_form_propagation_does_not_continue_with_a_member() {
    assert_parser_and_grammar_agree("let v = run a ?. x\n", false);
    assert_parser_and_grammar_agree("defer run a ?. x\n", false);
    assert_parser_and_grammar_agree("let v = (run a ?).x\n", true);
    assert_parser_and_grammar_agree("let v = run a ? |> count()\n", true);
    assert_parser_and_grammar_agree("let v = run a |> count() ?\n", true);
    assert_parser_and_grammar_agree("for line in run.text @words?.lines() { }\n", true);
}

#[test]
fn empty_parentheses_are_unit() {
    for source in ["let u = ()\n", "match r {\n  Ok(_) => ()\n  else => f()\n}\n"] {
        assert_parser_and_grammar_agree(source, true);
    }
}

#[test]
fn if_after_a_control_statement_guards_it() {
    for source in [
        "exit 1 if failed\n",
        "return x if done\n",
        "return if a { 1 } else { 2 }\n",
        "break 3 if done\n",
        "break if a { 1 } else { 2 }\n",
        "continue if done\n",
        "fail \"no\" if bad\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
}

#[test]
fn angle_closes_square_type_arguments_in_a_declared_type() {
    for source in [
        "let xs: List[Int> = []\n",
        "let m: Map[Str, List[Int>> = {}\n",
        "let deep: List[List[Int>> = []\n",
        "type Pair[A, B] = {first: A, second: B}\nlet p: Pair[Int, Str>? = null\n",
        "proc f(xs: List[Int>) -> Map[Str, List[Int>> { {} }\n",
        "type Rows = List[Row>\n",
        "let big = a > b\n",
    ] {
        assert_parser_and_grammar_agree(source, true);
    }
    // Inside an expression, and in a callable type, a type's `[` closes
    // with `]` only; a `>>` must have two lists to close.
    for source in [
        "let xs: List[> = []\n",
        "let ok = x is List[Int>\n",
        "let n = x as List[Int>\n",
        "let f: proc(xs: List[Int>) -> Int = g\n",
        "let xs: List[Int>> = []\n",
    ] {
        assert_parser_and_grammar_agree(source, false);
    }
}

#[test]
fn a_type_name_before_a_range_is_not_a_qualified_name() {
    assert_parser_and_grammar_agree("let v = c[y as T ..]\n", true);
    assert_parser_and_grammar_agree("let v = c[y as T.U ..]\n", true);
}

#[test]
fn an_error_facet_before_a_range_is_not_a_qualified_facet() {
    assert_parser_and_grammar_agree("let v = c[y is is f ..]\n", true);
    assert_parser_and_grammar_agree("let v = x is Err(is a.b)\n", true);
}

/// One JSON line of the Lean corpus: the grammar tokens of a part and whether
/// the parser accepts it. Tokens are `[tag, keyword, text, glued, next_glued, next_line_break]`
/// with tags and keywords as positions in `TokenTag::ALL` and `Keyword::ALL`
/// (`-1` for no keyword).
fn lean_corpus_line(
    source: &str,
    tokens: &[xsh::frontend::syntax::grammar::GrammarToken<'_>],
    accepted: bool,
) -> String {
    use std::fmt::Write as _;
    use xsh::frontend::syntax::token::{Keyword, TokenTag};
    fn string(out: &mut String, text: &str) {
        out.push('"');
        for c in text.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                c if (c as u32) < 0x20 => {
                    let _ = write!(out, "\\u{:04x}", c as u32);
                }
                c => out.push(c),
            }
        }
        out.push('"');
    }
    let mut line = String::from("{\"source\":");
    string(&mut line, source);
    let _ = write!(line, ",\"accepted\":{accepted},\"tokens\":[");
    for (index, token) in tokens.iter().enumerate() {
        if index > 0 {
            line.push(',');
        }
        let tag = TokenTag::ALL.iter().position(|tag| *tag == token.tag).expect("listed tag");
        let keyword = token
            .keyword
            .map_or(-1, |keyword| Keyword::ALL.iter().position(|k| *k == keyword).expect("listed keyword") as i64);
        let _ = write!(line, "[{tag},{keyword},");
        string(&mut line, token.text);
        let _ = write!(line, ",{},{},{}]", token.glued, token.next_glued, token.next_line_break);
    }
    line.push_str("],\"lookaheads\":\"");
    line.push_str(&lookahead_record(tokens));
    line.push_str("\"}");
    line
}

/// The Rust lookaheads at every position of `tokens`, nine characters each:
/// `name_statement_matches` for the expression, command, proc-command and ctx-block
/// forms, `argument_starts_chain` attached and spaced (`0` or `1`), and
/// `context_scope_suffix_lookahead` (`n` for none, else `0` or `1`), and
/// `run_option_grouped_boundary` in ordinary and run-option context.
/// `formal/scripts/GrammarCorpus.lean` checks each against `Lookahead.lean`.
fn lookahead_record(tokens: &[xsh::frontend::syntax::grammar::GrammarToken<'_>]) -> String {
    use xsh::frontend::syntax::grammar::{
        NameStatementForm, argument_starts_chain, context_scope_suffix_lookahead, name_statement_matches,
        run_option_grouped_boundary,
    };
    let bit = |value: bool| if value { '1' } else { '0' };
    let mut out = String::with_capacity(tokens.len() * 9);
    for position in 0..tokens.len() {
        let peek = |offset: usize| tokens.get(position + offset).copied();
        for form in [NameStatementForm::Expression, NameStatementForm::Command, NameStatementForm::ProcCommand, NameStatementForm::Context] {
            out.push(bit(name_statement_matches(form, peek)));
        }
        out.push(bit(argument_starts_chain(peek, true)));
        out.push(bit(argument_starts_chain(peek, false)));
        out.push(context_scope_suffix_lookahead(peek).map_or('n', bit));
        out.push(bit(run_option_grouped_boundary(false, peek(0))));
        out.push(bit(run_option_grouped_boundary(true, peek(0))));
    }
    out
}

/// Writes `.work/grammar-corpus.jsonl` for `formal/scripts/GrammarCorpus.lean`:
/// every top-level part of every repository source the parser accepts,
/// generated sentences, and the sources the parser rejects, each with the
/// parser's verdict and the Rust lookaheads at every position.
#[test]
#[ignore = "writes the Lean grammar corpus to .work"]
fn write_lean_grammar_corpus() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut paths = Vec::new();
    xsh_files(root, &mut paths);
    paths.sort();
    let mut lines = Vec::new();
    for path in &paths {
        let Ok(source) = std::fs::read_to_string(path) else { continue };
        if !Parser::parse_source_arena_only(SourceId::new(0), &source).diagnostics.is_empty() {
            continue;
        }
        let tokens = lex_grammar_tokens(&source).expect("a parsed source lexes cleanly");
        let name = path.strip_prefix(root).unwrap_or(path).display().to_string();
        for (index, part) in top_level_parts(&tokens).into_iter().enumerate() {
            lines.push(lean_corpus_line(&format!("{name}#{index}"), part, true));
        }
    }
    let grammar = grammar();
    let recognizer = Recognizer::new(grammar);
    for depth in SENTENCE_DEPTHS {
        for seed in 0..200 {
            let mut generator = Generator::new(grammar);
            let Some(source) = generator.sentence(Grammar::START, seed, depth) else { continue };
            let Some(tokens) = lex_grammar_tokens(&source) else { continue };
            if recognizer.recognize(&tokens).is_err()
                || !Parser::parse_source_arena_only(SourceId::new(0), &source).diagnostics.is_empty()
            {
                continue;
            }
            lines.push(lean_corpus_line(&format!("generated:{depth}:{seed}"), &tokens, true));
        }
    }
    for (index, source) in PARSER_REJECTED.iter().enumerate() {
        let tokens = lex_grammar_tokens(source).expect("lexes");
        lines.push(lean_corpus_line(&format!("rejected:{index}"), &tokens, false));
    }
    for (index, source) in ["run /tmp/0otmp/true\n", "run printf /tmp/0o/0o9 /tmp/0xwork /tmp/0bwork\n"].iter().enumerate() {
        assert_parser_and_grammar_agree(source, true);
        let tokens = lex_grammar_tokens(source).expect("bare command word lexes");
        lines.push(lean_corpus_line(&format!("octal-path:{index}"), &tokens, true));
    }
    for (sources, accepted) in [(PARAMETER_COMMENTS_ACCEPTED, true), (PARAMETER_COMMENTS_REJECTED, false)] {
        for (index, source) in sources.iter().enumerate() {
            assert_parser_and_grammar_agree(source, accepted);
            let tokens = lex_grammar_tokens(source).expect("parameter comment case lexes");
            lines.push(lean_corpus_line(&format!("parameter-comments:{accepted}:{index}"), &tokens, accepted));
        }
    }
    // Preserve the parser's actual verdict for the independent Lean corpus.
    // Do not skip a source because the generated Rust grammar disagrees.
    for &(name, source, _) in MEMBER_NEWLINE_REGRESSIONS {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        let tokens = lex_grammar_tokens(source).expect("member newline regression lexes");
        lines.push(lean_corpus_line(&format!("member-newline:{name}"), &tokens, parsed.diagnostics.is_empty()));
    }
    let out = root.join(".work/grammar-corpus.jsonl");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    std::fs::write(&out, lines.join("\n") + "\n").unwrap();
    eprintln!("wrote {} corpus parts to {}", lines.len(), out.display());
}
