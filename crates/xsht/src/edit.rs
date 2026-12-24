use crate::xsht::lint::lint_code_selected;
use xsh::diagnostic::{Diagnostic, DiagnosticCode, DiagnosticFamily, DiagnosticRenderer, FixHint};
use xsh::frontend::source::{SourceId, SourceMap, Span};
use xsh::frontend::syntax::cst::TriviaKind;
use xsh::frontend::syntax::lexer::Lexer;
use xsh::frontend::syntax::parser::Parser;
use xsh::frontend::syntax::token::TokenTag;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SourceEdit {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

/// The lint code that reports a parser or checker migration diagnostic, whose
/// fix `xsht lint` applies as an ordinary lint fix.
pub(crate) fn migration_lint_code(code: Option<DiagnosticCode>) -> Option<DiagnosticCode> {
    match code? {
        DiagnosticCode::ParseBlockHeaderMigration => Some(DiagnosticCode::LintBlockHeader),
        DiagnosticCode::ParseStreamOptionMigration => Some(DiagnosticCode::LintStreamOptions),
        DiagnosticCode::ParseEnumMigration => Some(DiagnosticCode::LintEnumDeclaration),
        DiagnosticCode::CheckRemovedRecordRequire => Some(DiagnosticCode::LintRemovedRecordRequire),
        DiagnosticCode::ParseCompatibilityVocabulary
        | DiagnosticCode::CheckCompatibilityVocabulary => {
            Some(DiagnosticCode::LintCompatibilityVocabulary)
        }
        DiagnosticCode::ParseEnvScopeMigration => Some(DiagnosticCode::LintEnvScope),
        DiagnosticCode::CheckPublicResultError => Some(DiagnosticCode::LintPublicResultError),
        DiagnosticCode::CheckPositionalErrorArguments => {
            Some(DiagnosticCode::LintPositionalErrorArguments)
        }
        _ => None,
    }
}

/// Whether replacing `span` loses none of its comments. A replacement that
/// spans statements (a declaration through its last use) carries the text
/// between its changes along, comments included, and is applied; one that
/// would drop or reword a comment is not.
fn replacement_keeps_comments(
    cst: &xsh::frontend::syntax::cst::SyntaxTree,
    text: &str,
    span: Span,
    replacement: &str,
) -> bool {
    let comments = cst
        .trivia_in_span(span)
        .into_iter()
        .map(|id| cst.trivia(id))
        .filter(|trivia| trivia.kind == TriviaKind::Comment)
        .map(|trivia| text.get(trivia.span.range()))
        .collect::<Option<Vec<_>>>();
    let Some(comments) = comments else {
        return false;
    };
    if comments.is_empty() {
        return true;
    }
    // The replacement is a fragment, so it is read as tokens only, and has to
    // read cleanly for its comments to be known.
    let lexed = Lexer::new(span.source_id, replacement).lex_compact();
    if !lexed.diagnostics.is_empty() {
        return false;
    }
    let kept = (0..lexed.token_table.len())
        .filter(|index| lexed.token_table.tag_at(*index) == Some(TokenTag::Comment))
        .map(|index| {
            let token = lexed
                .token_table
                .span_at(index, span.source_id, replacement)?;
            replacement.get(token.range())
        })
        .collect::<Option<Vec<_>>>();
    kept.is_some_and(|kept| kept == comments)
}

/// Replaces exactly the text of `edits` and keeps every other byte, line
/// ending and layout as written. The caller rechecks the result.
pub(crate) fn apply_cst_guarded_edits(
    file: &str,
    text: &str,
    edits: &[SourceEdit],
) -> Result<Option<String>, String> {
    let mut sources = SourceMap::new();
    let source_id = sources.add_file(file, text);
    let parsed = Parser::parse_source_arena_only(source_id, text);
    // Only exact diagnosed migration edits may repair this rejected syntax. All
    // other parser failures remain errors, and rewritten source parses normally.
    let migrating_syntax = !parsed.diagnostics.is_empty()
        && parsed.diagnostics.iter().all(|diagnostic| {
            migration_lint_code(diagnostic.code).is_some()
                && diagnostic.fix_hints.iter().any(|hint| {
                    hint.span.is_some_and(|span| {
                        edits.iter().any(|edit| {
                            edit.start == span.start()
                                && edit.end == span.end()
                                && hint.replacement.as_ref() == Some(&edit.replacement)
                        })
                    })
                })
        });
    if !parsed.diagnostics.is_empty() && !migrating_syntax {
        return Err(DiagnosticRenderer::new().render(&parsed.diagnostics, &sources));
    }

    let Some(rewritten) = splice_edits(parsed.cst.get(), source_id, text, edits) else {
        return Ok(None);
    };

    let rewritten_parse = Parser::parse_source_arena_only(source_id, &rewritten);
    if !rewritten_parse.diagnostics.is_empty() {
        return Err(DiagnosticRenderer::new().render(&rewritten_parse.diagnostics, &sources));
    }
    Ok(Some(rewritten))
}

/// A named code admits all its fixes; the exact profile admits only edits
/// marked exact at their producer, never the other edits sharing their code.
pub(crate) fn selected_fix_hint(
    only: Option<&[DiagnosticCode]>,
    exact: bool,
    diagnostic: &Diagnostic,
    hint: &FixHint,
) -> bool {
    lint_code_selected(only, diagnostic.code) || (exact && hint.exact)
}

/// Keep the old exact-code diagnostics visible even when no edit is
/// available (for example, a mixed logical expression with two readings).
/// A mixed code is included only when this finding offers an exact edit.
/// This does not grant permission to apply any edit.
pub(crate) fn selected_diagnostic(
    only: Option<&[DiagnosticCode]>,
    exact: bool,
    diagnostic: &Diagnostic,
) -> bool {
    lint_code_selected(only, diagnostic.code)
        || (exact
            && (diagnostic.code.is_some_and(DiagnosticCode::exact)
                || diagnostic.fix_hints.iter().any(|hint| {
                    hint.exact && !hint.dangerous && hint.span.is_some() && hint.replacement.is_some()
                })))
}

/// Rewrites the spellings the parser rejects with one exact replacement, so
/// that a file it refused can be checked. Only `fixable` parse codes that
/// `only` selects are applied, and only while parse errors get fewer: other
/// errors stay for the ordinary report.
pub(crate) fn repair_rejected_spelling(
    text: &str,
    only: Option<&[DiagnosticCode]>,
    exact: bool,
) -> Option<String> {
    let source_id = SourceId::new(0);
    let mut parsed = Parser::parse_source_arena_only(source_id, text);
    let mut repaired = None;
    while !parsed.diagnostics.is_empty() {
        let edits = parsed
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                diagnostic.code.is_some_and(|code| {
                    code.family() == DiagnosticFamily::Parse
                        && code.fixable()
                })
            })
            .flat_map(|diagnostic| diagnostic.fix_hints.iter().filter(move |hint| {
                selected_fix_hint(only, exact, diagnostic, hint)
            }))
            .filter(|hint| !hint.dangerous)
            .filter_map(|hint| {
                let span = hint.span?;
                Some(SourceEdit {
                    start: span.start(),
                    end: span.end(),
                    replacement: hint.replacement.clone()?,
                })
            })
            .collect::<Vec<_>>();
        let current = repaired.as_deref().unwrap_or(text);
        let Some(next) = splice_edits(parsed.cst.get(), source_id, current, &edits) else {
            break;
        };
        let reparsed = Parser::parse_source_arena_only(source_id, &next);
        if reparsed.diagnostics.len() >= parsed.diagnostics.len() {
            break;
        }
        parsed = reparsed;
        repaired = Some(next);
    }
    repaired
}

/// Applies the edits that keep every comment, or nothing when none does.
fn splice_edits(
    cst: &xsh::frontend::syntax::cst::SyntaxTree,
    source_id: SourceId,
    text: &str,
    edits: &[SourceEdit],
) -> Option<String> {
    let mut applied = false;
    let mut rewritten = text.to_string();
    // Lint and check fixes arrive as separate lists; apply the earliest of
    // overlapping edits and leave the rest for the next round.
    let mut ordered = edits.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|edit| (edit.start, std::cmp::Reverse(edit.end)));
    let mut kept_end = 0;
    ordered.retain(|edit| {
        let keep = edit.start >= kept_end;
        if keep {
            kept_end = edit.end.max(edit.start + 1);
        }
        keep
    });
    for edit in ordered.into_iter().rev() {
        if edit.start > edit.end
            || edit.end > text.len()
            || !text.is_char_boundary(edit.start)
            || !text.is_char_boundary(edit.end)
        {
            continue;
        }
        let span = Span::new(source_id, edit.start, edit.end);
        if !replacement_keeps_comments(cst, text, span, &edit.replacement) {
            continue;
        }
        rewritten.replace_range(edit.start..edit.end, &edit.replacement);
        applied = true;
    }

    applied.then_some(rewritten)
}
