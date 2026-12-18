#![allow(clippy::single_call_fn)]

use super::{Diagnostic, EscapeIssueKind, InterpolationChunk, Label, Lexer, Parser, Span, literal};
use crate::diagnostic::{DiagnosticCode, FixHint};
use crate::syntax::arena::{ArenaProgramBuilder, ArenaRange, ExprId, MAX_FORMAT_WIDTH};
use crate::syntax::lexer;
use crate::syntax::literal::EscapeIssue;
use crate::syntax::literal::FmtIssueKind;
use crate::syntax::node::{FormatSpec, FormatSpecKind};
use crate::syntax::token::TokenTag;
use std::sync::Arc;

/// One part of an f-string before its expressions are parsed.
pub(super) enum FmtTextPart<'a> {
    Text { text: String, diagnostics: Vec<Diagnostic> },
    Expr { source: &'a str, offset: usize },
}

impl<'a> Parser<'a> {
    pub(super) fn reject_path_string_interpolation(&mut self, span: Span) {
        let raw = self.quoted_content(span);
        let has_interpolation =
            literal::interpolation_chunks(raw, self.string_content_offset(span)).is_some_and(
                |chunks| {
                    chunks
                        .iter()
                        .any(|chunk| matches!(chunk, InterpolationChunk::Expr { .. }))
                },
            );
        if has_interpolation {
            self.diagnostics.push(
                Diagnostic::error("p-strings do not interpolate")
                    .with_code(DiagnosticCode::ParsePathStringInterpolation)
                    .with_label(Label::primary(
                        span,
                        "use `fp\"...\"` for an interpolated path",
                    ))
                    .with_note(
                        "`fp\"...{expr}...\"` interpolates; write `\\${` for a literal `${` in a p-string",
                    ),
            );
        }
    }

    /// The variable an `e"NAME"` literal names. The name must be an
    /// identifier, the same rule `env ({NAME: value}) { }` overlays apply, so one
    /// spelling both reads and sets it. A malformed name is reported and kept
    /// for recovery.
    pub(super) fn env_string_name(&mut self, span: Span) -> crate::symbol::Name {
        let triple = self.source[span.start()..span.end()].starts_with("e\"\"\"");
        let name = self.quoted_content(span).to_owned();
        if triple || !literal::is_env_string_name(&name) {
            let (message, note) = if name.contains('{') {
                (
                    "e-strings do not interpolate",
                    "read a computed name with `env.get(f\"...\")`",
                )
            } else {
                (
                    "an e-string names one environment variable",
                    "write the name as an identifier on one line, such as `e\"HOME\"`",
                )
            };
            self.diagnostics.push(
                Diagnostic::error(message)
                    .with_code(DiagnosticCode::ParseEnvStringName)
                    .with_label(Label::primary(span, "invalid environment variable name"))
                    .with_note(note),
            );
        }
        crate::symbol::Name::intern(&name)
    }

    pub(super) fn starts_removed_bare_path_literal(&self) -> bool {
        literal::scan_bare_path_at(self.source, self.current_start()).is_some()
    }

    pub(super) fn fmt_string_parts_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        span: Span,
        raw_literal: bool,
    ) -> ArenaRange {
        let source_id = self.source_id;
        arena.begin_fmt_parts();
        let mut any_part = false;
        // Text whose following expression did not parse joins the next text.
        let mut text: Option<String> = None;
        let (parts, mut diagnostics) = self.fmt_text_parts(span, raw_literal);
        for part in parts {
            match part {
                FmtTextPart::Text { text: decoded, diagnostics: decode_diagnostics } => {
                    diagnostics.extend(decode_diagnostics);
                    text.get_or_insert_with(String::new).push_str(&decoded);
                }
                FmtTextPart::Expr { source, offset } => {
                    let (expr_id, spec, parse_diagnostics) =
                        parse_fmt_interpolation_for(source_id, source, offset, arena);
                    diagnostics.extend(parse_diagnostics);
                    if let Some(expr_id) = expr_id {
                        if let Some(pending) = text.take() {
                            arena.push_fmt_text_part_cooked(&Arc::from(pending));
                        }
                        any_part = true;
                        arena.push_fmt_expr_part(expr_id, spec);
                    }
                }
            }
        }
        if let Some(pending) = text {
            any_part = true;
            arena.push_fmt_text_part_cooked(&Arc::from(pending));
        }
        self.diagnostics.extend(diagnostics);
        if !any_part {
            arena.push_fmt_text_part_cooked(&Arc::from(""));
        }
        arena.finish_fmt_parts()
    }

    /// The parts of an f-string before its expressions are parsed: adjacent
    /// text chunks (split by `{{`/`}}` escapes and block layout) decoded and
    /// joined, each with its escape diagnostics, and the body of each
    /// `{...}`. The diagnostics are those of the chunks themselves.
    pub(super) fn fmt_text_parts(
        &self,
        span: Span,
        raw_literal: bool,
    ) -> (Vec<FmtTextPart<'a>>, Vec<Diagnostic>) {
        let mut parts = Vec::new();
        let (chunks, diagnostics) = self.quoted_text_chunks(span, true);
        for chunk in chunks {
            match chunk {
                InterpolationChunk::Text { source, offset } => {
                    let (decoded, decode_diagnostics) = if raw_literal {
                        (source.to_owned(), Vec::new())
                    } else {
                        decode_interpolation_text_for(self.source_id, source, span, offset)
                    };
                    if let Some(FmtTextPart::Text { text, diagnostics }) = parts.last_mut() {
                        text.push_str(&decoded);
                        diagnostics.extend(decode_diagnostics);
                    } else {
                        parts.push(FmtTextPart::Text {
                            text: decoded,
                            diagnostics: decode_diagnostics,
                        });
                    }
                }
                InterpolationChunk::Expr { source, offset } => {
                    parts.push(FmtTextPart::Expr { source, offset });
                }
            }
        }
        (parts, diagnostics)
    }

    pub(super) fn quoted_content(&self, span: Span) -> &str {
        match self.scan_quoted_at(span.start()) {
            Some(literal::QuotedScan::Terminated(literal)) => {
                &self.source[literal.content_start..literal.content_end]
            }
            _ => "",
        }
    }

    pub(super) fn decoded_quoted_text(&mut self, span: Span, raw_literal: bool) -> Arc<str> {
        let (chunks, mut diagnostics) = self.quoted_text_chunks(span, false);
        let mut value = String::new();
        for chunk in chunks {
            if let InterpolationChunk::Text { source, offset } = chunk {
                if raw_literal {
                    value.push_str(source);
                } else {
                    let (text, decode_diagnostics) =
                        decode_interpolation_text_for(self.source_id, source, span, offset);
                    diagnostics.extend(decode_diagnostics);
                    value.push_str(&text);
                }
            }
        }
        self.diagnostics.extend(diagnostics);
        Arc::from(value)
    }

    pub(super) fn quoted_text_chunks(
        &self,
        span: Span,
        interpolates: bool,
    ) -> (Vec<InterpolationChunk<'a>>, Vec<Diagnostic>) {
        let Some(literal::QuotedScan::Terminated(quoted)) =
            self.scan_quoted_at(span.start())
        else {
            return (Vec::new(), Vec::new());
        };
        let raw = &self.source[quoted.content_start..quoted.content_end];
        let mut diagnostics = Vec::new();
        let chunks = if !interpolates || quoted.raw {
            vec![InterpolationChunk::Text {
                source: raw,
                offset: quoted.content_start,
            }]
        } else if matches!(
            quoted.kind,
            literal::QuotedLiteralKind::Fmt | literal::QuotedLiteralKind::PathFmt
        ) {
            let (chunks, issues) = literal::fmt_chunks(self.source, quoted);
            diagnostics.extend(
                issues
                    .into_iter()
                    .map(|issue| self.fmt_issue_diagnostic(issue, quoted)),
            );
            chunks
        } else {
            // A quoted command word interpolates `${expr}` and `$name`.
            literal::interpolation_chunks(raw, quoted.content_start).unwrap_or_else(|| {
                diagnostics.push(
                    Diagnostic::error("unterminated string interpolation")
                        .with_code(DiagnosticCode::ParseUnterminatedInterpolation)
                        .with_label(Label::primary(span, "interpolation starts in this string")),
                );
                vec![InterpolationChunk::Text {
                    source: raw,
                    offset: quoted.content_start,
                }]
            })
        };
        let (chunks, issues) = literal::block_string_chunks(self.source, quoted, chunks);
        for issue in issues {
            diagnostics.push(Diagnostic::error("block string line does not start with the closing delimiter's exact indentation")
                .with_code(DiagnosticCode::ParseBlockStringMargin)
                .with_label(Label::primary(Span::new(self.source_id, issue.start, issue.end), "required space/tab prefix is missing")));
        }
        (chunks, diagnostics)
    }

    fn fmt_issue_diagnostic(
        &self,
        issue: literal::FmtIssue,
        quoted: literal::QuotedLiteral,
    ) -> Diagnostic {
        let span = Span::new(self.source_id, issue.start, issue.end);
        match issue.kind {
            FmtIssueKind::LoneCloseBrace => {
                let diagnostic = Diagnostic::error("unmatched `}` in f-string")
                    .with_code(DiagnosticCode::ParseFmtLoneBrace)
                    .with_label(Label::primary(span, "a literal brace is written `}}`"))
                    .with_fix_hint(FixHint::replacement(span, "write `}}`", "}}"));
                // `{{` is always an escape, so `f"{{a: 1}.a}"` reaches here.
                if self.source[quoted.content_start..issue.start].contains("{{") {
                    diagnostic.with_note(
                        "an interpolation that starts with `{` needs a space: `{ {a: 1}.a }`",
                    )
                } else {
                    diagnostic
                }
            }
            FmtIssueKind::Unclosed => Diagnostic::error("unclosed `{` in f-string")
                .with_code(DiagnosticCode::ParseUnterminatedInterpolation)
                .with_label(Label::primary(span, "this `{` has no matching `}`"))
                .with_note("a literal brace is written `{{`"),
            FmtIssueKind::Comment => {
                Diagnostic::error("comments are not allowed inside an f-string interpolation")
                    .with_code(DiagnosticCode::ParseFmtInterpolationComment)
                    .with_label(Label::primary(span, "comment inside `{...}`"))
            }
            FmtIssueKind::LineBreak => {
                Diagnostic::error("line break inside an interpolation of a single-line f-string")
                    .with_code(DiagnosticCode::ParseFmtInterpolationLineBreak)
                    .with_label(Label::primary(
                        span,
                        "the interpolation continues on the next line",
                    ))
                    .with_note("bind the value first, or use a block `f\"\"\"...\"\"\"` string")
            }
            FmtIssueKind::Empty => Diagnostic::error("empty interpolation in f-string")
                .with_code(DiagnosticCode::ParseFmtEmptyInterpolation)
                .with_label(Label::primary(span, "expected an expression inside `{}`"))
                .with_note("literal braces are written `{{}}`"),
            FmtIssueKind::DollarBrace => {
                Diagnostic::error("f-strings interpolate with `{expr}`, not `${expr}`")
                    .with_code(DiagnosticCode::ParseFmtDollarInterpolation)
                    .with_label(Label::primary(span, "`${` is command-word interpolation"))
                    .with_fix_hint(FixHint::replacement(span, "write `{`", "{"))
                    .with_note("a literal `$` before a brace is written `${{`")
            }
        }
    }

    pub(super) fn string_content_offset(&self, span: Span) -> usize {
        match self.scan_quoted_at(span.start()) {
            Some(literal::QuotedScan::Terminated(literal)) => literal.content_start,
            _ => {
                let literal = &self.source[span.start()..span.end()];
                let quote = literal.find('"').unwrap_or(0);
                span.start()
                    + quote
                    + if literal[quote..].starts_with("\"\"\"") {
                        3
                    } else {
                        1
                    }
            }
        }
    }
}

fn escape_issue_diagnostic(source_id: crate::source::SourceId, issue: EscapeIssue) -> Diagnostic {
    let span = Span::new(source_id, issue.start, issue.end.max(issue.start + 1));
    match issue.kind {
        EscapeIssueKind::Invalid => lexer::invalid_escape_diagnostic(span),
        EscapeIssueKind::BytesUnicode => lexer::bytes_unicode_escape_diagnostic(span),
    }
}

pub(in crate::syntax::parser) fn decode_interpolation_text_for(
    source_id: crate::source::SourceId,
    raw: &str,
    span: Span,
    offset: usize,
) -> (String, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    let decoded = literal::decode_string_text(raw, offset, true);
    for issue in decoded.issues {
        diagnostics.push(escape_issue_diagnostic(source_id, issue));
    }
    let value = match String::from_utf8(decoded.bytes) {
        Ok(value) => value,
        Err(err) => {
            diagnostics.push(lexer::invalid_utf8_string_diagnostic(span));
            String::from_utf8_lossy(err.as_bytes()).into_owned()
        }
    };
    (value, diagnostics)
}

pub(in crate::syntax::parser) fn decode_bytes_literal_for(
    source_id: crate::source::SourceId,
    raw: &str,
    offset: usize,
) -> (Arc<[u8]>, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    let decoded = literal::decode_string_text(raw, offset, false);
    for issue in decoded.issues {
        diagnostics.push(escape_issue_diagnostic(source_id, issue));
    }
    (Arc::from(decoded.bytes), diagnostics)
}

pub(in crate::syntax::parser) fn parse_interpolation_expr_arena_only_for(
    source_id: crate::source::SourceId,
    source: &str,
    offset: usize,
    arena: &mut ArenaProgramBuilder<'_>,
) -> (Option<ExprId>, Vec<Diagnostic>) {
    let symbols = arena.symbol_owner().clone();
    symbols.with_current(|| {
        let lexed = Lexer::new_with_symbols(source_id, source, symbols.clone()).lex_compact();
        let mut parser = Parser::new_with_token_table(source_id, source, lexed.token_table);
        parser.quoted = lexed.quoted;
        parser.diagnostics.extend(lexed.diagnostics);
        let marks = arena.span_marks();
        let expr_id = parser.parse_expr_id_arena_only(arena);
        arena.shift_spans_since(marks, offset);
        let shift = |span: Span| Span::new(source_id, span.start() + offset, span.end() + offset);
        let mut diagnostics = parser.finish_diagnostics();
        for diagnostic in &mut diagnostics {
            diagnostic.span = diagnostic.span.map(shift);
            for label in &mut diagnostic.labels {
                label.span = shift(label.span);
            }
            for hint in &mut diagnostic.fix_hints {
                hint.span = hint.span.map(shift);
            }
        }
        (expr_id, diagnostics)
    })
}

/// Parses one f-string interpolation body: an expression, then optionally a
/// `:` width spec. XSH expressions never contain a bare top-level `:`, so
/// the spec starts exactly where the expression parser stops.
pub(in crate::syntax::parser) fn parse_fmt_interpolation_for(
    source_id: crate::source::SourceId,
    source: &str,
    offset: usize,
    arena: &mut ArenaProgramBuilder<'_>,
) -> (Option<ExprId>, Option<FormatSpec>, Vec<Diagnostic>) {
    let (expr_id, split, diagnostics) = split_fmt_interpolation_for(source_id, source, offset, arena);
    let spec = match split {
        FmtSpecSplit::Spec { spec, .. } => spec,
        FmtSpecSplit::Unread | FmtSpecSplit::End | FmtSpecSplit::Trailing => None,
    };
    (expr_id, spec, diagnostics)
}

/// What follows the expression of an f-string interpolation body.
#[derive(Debug)]
pub(crate) enum FmtSpecSplit {
    /// The expression did not parse without diagnostics, so nothing after it
    /// was read.
    Unread,
    /// The expression runs to the end of the body.
    End,
    /// The `:` at `colon`, an offset into the body, starts a width spec;
    /// `spec` is `None` when the spec is invalid. Only the lexer corpus reads
    /// `colon`.
    Spec {
        #[cfg_attr(not(test), allow(dead_code))]
        colon: usize,
        spec: Option<FormatSpec>,
    },
    /// A token other than `:` follows the expression.
    Trailing,
}

/// Parses one f-string interpolation body and says what follows its
/// expression (`parse_fmt_interpolation_for`).
fn split_fmt_interpolation_for(
    source_id: crate::source::SourceId,
    source: &str,
    offset: usize,
    arena: &mut ArenaProgramBuilder<'_>,
) -> (Option<ExprId>, FmtSpecSplit, Vec<Diagnostic>) {
    let symbols = arena.symbol_owner().clone();
    symbols.with_current(|| {
        let lexed = Lexer::new_with_symbols(source_id, source, symbols.clone()).lex_compact();
        let mut parser = Parser::new_with_token_table(source_id, source, lexed.token_table);
        parser.quoted = lexed.quoted;
        let marks = arena.span_marks();
        parser.skip_newlines();
        let expr_id = parser.parse_expr_id_arena_only(arena);
        parser.skip_newlines();
        let mut split = FmtSpecSplit::Unread;
        let mut expression_end = source.len();
        if expr_id.is_some() && parser.diagnostics.is_empty() {
            match parser.current_tag() {
                TokenTag::Eof => split = FmtSpecSplit::End,
                TokenTag::Colon => {
                    expression_end = parser.current_start();
                    let text = source[expression_end + 1..].trim_end();
                    let spec = parse_format_spec(text);
                    if spec.is_none() {
                        parser.diagnostics.push(
                            Diagnostic::error("invalid f-string format spec")
                                .with_code(DiagnosticCode::ParseFmtSpec)
                                .with_label(Label::primary(
                                    Span::new(
                                        source_id,
                                        expression_end,
                                        expression_end + 1 + text.len(),
                                    ),
                                    format!(
                                        "expected `:>N`, `:<N`, or `:0N` with a width from 1 to {MAX_FORMAT_WIDTH}"
                                    ),
                                )),
                        );
                    }
                    split = FmtSpecSplit::Spec { colon: expression_end, spec };
                }
                _ => {
                    split = FmtSpecSplit::Trailing;
                    let span = parser.current_span();
                    parser.diagnostics.push(
                        Diagnostic::error("unexpected token in f-string interpolation")
                            .with_code(DiagnosticCode::ParseFmtInterpolationTrailing)
                            .with_label(Label::primary(span, "expected `}` or a `:` width spec")),
                    );
                }
            }
        }
        let mut diagnostics: Vec<Diagnostic> = lexed
            .diagnostics
            .into_iter()
            .filter(|diagnostic| {
                diagnostic
                    .span
                    .is_none_or(|span| span.start() < expression_end)
            })
            .collect();
        parser.remove_octal_word_diagnostics(&mut diagnostics);
        diagnostics.append(&mut parser.finish_diagnostics());
        arena.shift_spans_since(marks, offset);
        let shift = |span: Span| Span::new(source_id, span.start() + offset, span.end() + offset);
        for diagnostic in &mut diagnostics {
            diagnostic.span = diagnostic.span.map(shift);
            for label in &mut diagnostic.labels {
                label.span = shift(label.span);
            }
            for hint in &mut diagnostic.fix_hints {
                hint.span = hint.span.map(shift);
            }
        }
        (expr_id, split, diagnostics)
    })
}

fn valid_format_width(width: usize, max_width: usize) -> bool {
    (1..=max_width).contains(&width)
}

/// Parses `>N`, `<N`, or `0N` with `1 <= N <= MAX_FORMAT_WIDTH`.
fn parse_format_spec(text: &str) -> Option<FormatSpec> {
    let (kind, digits) = if let Some(digits) = text.strip_prefix('>') {
        (FormatSpecKind::RightAlign, digits)
    } else if let Some(digits) = text.strip_prefix('<') {
        (FormatSpecKind::LeftAlign, digits)
    } else {
        (FormatSpecKind::ZeroPad, text.strip_prefix('0')?)
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let width = digits
        .parse::<usize>()
        .ok()
        .filter(|&width| valid_format_width(width, MAX_FORMAT_WIDTH))?;
    Some(FormatSpec { kind, width })
}

/// What a quoted literal in expression position stands for, before any
/// expression inside it is parsed.
#[cfg(test)]
#[derive(Debug)]
pub(crate) enum LiteralValue {
    /// The text of a string, regex, path or glob literal.
    Text(String),
    Bytes(Vec<u8>),
    /// The variable an environment string names.
    Name(String),
    /// The parts of an f-string: text, and the byte range of each `{...}`
    /// body.
    Parts(Vec<Result<String, std::ops::Range<usize>>>),
}

/// One quoted literal token for the literal corpus.
#[cfg(test)]
#[derive(Debug)]
pub(crate) struct LiteralRecord {
    pub start: usize,
    /// What the literal stands for, when it has no diagnostics.
    pub value: Option<LiteralValue>,
    /// The diagnostics of reading the literal, as (code, primary span).
    pub diagnostics: Vec<(&'static str, std::ops::Range<usize>)>,
}

/// Reads every terminated quoted literal token of `source` the way the
/// expression parser does, without parsing the expressions of an f-string.
#[cfg(test)]
pub(crate) fn literal_records(source: &str) -> Vec<LiteralRecord> {
    let symbols = crate::symbol::SymbolOwner::new();
    symbols.with_current(|| literal_records_with(source, symbols.clone()))
}

#[cfg(test)]
fn literal_records_with(source: &str, symbols: crate::symbol::SymbolOwner) -> Vec<LiteralRecord> {
    let source_id = crate::source::SourceId::new(0);
    let mut parser = Parser::from_source(source_id, source, symbols);
    parser.diagnostics.clear();
    let mut records = Vec::new();
    for index in 0..parser.token_table.len() {
        let (Some(tag), Some(span)) = (parser.token_table.tag_at(index), parser.span_at(index)) else {
            continue;
        };
        if !matches!(parser.scan_quoted_at(span.start()), Some(literal::QuotedScan::Terminated(_))) {
            continue;
        }
        let raw_literal = || {
            parser
                .token_table
                .string_flags_at(index)
                .is_some_and(|flags| flags.raw_literal)
        };
        let value = match tag {
            TokenTag::String => {
                let raw = raw_literal();
                LiteralValue::Text(parser.decoded_quoted_text(span, raw).to_string())
            }
            TokenTag::Regex => LiteralValue::Text(parser.decoded_quoted_text(span, true).to_string()),
            TokenTag::PathString => {
                parser.reject_path_string_interpolation(span);
                LiteralValue::Text(parser.decoded_quoted_text(span, false).to_string())
            }
            TokenTag::GlobString => LiteralValue::Text(parser.decoded_quoted_text(span, false).to_string()),
            TokenTag::EnvString => LiteralValue::Name(parser.env_string_name(span).to_string()),
            TokenTag::FmtString | TokenTag::PathFmtString => {
                let raw = tag == TokenTag::FmtString && raw_literal();
                let (parts, diagnostics) = parser.fmt_text_parts(span, raw);
                parser.diagnostics.extend(diagnostics);
                let mut values = Vec::new();
                for part in parts {
                    match part {
                        FmtTextPart::Text { text, diagnostics } => {
                            parser.diagnostics.extend(diagnostics);
                            values.push(Ok(text));
                        }
                        FmtTextPart::Expr { source, offset } => {
                            values.push(Err(offset..offset + source.len()));
                        }
                    }
                }
                LiteralValue::Parts(values)
            }
            TokenTag::Bytes => {
                let raw = parser.quoted_content(span);
                let (bytes, diagnostics) =
                    decode_bytes_literal_for(source_id, raw, parser.string_content_offset(span));
                parser.diagnostics.extend(diagnostics);
                LiteralValue::Bytes(bytes.to_vec())
            }
            _ => continue,
        };
        let diagnostics: Vec<_> = std::mem::take(&mut parser.diagnostics)
            .into_iter()
            .map(|diagnostic| {
                let span = diagnostic.labels.first().map_or(0..0, |label| label.span.range());
                (diagnostic.code.map_or("", DiagnosticCode::name), span)
            })
            .collect();
        records.push(LiteralRecord {
            start: span.start(),
            value: diagnostics.is_empty().then_some(value),
            diagnostics,
        });
    }
    records
}

/// What a number token stands for, as the parser reads it and the checker
/// judges it.
#[cfg(test)]
#[derive(Debug)]
pub(crate) enum NumberValue {
    /// An integer literal; `None` when it has no value (`check.int-literal`).
    Int(Option<i64>),
    /// A size literal's byte count; `None` when it has none
    /// (`check.size-literal`).
    Size(Option<i64>),
    /// The bits of a float literal; `None` when it does not parse.
    Float(Option<u64>),
    /// A duration literal's milliseconds; `None` when they do not fit
    /// (`check.duration-literal`).
    Duration(Option<u64>),
}

/// One number token for the number corpus.
#[cfg(test)]
#[derive(Debug)]
pub(crate) struct NumberRecord {
    pub start: usize,
    pub value: NumberValue,
}

/// Reads every `Int`, `Float` and `Duration` token of `source` the way the
/// parser does.
#[cfg(test)]
pub(crate) fn number_records(source: &str) -> Vec<NumberRecord> {
    use crate::syntax::node::{DurationLiteral, FloatLiteral, IntLiteral};
    let symbols = crate::symbol::SymbolOwner::new();
    symbols.with_current(|| {
        let parser = Parser::from_source(crate::source::SourceId::new(0), source, symbols.clone());
        let mut records = Vec::new();
        for index in 0..parser.token_table.len() {
            let (Some(tag), Some(span)) = (parser.token_table.tag_at(index), parser.span_at(index)) else {
                continue;
            };
            let text = parser.span_text(span);
            let value = match tag {
                TokenTag::Int => {
                    let literal = IntLiteral::from_text(text);
                    if literal.is_size() {
                        NumberValue::Size(literal.value())
                    } else {
                        NumberValue::Int(literal.value())
                    }
                }
                TokenTag::Float => NumberValue::Float(FloatLiteral::from_text(text).value().map(f64::to_bits)),
                TokenTag::Duration => NumberValue::Duration(DurationLiteral::from_text(text).millis()),
                _ => continue,
            };
            records.push(NumberRecord { start: span.start(), value });
        }
        records
    })
}

/// What follows the expression of one f-string interpolation body.
#[cfg(test)]
#[derive(Debug)]
pub(crate) struct FmtSpecRecord {
    /// Where the body starts in the source.
    pub start: usize,
    pub split: FmtSpecSplit,
}

/// Parses the body of every `{...}` of every terminated f-string token of
/// `source` the way the expression parser does, and says what follows each
/// body's expression.
#[cfg(test)]
pub(crate) fn fmt_spec_records(source: &str) -> Vec<FmtSpecRecord> {
    let symbols = crate::symbol::SymbolOwner::new();
    symbols.with_current(|| {
        let source_id = crate::source::SourceId::new(0);
        let parser = Parser::from_source(source_id, source, symbols.clone());
        let mut arena = ArenaProgramBuilder::with_token_capacity_and_symbols(0, symbols.clone());
        let mut records = Vec::new();
        for index in 0..parser.token_table.len() {
            let (Some(tag), Some(span)) = (parser.token_table.tag_at(index), parser.span_at(index)) else {
                continue;
            };
            if !matches!(tag, TokenTag::FmtString | TokenTag::PathFmtString)
                || !matches!(parser.scan_quoted_at(span.start()), Some(literal::QuotedScan::Terminated(_)))
            {
                continue;
            }
            let raw = tag == TokenTag::FmtString
                && parser.token_table.string_flags_at(index).is_some_and(|flags| flags.raw_literal);
            for part in parser.fmt_text_parts(span, raw).0 {
                if let FmtTextPart::Expr { source: body, offset } = part {
                    let (_, split, _) = split_fmt_interpolation_for(source_id, body, offset, &mut arena);
                    records.push(FmtSpecRecord { start: offset, split });
                }
            }
        }
        records
    })
}

#[test]
fn format_width_validator_respects_small_limit() {
    for (width, expected) in [(0, false), (1, true), (3, true), (4, true), (5, false)] {
        assert_eq!(valid_format_width(width, 4), expected, "width {width}");
    }
}
