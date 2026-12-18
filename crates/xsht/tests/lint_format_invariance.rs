//! Formatting must not change what the linter reports.
//!
//! Each corpus is linted as written and after `xsht fmt` (or after layout-only
//! perturbations). Diagnostics are compared as multisets keyed by file, code,
//! and the ordinal of the first significant token at the reported location.
//! Grouping delimiters, separators, comments, and newlines are not significant, so the
//! anchor survives the layout changes the formatter is allowed to make.
//!
//! `check.redundant-parens` judges source parentheses, which formatting
//! removes: it is excluded from the comparison, and formatted output must
//! have none.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use tempfile::TempDir;
use xsh::frontend::source::SourceId;
use xsh::frontend::syntax::arena::{ArenaExprKind, ExprId};
use xsh::frontend::syntax::grouping::mixes_logical;
use xsh::frontend::syntax::lexer::Lexer;
use xsh::frontend::syntax::parser::Parser;
use xsh::frontend::syntax::token::{TokenTable, TokenTag};
use xsht::format::{FormattedReference, Formatter};

#[derive(Clone)]
struct Anchor {
    offset: usize,
    class: String,
    location: String,
}

type DiagnosticSet = BTreeMap<(String, String), Vec<Anchor>>;

const REDUNDANT_PARENS: &str = "[check.redundant-parens]";

/// Removes the source-parenthesis diagnostics, returning their locations.
fn without_redundant_parens(diagnostics: &mut DiagnosticSet) -> Vec<String> {
    let mut removed = Vec::new();
    diagnostics.retain(|(_, code), anchors| {
        let redundant = code.ends_with(REDUNDANT_PARENS);
        if redundant {
            removed.extend(anchors.iter().map(|anchor| anchor.location.clone()));
        }
        !redundant
    });
    removed
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

fn copy_corpus(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).expect("read corpus directory") {
        let entry = entry.expect("read corpus entry");
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let target = to.join(&*name);
        if entry.file_type().expect("corpus entry type").is_dir() {
            if matches!(&*name, "target" | ".git" | ".claude" | ".work") {
                continue;
            }
            copy_corpus(&path, &target);
        } else if (name.ends_with(".xsh") && !name.ends_with(".erased.xsh"))
            || name == "xsht-config.ini"
        {
            fs::create_dir_all(to).expect("create corpus copy directory");
            fs::copy(&path, &target).expect("copy corpus file");
        }
    }
}

fn xsh_files(root: &Path, output: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(root).expect("read corpus directory") {
        let path = entry.expect("read corpus entry").path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == ".work") {
                continue;
            }
            xsh_files(&path, output);
        } else if path.extension().is_some_and(|extension| extension == "xsh") {
            output.push(path);
        }
    }
}

fn config_glob_matches(pattern: &[&str], path: &[&str]) -> bool {
    fn segment(pattern: &[u8], value: &[u8]) -> bool {
        match pattern {
            [] => value.is_empty(),
            [b'*', rest @ ..] => segment(rest, value) || (!value.is_empty() && segment(pattern, &value[1..])),
            [first, rest @ ..] => !value.is_empty() && *first == value[0] && segment(rest, &value[1..]),
        }
    }
    match pattern {
        [] => path.is_empty(),
        ["**"] => true,
        ["**", rest @ ..] => config_glob_matches(rest, path)
            || (!path.is_empty() && config_glob_matches(pattern, &path[1..])),
        [first, rest @ ..] => !path.is_empty()
            && segment(first.as_bytes(), path[0].as_bytes())
            && config_glob_matches(rest, &path[1..]),
    }
}

fn lint_included_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    xsh_files(root, &mut files);
    let mut configs = BTreeMap::new();
    files.retain(|file| {
        let mut directory = file.parent();
        while let Some(dir) = directory.filter(|dir| dir.starts_with(root)) {
            let excludes = configs.entry(dir.to_path_buf()).or_insert_with(|| {
                let config = xsh::frontend::load::read_project_config(&dir.join("xsht-config.ini"))
                    .expect("read lint config");
                match config.as_ref().and_then(|fields| fields.get("exclude")) {
                    Some(xsh::execution::value::Value::Str(value)) => value.lines().map(str::to_owned).collect::<Vec<_>>(),
                    _ => Vec::new(),
                }
            });
            let relative = file.strip_prefix(dir).expect("file below config directory").to_string_lossy();
            let parts = relative.split('/').collect::<Vec<_>>();
            if excludes.iter().any(|pattern| config_glob_matches(&pattern.split('/').collect::<Vec<_>>(), &parts)) {
                return false;
            }
            directory = dir.parent();
        }
        true
    });
    files
}

#[cfg(unix)]
#[test]
fn lint_corpus_copy_and_discovery_skip_work_tree() {
    let scratch = TempDir::new().expect("scratch directory");
    let source = scratch.path().join("corpus");
    let copy = scratch.path().join("copy");
    fs::create_dir_all(&source).expect("create fake corpus");
    let corpus_source = source.join("source.xsh");
    fs::write(&corpus_source, "print \"source\"\n").expect("write corpus source");
    let blocked = source.join(".work/tmp/blocked");
    fs::create_dir_all(&blocked).expect("create unreadable scratch child");
    fs::write(blocked.join("scratch.xsh"), "print \"scratch\"\n")
        .expect("write scratch source");
    let _restore = std::mem::DropGuard::new(blocked.clone(), |path| {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .expect("restore scratch directory permissions");
    });
    fs::set_permissions(&blocked, fs::Permissions::from_mode(0o0))
        .expect("make scratch child unreadable");

    copy_corpus(&source, &copy);
    assert!(!copy.join(".work").exists());
    assert_eq!(
        fs::read_to_string(copy.join("source.xsh")).expect("read copied corpus source"),
        "print \"source\"\n"
    );

    let mut paths = Vec::new();
    xsh_files(&source, &mut paths);
    paths.sort();
    assert_eq!(paths, vec![corpus_source]);
}

fn xsht(root: &Path, args: &[&str]) -> std::process::Output {
    xsht_with_modules(root, args, None)
}

/// Runs `xsht` with `modules` as its whole `XSH_MODULE_PATH`, or with none.
fn xsht_with_modules(root: &Path, args: &[&str], modules: Option<&Path>) -> std::process::Output {
    let mut command = Command::new(test_bin!("xsht"));
    command.args(args).current_dir(root);
    match modules {
        Some(modules) => command.env("XSH_MODULE_PATH", modules),
        None => command.env_remove("XSH_MODULE_PATH"),
    };
    command.output().expect("run xsht")
}

fn significant(tag: TokenTag) -> bool {
    !matches!(
        tag,
        TokenTag::Comment
            | TokenTag::Newline
            | TokenTag::LParen
            | TokenTag::RParen
            | TokenTag::LBrace
            | TokenTag::RBrace
            | TokenTag::Comma
            | TokenTag::Semicolon
            | TokenTag::Eof
    )
}

/// A corpus file lexed once for all of its diagnostics.
struct LexedFile {
    source: String,
    line_starts: Vec<usize>,
    tokens: TokenTable,
    token_starts: Vec<usize>,
}

impl LexedFile {
    fn read(path: &Path) -> Self {
        let source = fs::read_to_string(path).unwrap_or_default();
        let line_starts = std::iter::once(0)
            .chain(source.match_indices('\n').map(|(index, _)| index + 1))
            .collect();
        let tokens = Lexer::new(SourceId::new(0), &source)
            .lex_compact()
            .token_table;
        let token_starts = (0..tokens.len())
            .map(|index| tokens.start_at(index).expect("token start"))
            .collect();
        Self {
            source,
            line_starts,
            tokens,
            token_starts,
        }
    }

    /// Byte offset of the first significant token at or after a 1-based line and
    /// character column, plus a spelling-independent class for that token: names
    /// keep their text, while literals collapse to one class because the formatter
    /// owns their quoting, escapes, and block layout.
    fn anchor(&self, line: usize, column: usize) -> (usize, String) {
        let Self {
            source,
            line_starts,
            tokens,
            token_starts,
        } = self;
        let line_start = line_starts
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(source.len());
        let offset = source[line_start..]
            .char_indices()
            .nth(column.saturating_sub(1))
            .map_or(source.len(), |(index, _)| line_start + index);
        let text = |index: usize| {
            let start = token_starts[index];
            source[start..tokens.end_at(index, source).unwrap_or(start)]
                .trim_start_matches('$')
                .to_owned()
        };
        let first = token_starts.partition_point(|&start| start < offset);
        for (index, &start) in token_starts.iter().enumerate().skip(first) {
            let tag = tokens.tag_at(index).expect("token tag");
            if !significant(tag) {
                continue;
            }
            let class = match tag {
                TokenTag::String
                | TokenTag::PathString
                | TokenTag::GlobString
                | TokenTag::FmtString
                | TokenTag::PathFmtString
                | TokenTag::Bytes
                | TokenTag::Regex
                | TokenTag::Int
                | TokenTag::Float
                | TokenTag::Duration => "literal".to_owned(),
                TokenTag::DollarLBrace if index + 1 < tokens.len() => text(index + 1),
                _ => text(index),
            };
            return (start, class);
        }
        (source.len(), String::new())
    }
}

fn redundant_parens_are_the_only_check_errors(diagnostics: &DiagnosticSet) -> bool {
    let has_redundant_parens = diagnostics
        .keys()
        .any(|(_, code)| code.ends_with(REDUNDANT_PARENS));
    let only_lint_and_redundant_parens_errors = diagnostics.keys().all(|(_, code)| {
        !code.starts_with("err[")
            || code.starts_with("err[lint.")
            || code.ends_with(REDUNDANT_PARENS)
    });
    has_redundant_parens && only_lint_and_redundant_parens_errors
}

fn lint_status_is_acceptable(
    status: Option<i32>,
    historical: bool,
    diagnostics: &DiagnosticSet,
) -> bool {
    status.is_some_and(|code| {
        code <= 1
            || (code == 2
                && (historical || redundant_parens_are_the_only_check_errors(diagnostics)))
    })
}

fn diagnostics_for(codes: &[&str]) -> DiagnosticSet {
    codes
        .iter()
        .map(|code| {
            (
                (String::from("main.xsh"), String::from(*code)),
                Vec::new(),
            )
        })
        .collect()
}

fn lint_tree(root: &Path, historical: bool) -> DiagnosticSet {
    lint_tree_with_modules(root, historical, None)
}

fn lint_tree_with_modules(
    root: &Path,
    historical: bool,
    modules: Option<&Path>,
) -> DiagnosticSet {
    let output = xsht_with_modules(root, &["lint"], modules);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let prefix = format!(
        "{}/",
        root.canonicalize()
            .expect("canonical corpus root")
            .display()
    );
    let mut diagnostics = DiagnosticSet::new();
    let mut files = BTreeMap::<String, LexedFile>::new();
    let mut lines = stderr.lines();
    while let Some(line) = lines.next() {
        let Some((head, _)) = line.split_once("]: ") else {
            continue;
        };
        let Some((severity, code)) = head.split_once('[') else {
            continue;
        };
        if severity.is_empty() || !severity.chars().all(|ch| ch.is_ascii_lowercase()) {
            continue;
        }
        let Some(location) = lines.next() else { break };
        let mut parts = location.trim().rsplitn(3, ':');
        let (Some(column), Some(line_number), Some(path)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (Ok(line_number), Ok(column)) = (line_number.parse::<usize>(), column.parse::<usize>())
        else {
            continue;
        };
        let path = Path::new(path)
            .canonicalize()
            .map_or_else(|_| path.to_owned(), |path| path.display().to_string());
        let path = path.strip_prefix(&prefix).unwrap_or(&path).to_owned();
        let (offset, class) = files
            .entry(path.clone())
            .or_insert_with(|| LexedFile::read(&root.join(&path)))
            .anchor(line_number, column);
        diagnostics
            .entry((path.clone(), format!("{severity}[{code}]")))
            .or_default()
            .push(Anchor {
                offset,
                class,
                location: format!("{path}:{line_number}:{column}"),
            });
    }
    for anchors in diagnostics.values_mut() {
        anchors.sort_by_key(|anchor| anchor.offset);
    }
    let status = output.status.code();
    assert!(
        lint_status_is_acceptable(status, historical, &diagnostics),
        "xsht lint failed in {}:\n{stderr}",
        root.display()
    );
    diagnostics
}

/// Formatting keeps nodes in source order, so per file and code the ordered
/// anchor classes identify the reported nodes without depending on positions.
fn assert_same_diagnostics(corpus: &str, expected: &DiagnosticSet, actual: &DiagnosticSet) {
    let mut report = Vec::new();
    for key in expected
        .keys()
        .chain(actual.keys().filter(|key| !expected.contains_key(*key)))
    {
        let before = expected.get(key).map_or(&[][..], Vec::as_slice);
        let after = actual.get(key).map_or(&[][..], Vec::as_slice);
        let classes = |anchors: &[Anchor]| {
            anchors
                .iter()
                .map(|anchor| anchor.class.clone())
                .collect::<Vec<_>>()
        };
        if classes(before) != classes(after) {
            let describe = |anchors: &[Anchor]| {
                anchors
                    .iter()
                    .map(|anchor| format!("{} `{}`", anchor.location, anchor.class))
                    .collect::<Vec<_>>()
            };
            report.push(format!(
                "{}: before {:?}, after {:?}",
                key.1,
                describe(before),
                describe(after)
            ));
        }
    }
    assert!(
        report.is_empty(),
        "{corpus}: lint diagnostics depend on layout in {} file/code group(s):\n{}",
        report.len(),
        report.join("\n")
    );
}

/// Diagnostics for an unchanged copy of `corpus`, without the
/// source-parenthesis judgments that formatting is allowed to change.
fn written_lints(corpus: &Path, historical: bool, modules: Option<&Path>) -> DiagnosticSet {
    let scratch = TempDir::new().expect("scratch directory");
    copy_corpus(corpus, scratch.path());
    let mut diagnostics = lint_tree_with_modules(scratch.path(), historical, modules);
    without_redundant_parens(&mut diagnostics);
    diagnostics
}

/// The repository corpus as written, linted once for every test that compares
/// a rewritten copy against it.
fn repository_lints() -> DiagnosticSet {
    static LINTS: OnceLock<DiagnosticSet> = OnceLock::new();
    LINTS
        .get_or_init(|| written_lints(&workspace_root(), false, None))
        .clone()
}

/// Runs `baseline` beside `rewritten`; the two lint independent corpus copies,
/// so overlapping them halves the wall time of each comparison.
fn alongside<T: Send>(
    baseline: impl FnOnce() -> DiagnosticSet + Send,
    rewritten: impl FnOnce() -> T,
) -> (DiagnosticSet, T) {
    thread::scope(|scope| {
        let baseline = scope.spawn(baseline);
        let rewritten = rewritten();
        (
            baseline
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            rewritten,
        )
    })
}

/// Lints `corpus` as written (through `baseline`) and after `xsht fmt`,
/// requiring equal diagnostics. A `historical` corpus may hold files that no
/// longer check; `xsht fmt` leaves those unchanged, so their diagnostics
/// compare equal.
fn assert_formatting_preserves_lints(
    name: &str,
    corpus: &Path,
    historical: bool,
    modules: Option<&Path>,
    baseline: impl FnOnce() -> DiagnosticSet + Send,
) -> usize {
    let scratch = TempDir::new().expect("scratch directory");
    let formatted = scratch.path().join("formatted");
    copy_corpus(corpus, &formatted);
    let (before, (mut after, refused)) = alongside(baseline, || {
        let fmt = xsht_with_modules(&formatted, &["fmt"], modules);
        let stderr = String::from_utf8_lossy(&fmt.stderr);
        let check_refusals_only = stderr
            .lines()
            .filter(|line| line.starts_with("err["))
            .all(|line| line.starts_with("err[check."));
        assert!(
            fmt.status.success() || (historical && check_refusals_only),
            "xsht fmt failed for {name}:\n{stderr}"
        );
        let prefix = format!(
            "{}/",
            formatted
                .canonicalize()
                .expect("canonical corpus root")
                .display()
        );
        let refused: Vec<String> = stderr
            .lines()
            .zip(stderr.lines().skip(1))
            .filter(|(header, _)| header.starts_with("err["))
            .filter_map(|(_, location)| location.trim().rsplitn(3, ':').nth(2))
            .map(|path| path.trim_prefix(&prefix).to_owned())
            .collect();
        (lint_tree_with_modules(&formatted, historical, modules), refused)
    });
    let mut remaining = without_redundant_parens(&mut after);
    remaining.retain(|location| {
        !refused
            .iter()
            .any(|path| location.starts_with(&format!("{path}:")))
    });
    assert!(
        remaining.is_empty(),
        "{name}: formatted output keeps redundant parentheses at {remaining:?}"
    );
    assert_same_diagnostics(name, &before, &after);
    before.values().map(Vec::len).sum()
}

#[derive(Clone)]
struct Insertion {
    offset: usize,
    // Closers sort before openers at one offset so nested groups stay balanced.
    order: u8,
    text: &'static str,
    // Source bytes replaced by `text`; equal to `offset` for a pure insertion.
    end: usize,
}

fn apply(source: &str, edits: &[Insertion]) -> String {
    let mut edits = edits.to_vec();
    edits.sort_by_key(|edit| (edit.offset, edit.order));
    let mut output = String::with_capacity(source.len() + edits.len() * 2);
    let mut cursor = 0;
    for edit in edits {
        // A line join may consume bytes where a later layout edit was placed.
        // Sorted order gives overlapping edits a deterministic winner.
        if edit.offset < cursor {
            continue;
        }
        output.push_str(&source[cursor..edit.offset]);
        output.push_str(edit.text);
        cursor = edit.end;
    }
    output.push_str(&source[cursor..]);
    output
}

/// Adds redundant parentheses around operands, breaks lines after binary
/// operators, doubles existing blank lines, and joins bracketed lines. Only edits that the formatter
/// erases are kept, so the perturbed file is the same program modulo layout.
fn perturb_layout(source: &str) -> Option<String> {
    let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
    let canonical = Formatter::new().format_parsed_source(source, &parsed);
    if !canonical.diagnostics.is_empty() {
        return None;
    }
    let reference = Formatter::formatted_reference(SourceId::new(0), &canonical.formatted)
        .expect("verified canonical output parses");
    let arena = &parsed.arena.arena;
    let in_source = |span: xsh::frontend::source::Span| {
        span.source_id == SourceId::new(0)
            && span.start() < span.end()
            && span.end() <= source.len()
    };
    let mut parens = Vec::new();
    let mut breaks = Vec::new();
    for index in 0..arena.expr_tags.len() {
        let ArenaExprKind::Binary { op, left, right } = arena.expr(ExprId::from_index(index)).kind
        else {
            continue;
        };
        for operand in [left, right] {
            let span = arena.expr(operand).span;
            // Implicit-receiver shorthand such as `.name` must lead its stage,
            // and grouping a mixed `and`/`or`/`??` operand resolves a diagnostic.
            if in_source(span)
                && !source[span.range()].starts_with('.')
                && !mixes_logical(op, &arena.expr(operand).kind)
            {
                parens.push(vec![
                    Insertion {
                        offset: span.start(),
                        order: 1,
                        text: "(",
                        end: span.start(),
                    },
                    Insertion {
                        offset: span.end(),
                        order: 0,
                        text: ")",
                        end: span.end(),
                    },
                ]);
            }
        }
        let span = arena.expr(right).span;
        if in_source(span) && in_source(arena.expr(left).span) {
            breaks.push(vec![Insertion {
                offset: span.start(),
                order: 2,
                text: "\n",
                end: span.start(),
            }]);
        }
    }
    let tokens = Lexer::new(SourceId::new(0), source)
        .lex_compact()
        .token_table;
    let mut blank_lines = Vec::new();
    for index in 1..tokens.len() {
        if tokens.tag_at(index - 1) == Some(TokenTag::Newline)
            && tokens.tag_at(index) == Some(TokenTag::Newline)
        {
            let offset = tokens.start_at(index).expect("token start");
            blank_lines.push(vec![Insertion {
                offset,
                order: 3,
                text: "\n",
                end: offset,
            }]);
        }
    }
    // Join lines inside parentheses and brackets, where breaks are layout only.
    let mut joins = Vec::new();
    let mut depth = 0usize;
    for index in 0..tokens.len() {
        match tokens.tag_at(index) {
            Some(TokenTag::LParen | TokenTag::LBracket) => depth += 1,
            Some(TokenTag::RParen | TokenTag::RBracket) => depth = depth.saturating_sub(1),
            Some(TokenTag::Newline)
                if depth > 0
                    && index > 0
                    && tokens.tag_at(index - 1) != Some(TokenTag::Comment) =>
            {
                let offset = tokens.start_at(index).expect("token start");
                let end = offset
                    + source[offset..]
                        .find(|ch: char| !ch.is_whitespace())
                        .unwrap_or(source.len() - offset);
                joins.push(vec![Insertion {
                    offset,
                    order: 4,
                    text: " ",
                    end,
                }]);
            }
            _ => {}
        }
    }
    let mut accepted = Vec::new();
    for groups in [parens, breaks, blank_lines, joins] {
        accept_layout_edits(
            source,
            &reference,
            &mut accepted,
            &groups,
            &mut (48usize / (1 + source.len() / 16_384)).max(4),
        );
    }
    (!accepted.is_empty()).then(|| apply(source, &accepted))
}

#[test]
fn cached_layout_reference_agrees_with_verified_formatting() {
    let formatter = Formatter::new();
    let id = SourceId::new(0);
    let expected = formatter.format_source(id, "let n = 1 + 2\n").formatted;
    let reference = Formatter::formatted_reference(id, &expected).expect("valid canonical source");
    for (source, accepted) in [
        (expected.as_str(), true),
        ("let n=1+2\n", true),
        ("let n = (1) + (2)\n", true),
        ("let n = 1 + 3\n", false),
        ("let n = (1 +\n", false),
    ] {
        let verified = formatter.format_source(id, source);
        assert_eq!(verified.diagnostics.is_empty() && verified.formatted == expected, accepted, "{source}");
        assert_eq!(formatter.matches_formatted_reference(source, &reference), accepted, "{source}");
    }
}

#[test]
fn layout_perturbation_handles_blank_lines_inside_brackets() {
    let source = "let rows = [\n  1,\n\n  2,\n]\n";
    let canonical = Formatter::new().format_source(SourceId::new(0), source);
    assert!(canonical.diagnostics.is_empty(), "{:?}", canonical.diagnostics);

    let perturbed = perturb_layout(source).expect("fixture accepts layout perturbations");
    assert_ne!(perturbed, source);
    let reformatted = Formatter::new().format_source(SourceId::new(0), &perturbed);
    assert!(reformatted.diagnostics.is_empty(), "{:?}", reformatted.diagnostics);
    assert_eq!(reformatted.formatted, canonical.formatted);
}

#[test]
fn layout_perturbation_keeps_existing_lint_errors() {
    const SOURCE: &str = r#"pure text() -> Str { "" }
pure parse(text: Str) -> Str {
  if text == "" { return "" }
  text
}
print ${parse("0")}
"#;
    let scratch = TempDir::new().expect("scratch directory");
    let baseline = scratch.path().join("baseline");
    let perturbed = scratch.path().join("perturbed");
    fs::create_dir_all(&baseline).expect("create baseline directory");
    fs::create_dir_all(&perturbed).expect("create perturbed directory");
    fs::write(baseline.join("main.xsh"), SOURCE).expect("write baseline source");
    let source = perturb_layout(SOURCE).expect("fixture accepts layout perturbations");
    assert_ne!(source, SOURCE);
    fs::write(perturbed.join("main.xsh"), source).expect("write perturbed source");

    let before = lint_tree(&baseline, false);
    let shadowing = (String::from("main.xsh"), String::from("err[lint.shadowing]"));
    assert!(before.contains_key(&shadowing));
    let mut after = lint_tree(&perturbed, false);
    without_redundant_parens(&mut after);
    assert_same_diagnostics("shadowing fixture", &before, &after);
}

/// Reduced from `tests/xsh/stdlib/hash_stream.xsh` at `a7c0f6b0b`: the layout
/// perturbation wraps comparison operands in parentheses, and a checker error
/// for them hid the finding on the declaration.
#[test]
fn layout_perturbation_keeps_implicit_message_findings() {
    const SOURCE: &str = "error Producer = Stopped(message: Str)\n\nproc fail() -> Result[Int] {\n  return Err(Producer.Stopped(\"gone\"))\n}\nlet total = 1 + 2 == 3\nprint \"${total}\"\n";
    let scratch = TempDir::new().expect("scratch directory");
    let baseline = scratch.path().join("baseline");
    let perturbed = scratch.path().join("perturbed");
    fs::create_dir_all(&baseline).expect("create baseline directory");
    fs::create_dir_all(&perturbed).expect("create perturbed directory");
    fs::write(baseline.join("main.xsh"), SOURCE).expect("write baseline source");
    let source = perturb_layout(SOURCE).expect("fixture accepts layout perturbations");
    assert!(source.contains("(1 + 2)") || source.contains("(3)"), "{source}");
    fs::write(perturbed.join("main.xsh"), source).expect("write perturbed source");

    let before = lint_tree(&baseline, false);
    let finding = (
        String::from("main.xsh"),
        String::from("warn[lint.prefer-implicit-message]"),
    );
    assert!(before.contains_key(&finding), "{:?}", before.keys());
    let mut after = lint_tree(&perturbed, false);
    without_redundant_parens(&mut after);
    assert_same_diagnostics("implicit message fixture", &before, &after);
}

#[test]
fn redundant_parentheses_preserve_default_parameter_and_close_lints() {
    const SOURCE: &str = "proc check(dir: Path, value: Int = 0) [fs, error] -> Result[Bool] {\n  let root = fs.open_root(dir)?\n  defer root.close()\n  let is_zero = value == 0\n  if is_zero { root.exists(p\".\") } else { root.exists(p\".\") }\n}\n";
    let scratch = TempDir::new().expect("scratch directory");
    let baseline = scratch.path().join("baseline");
    let perturbed = scratch.path().join("perturbed");
    fs::create_dir_all(&baseline).expect("create baseline directory");
    fs::create_dir_all(&perturbed).expect("create perturbed directory");
    fs::write(baseline.join("main.xsh"), SOURCE).expect("write baseline source");
    let source = perturb_layout(SOURCE).expect("fixture accepts layout perturbations");
    assert_ne!(source, SOURCE);
    fs::write(perturbed.join("main.xsh"), source).expect("write perturbed source");

    let before = lint_tree(&baseline, false);
    assert!(before.contains_key(&(
        String::from("main.xsh"),
        String::from("warn[lint.default-param-type]")
    )));
    assert!(before.contains_key(&(
        String::from("main.xsh"),
        String::from("warn[lint.redundant-close]")
    )));
    let mut after = lint_tree(&perturbed, false);
    assert!(after.contains_key(&(
        String::from("main.xsh"),
        String::from("err[check.redundant-parens]")
    )));
    without_redundant_parens(&mut after);
    assert_same_diagnostics("redundant-parentheses fixture", &before, &after);

    let fixed = scratch.path().join("fixed");
    fs::create_dir_all(&fixed).expect("create fixed directory");
    fs::copy(perturbed.join("main.xsh"), fixed.join("main.xsh"))
        .expect("copy perturbed source for fixes");
    let output = xsht(&fixed, &["lint", "--fix", "main.xsh"]);
    assert!(
        output.status.success(),
        "xsht lint --fix failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let fixed_source = fs::read_to_string(fixed.join("main.xsh")).expect("read fixed source");
    assert!(!fixed_source.contains("value: Int"), "{fixed_source}");
    assert!(!fixed_source.contains("defer root.close()"), "{fixed_source}");
    let check = xsht(&fixed, &["check", "main.xsh"]);
    assert!(
        check.status.success(),
        "fixed source does not check:\n{}",
        String::from_utf8_lossy(&check.stderr)
    );
}

#[test]
fn redundant_parentheses_preserve_default_parameter_lint_for_collection_returns() {
    const SOURCE: &str = "pure positives(items: List[Int], floor: Int = 0) -> List[Int] {\n  [item for item in items if item > floor]\n}\nprint ${positives([1]).len()}\n";
    let scratch = TempDir::new().expect("scratch directory");
    let baseline = scratch.path().join("baseline");
    let perturbed = scratch.path().join("perturbed");
    fs::create_dir_all(&baseline).expect("create baseline directory");
    fs::create_dir_all(&perturbed).expect("create perturbed directory");
    fs::write(baseline.join("main.xsh"), SOURCE).expect("write baseline source");
    let source = perturb_layout(SOURCE).expect("fixture accepts layout perturbations");
    assert_ne!(source, SOURCE);
    fs::write(perturbed.join("main.xsh"), source).expect("write perturbed source");

    let before = lint_tree(&baseline, false);
    assert!(before.contains_key(&(
        String::from("main.xsh"),
        String::from("warn[lint.default-param-type]")
    )));
    let mut after = lint_tree(&perturbed, false);
    assert!(after.contains_key(&(
        String::from("main.xsh"),
        String::from("err[check.redundant-parens]")
    )));
    without_redundant_parens(&mut after);
    assert_same_diagnostics("collection return fixture", &before, &after);
}

#[test]
fn layout_perturbation_rejects_other_check_errors() {
    let diagnostics = diagnostics_for(&[
        "err[lint.shadowing]",
        "err[check.redundant-parens]",
        "err[check.type-mismatch]",
    ]);
    assert!(!lint_status_is_acceptable(Some(2), false, &diagnostics));
}

#[test]
fn layout_perturbation_rejects_parse_errors() {
    let diagnostics = diagnostics_for(&[
        "err[lint.shadowing]",
        "err[check.redundant-parens]",
        "err[parse.enum-migration]",
    ]);
    assert!(!lint_status_is_acceptable(Some(2), false, &diagnostics));
}

#[test]
fn layout_perturbation_requires_redundant_parens() {
    let diagnostics = diagnostics_for(&["err[lint.shadowing]"]);
    assert!(!lint_status_is_acceptable(Some(2), false, &diagnostics));
}

/// Keeps the edit groups whose application still formats to `canonical`,
/// bisecting rejected groups within a fixed formatter budget. A group, such as
/// a pair of parentheses, is accepted or rejected as a whole.
fn accept_layout_edits(
    source: &str,
    canonical: &FormattedReference<'_>,
    accepted: &mut Vec<Insertion>,
    groups: &[Vec<Insertion>],
    budget: &mut usize,
) {
    if groups.is_empty() || *budget == 0 {
        return;
    }
    *budget -= 1;
    let mut trial = accepted.clone();
    trial.extend(groups.iter().flatten().cloned());
    if Formatter::new().matches_formatted_reference(&apply(source, &trial), canonical) {
        *accepted = trial;
        return;
    }
    if groups.len() == 1 {
        return;
    }
    let (left, right) = groups.split_at(groups.len() / 2);
    accept_layout_edits(source, canonical, accepted, left, budget);
    accept_layout_edits(source, canonical, accepted, right, budget);
}

#[test]
fn formatting_preserves_lints_on_the_repository_corpus() {
    let count =
        assert_formatting_preserves_lints("repository", &workspace_root(), false, None, repository_lints);
    eprintln!("repository corpus: {count} diagnostic(s), layout-independent");
}

const SLICE_VARIABLE: &str = "XSH_LINT_SLICE";
const SLICE_RECORD_VARIABLE: &str = "XSH_LINT_SLICE_RECORD";

#[derive(Debug, PartialEq)]
struct CorpusSlice {
    index: usize,
    count: usize,
}

fn parse_corpus_slice(text: &str) -> Option<CorpusSlice> {
    let (index, count) = text.split_once('/')?;
    let (index, count) = (index.parse::<usize>().ok()?, count.parse::<usize>().ok()?);
    (1..=count)
        .contains(&index)
        .then_some(CorpusSlice { index: index - 1, count })
}

fn corpus_slice() -> CorpusSlice {
    let Some(text) = std::env::var_os(SLICE_VARIABLE) else {
        return CorpusSlice { index: 0, count: 1 };
    };
    let text = text.to_string_lossy();
    parse_corpus_slice(&text)
        .unwrap_or_else(|| panic!("{SLICE_VARIABLE} must be INDEX/COUNT with 1 <= INDEX <= COUNT, not {text:?}"))
}

fn slice_assignments(files: &[(String, u64)], count: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by(|&left, &right| {
        files[right]
            .1
            .cmp(&files[left].1)
            .then_with(|| files[left].0.cmp(&files[right].0))
    });
    let mut slices = vec![0; files.len()];
    for (rank, position) in order.into_iter().enumerate() {
        let turn = rank % count;
        slices[position] = if (rank / count) % 2 == 0 { turn } else { count - 1 - turn };
    }
    slices
}

struct PerturbedTree {
    changed: usize,
    corpus: Vec<String>,
    covered: Vec<String>,
}

fn json_string(text: &str) -> String {
    let mut quoted = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            ch if ch.is_control() => quoted.push_str(&format!("\\u{:04x}", u32::from(ch))),
            ch => quoted.push(ch),
        }
    }
    quoted.push('"');
    quoted
}

fn json_strings(items: &[String]) -> String {
    let items: Vec<String> = items.iter().map(|item| json_string(item)).collect();
    format!("[{}]", items.join(","))
}

fn record_slice(slice: &CorpusSlice, tree: &PerturbedTree) {
    let Some(path) = std::env::var_os(SLICE_RECORD_VARIABLE).map(PathBuf::from) else {
        return;
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create slice record directory");
    }
    let record = format!(
        "{{\"index\":{},\"count\":{},\"corpus\":{},\"covered\":{}}}\n",
        slice.index + 1,
        slice.count,
        json_strings(&tree.corpus),
        json_strings(&tree.covered)
    );
    fs::write(&path, record).expect("write slice record");
}

fn perturb_tree(root: &Path, slice: &CorpusSlice) -> PerturbedTree {
    let sized: Vec<(PathBuf, String, u64)> = lint_included_files(root)
        .into_iter()
        .map(|file| {
            let relative = file
                .strip_prefix(root)
                .expect("corpus file below root")
                .to_string_lossy()
                .into_owned();
            let size = fs::metadata(&file).map_or(0, |metadata| metadata.len());
            (file, relative, size)
        })
        .collect();
    let keyed: Vec<(String, u64)> = sized
        .iter()
        .map(|(_, relative, size)| (relative.clone(), *size))
        .collect();
    let assignments = slice_assignments(&keyed, slice.count);
    let mut chosen: Vec<&(PathBuf, String, u64)> = sized
        .iter()
        .zip(&assignments)
        .filter_map(|(entry, &assigned)| (assigned == slice.index).then_some(entry))
        .collect();
    chosen.sort_by(|left, right| right.2.cmp(&left.2).then_with(|| left.1.cmp(&right.1)));
    let files: Vec<&PathBuf> = chosen.iter().map(|entry| &entry.0).collect();
    let mut corpus: Vec<String> = sized.iter().map(|entry| entry.1.clone()).collect();
    corpus.sort();
    let mut covered: Vec<String> = chosen.iter().map(|entry| entry.1.clone()).collect();
    covered.sort();
    let next = AtomicUsize::new(0);
    let workers = thread::available_parallelism()
        .map_or(1, std::num::NonZero::get);
    let changed = thread::scope(|scope| {
        let workers: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut changed = 0;
                    while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let source = fs::read_to_string(file).expect("read corpus file");
                        if let Some(text) = perturb_layout(&source) {
                            fs::write(file, text).expect("write perturbed file");
                            changed += 1;
                        }
                    }
                    changed
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .sum()
    });
    PerturbedTree {
        changed,
        corpus,
        covered,
    }
}

#[test]
fn layout_perturbation_preserves_lints_on_the_repository_corpus() {
    let slice = corpus_slice();
    let scratch = TempDir::new().expect("scratch directory");
    let perturbed = scratch.path().join("perturbed");
    copy_corpus(&workspace_root(), &perturbed);
    let (before, (tree, mut after)) = alongside(repository_lints, || {
        let tree = perturb_tree(&perturbed, &slice);
        assert!(tree.changed > 0, "no corpus file accepted a layout perturbation");
        (tree, lint_tree(&perturbed, false))
    });
    without_redundant_parens(&mut after);
    assert_same_diagnostics("perturbed repository", &before, &after);
    record_slice(&slice, &tree);
    eprintln!(
        "perturbed {} of {} repository file(s), slice {} of {}",
        tree.changed,
        tree.covered.len(),
        slice.index + 1,
        slice.count
    );
}

#[test]
fn corpus_slices_cover_each_file_exactly_once() {
    let files: Vec<(String, u64)> = (0..97)
        .map(|index| (format!("dir/file-{index:03}.xsh"), ((index * 37) % 11) as u64 * 1000))
        .collect();
    let reversed: Vec<(String, u64)> = files.iter().rev().cloned().collect();
    for count in 1..=8 {
        let assigned = slice_assignments(&files, count);
        let mirrored = slice_assignments(&reversed, count);
        let mut members = vec![Vec::new(); count];
        let mut loads = vec![0u64; count];
        for ((name, size), &slice) in files.iter().zip(&assigned) {
            assert!(slice < count, "{name} was assigned slice {slice} of {count}");
            members[slice].push(name.clone());
            loads[slice] += size;
        }
        let mut covered: Vec<String> = members.concat();
        covered.sort();
        let mut expected: Vec<String> = files.iter().map(|(name, _)| name.clone()).collect();
        expected.sort();
        assert_eq!(covered, expected, "{count} slices do not cover each file once");
        assert!(members.iter().all(|slice| !slice.is_empty()), "an empty slice of {count}");
        let spread = loads.iter().max().unwrap_or(&0) - loads.iter().min().unwrap_or(&0);
        assert!(spread <= 10_000, "{count} slices differ by {spread} bytes");
        for ((name, _), &slice) in reversed.iter().zip(&mirrored) {
            let position = files.iter().position(|(other, _)| other == name).expect("file in both orders");
            assert_eq!(assigned[position], slice, "{name} moved with the input order");
        }
        let mut grown = files.clone();
        grown.push((String::from("dir/new-file.xsh"), 4000));
        let regrown = slice_assignments(&grown, count);
        assert!(
            regrown.iter().all(|&slice| slice < count),
            "the new file has no slice of {count}"
        );
        assert_eq!(regrown.len(), grown.len());
    }
}

#[test]
fn corpus_slice_selection_accepts_only_index_over_count() {
    assert_eq!(parse_corpus_slice("2/4"), Some(CorpusSlice { index: 1, count: 4 }));
    assert_eq!(parse_corpus_slice("1/1"), Some(CorpusSlice { index: 0, count: 1 }));
    for text in ["", "1", "0/4", "5/4", "1/0", "a/4", "1/b", "1/2/3", "-1/2"] {
        assert_eq!(parse_corpus_slice(text), None, "{text:?}");
    }
}

#[test]
fn corpus_slice_records_are_json() {
    assert_eq!(json_string("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000a\"");
    assert_eq!(json_strings(&[String::from("x"), String::from("y")]), "[\"x\",\"y\"]");
}

/// `xsht fmt` then `xsht lint --fix` applies the same rewrites as the reverse
/// order: after a final format both orders agree up to blank lines.
#[test]
fn lint_fix_commutes_with_formatting_on_corpus_files() {
    // The fixture reproduces the two shapes that once reported only after
    // formatting (grouped guard operand, grouped literal chain).
    const FIXTURE: &str = "lint-fix-order.xsh";
    const FILES: &[&str] = &[
        FIXTURE,
        "tests/xsh/block-strings.xsh",
        "tests/xsh/stdlib/text.xsh",
        "showcase/tokei.xsh",
    ];
    let scratch = TempDir::new().expect("scratch directory");
    let format_first = scratch.path().join("format-first");
    let fix_first = scratch.path().join("fix-first");
    for root in [&format_first, &fix_first] {
        fs::create_dir_all(root.join("dev")).expect("create configured include");
        fs::copy(workspace_root().join("xsht-config.ini"), root.join("xsht-config.ini"))
            .expect("copy lint config");
        for file in &FILES[1..] {
            let target = root.join(file);
            fs::create_dir_all(target.parent().expect("fixture parent")).expect("create fixture directory");
            fs::copy(workspace_root().join(file), target).expect("copy fixture");
        }
    }
    fs::write(
        format_first.join(FIXTURE),
        "pure has_id(id: Str?) -> Bool {\n  if id == null or (id) == \"\" {\n    return false\n  }\n  true\n}\nlet value = \"  root=private  quiet  \" + \"\\n\"\nassert value == (\"  root=private  quiet  \" + \"\\n\")\nassert has_id(\"linux\")\npure greet(name: Str) -> Str {\n  \"hello {name}\"\n}\nassert greet(\"a\") == \"hello a\"\n",
    )
    .expect("write fixture");
    let mut fixed_files = 0;
    for file in FILES {
        let source = fs::read_to_string(format_first.join(file)).expect("read corpus file");
        let perturbed = perturb_layout(&source).unwrap_or(source);
        for root in [&format_first, &fix_first] {
            fs::write(root.join(file), &perturbed).expect("write perturbed file");
        }
        for (root, steps) in [
            (
                &format_first,
                &[&["fmt", file][..], &["lint", "--fix", file], &["fmt", file]][..],
            ),
            (&fix_first, &[&["lint", "--fix", file][..], &["fmt", file]]),
        ] {
            for args in steps {
                let output = xsht(root, args);
                assert!(
                    output.status.code().is_some_and(|code| code <= 1),
                    "xsht {args:?} failed:\n{}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }
        // The formatter keeps an author's blank lines, so a blank line it added
        // after a multiline block survives that block becoming one line.
        let without_blank_lines = |text: &str| {
            text.lines()
                .filter(|line| !line.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let formatted =
            fs::read_to_string(format_first.join(file)).expect("read format-first result");
        let fixed = fs::read_to_string(fix_first.join(file)).expect("read fix-first result");
        assert_eq!(
            without_blank_lines(&formatted),
            without_blank_lines(&fixed),
            "{file}: fix order changed the result"
        );
        fixed_files += usize::from(
            without_blank_lines(&formatted)
                != without_blank_lines(
                    &Formatter::new()
                        .format_source(SourceId::new(0), &perturbed)
                        .formatted,
                ),
        );
    }
    assert!(fixed_files > 0, "no corpus file received a lint fix");
}

/// The Laputa monorepo is the largest XSH corpus outside this repository. Its
/// modules import `lib.*` from this repository's `core`, which Laputa reaches
/// through `XSH_MODULE_PATH`.
#[test]
fn formatting_preserves_lints_on_laputa_corpus() {
    let root = std::env::var_os("XSH_LAPUTA_CORPUS")
        .map_or_else(|| workspace_root().join("../laputa"), PathBuf::from);
    if !root.is_dir() {
        eprintln!("laputa corpus skipped: {} is not a directory", root.display());
        return;
    }
    let modules = workspace_root().join("core");
    let count = assert_formatting_preserves_lints("laputa", &root, false, Some(&modules), || {
        written_lints(&root, false, Some(&modules))
    });
    eprintln!("laputa corpus: {count} diagnostic(s), layout-independent");
}
