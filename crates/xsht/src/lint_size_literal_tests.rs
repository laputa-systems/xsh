use super::super::{LintOptions, Linter};
use xsh::diagnostic::{Diagnostic, DiagnosticCode};
use xsh::frontend::check::Checker;
use xsh::frontend::source::SourceId;
use xsh::frontend::syntax::parser::Parser;

fn lint(source: &str) -> Vec<Diagnostic> {
    let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    Linter::lint(&parsed.arena, source, LintOptions::default())
        .diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.code == Some(DiagnosticCode::LintPreferSizeLiteral))
        .collect()
}

/// The source after applying every fix the lint offers.
fn fixed(source: &str) -> String {
    let mut edits: Vec<(std::ops::Range<usize>, String)> = lint(source)
        .iter()
        .flat_map(|diagnostic| &diagnostic.fix_hints)
        .filter_map(|hint| Some((hint.span?.range(), hint.replacement.clone()?)))
        .collect();
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut text = source.to_owned();
    for (range, replacement) in edits {
        text.replace_range(range, &replacement);
    }
    text
}

#[test]
fn products_of_1024_under_operators_and_typed_bindings_are_rewritten() {
    for (source, expected) in [
        (
            "assert size == 64 * 1024 * 1024\n",
            "assert size == 64MiB\n",
        ),
        ("let small = size < 4 * 1024\n", "let small = size < 4KiB\n"),
        (
            "let raw = used + used / 4 + 1024 * 1024 * 64\n",
            "let raw = used + used / 4 + 64MiB\n",
        ),
        (
            "const limit: UInt = 5 * 1024 * 1024 * 1024\n",
            "const limit: UInt = 5GiB\n",
        ),
        ("var chunk: Int = 1024 * 1024\n", "var chunk: Int = 1MiB\n"),
        (
            "let blocks = total / (1024 * 1024)\n",
            "let blocks = total / 1MiB\n",
        ),
        (
            "if ( 1024 * 1024 ) <= size { print big }\n",
            "if 1MiB <= size { print big }\n",
        ),
        (
            "let padded = align(4 * 1024 + size)\n",
            "let padded = align(4KiB + size)\n",
        ),
        (
            "let big: Int = 2 * 1024 * 1024 * 1024 * 1024\n",
            "let big: Int = 2048GiB\n",
        ),
    ] {
        assert_eq!(fixed(source), expected, "{source}");
        assert!(lint(expected).is_empty(), "{expected}");
    }
}

#[test]
fn products_whose_type_is_inferred_are_reported_without_a_fix() {
    for source in [
        "let chunk = 1024 * 1024\n",
        "var remaining = 8 * 1024\n",
        "image.truncate(128 * 1024 * 1024)?\n",
        "let sizes = [4 * 1024, 8 * 1024]\n",
        "run head -c (64 * 1024) file\n",
        "proc reserve() { return 16 * 1024 * 1024 }\n",
    ] {
        let diagnostics = lint(source);
        assert!(!diagnostics.is_empty(), "{source}");
        for diagnostic in &diagnostics {
            assert_eq!(
                diagnostic.code.map(|code| code.name()),
                Some("lint.prefer-size-literal")
            );
            assert!(diagnostic.fix_hints.is_empty(), "{source}");
            assert!(
                diagnostic.notes.iter().any(|note| note.contains("`UInt`")),
                "{source}"
            );
        }
        assert_eq!(fixed(source), source);
    }
}

#[test]
fn iteration_counts_are_not_byte_sizes() {
    let count = "let indexes = range(0, 5 * 1024 * 1024)\n";
    let diagnostics = lint(count);
    assert!(diagnostics.is_empty(), "{count}: {diagnostics:?}");

    let bytes = "let size: Int = 20 * 1024 * 1024\nimage.truncate(size)\n";
    assert_eq!(lint(bytes).len(), 1, "{bytes}");
}

#[test]
fn arithmetic_iteration_bounds_are_not_byte_sizes() {
    for source in [
        "let values = range(0, 2 * 1024 + 1) |> collect()\nprint (values.len())\n",
        "let values = range(2 * 1024 - 3, 2 * 1024 + 1) |> collect()\nprint (values.len())\n",
        "let values = range(0, (2 * 1024 + 1) / 1024) |> collect()\nprint (values.len())\n",
        "let values = range(2 * 1024 + 1) |> take(2) |> collect()\nprint (values.len())\n",
        "let values = range(-(2 * 1024 + 1), -2 * 1024) |> collect()\nprint (values.len())\n",
    ] {
        let diagnostics = lint(source);
        assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
    }

    for source in [
        // The argument to another call can have byte-size semantics.
        "pure amount(x: Int) -> Int { x / 1024 }\nlet values = range(amount(2 * 1024 + 1)) |> collect()\nprint (values.len())\n",
        // The user function named range has no builtin count semantics.
        "pure range(start: Int, count: Int) -> Int { count }\nprint (range(0, 2 * 1024 + 1))\n",
        // The surrounding arithmetic alone is not an iteration count.
        "print (2 * 1024 + 1)\n",
    ] {
        let diagnostics = lint(source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics[0].fix_hints.len(), 1, "{source}");
    }
}

#[test]
fn a_user_defined_range_does_not_hide_a_byte_size() {
    let source = "proc range(start: Int, count: Int) -> Int { return count }\nfp\"range-shadow-output\".truncate(range(0, 5 * 1024 * 1024))?\n";
    let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let checked = Checker::check_arena(&parsed.arena, source);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);

    let diagnostics = lint(source);
    assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
}

#[test]
fn other_products_are_left_alone() {
    for source in [
        // A factor that is not a literal.
        "let bytes = megabytes * 1024 * 1024\n",
        "let bytes = 1024 * 1024 * megabytes\n",
        "let bytes = 4 * page_size\n",
        // No factor of 1024: milliseconds, counts, and geometry.
        "let millis = 60 * 1000\n",
        "let pixels = 1920 * 1080\n",
        // Several counts: the author's grouping says more than one number.
        "let total = 2 * 8 * 1024\n",
        // Not a plain decimal product.
        "let mode = 0o2000 * 1024\n",
        "let scaled = 1.5 * 1024.0\n",
        "let sized = 4KiB * 1024\n",
        "let offset = -4 * 1024\n",
        // Already a literal.
        "let chunk = 64KiB\n",
    ] {
        assert!(lint(source).is_empty(), "{source}: {:?}", lint(source));
    }
}

#[test]
fn a_product_broken_across_lines_keeps_its_layout() {
    let source = "let ok = size == 64 *\n  1024 * 1024\n";
    let diagnostics = lint(source);
    assert_eq!(diagnostics.len(), 1);
    assert!(diagnostics[0].fix_hints.is_empty());
}
