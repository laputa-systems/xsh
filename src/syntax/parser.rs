pub(in crate::syntax::parser) use crate::diagnostic::{Diagnostic, FixHint, Label, Severity};
use crate::diagnostic::{DiagnosticCode, DiagnosticFamily};
pub(in crate::syntax::parser) use crate::source::{SourceId, Span};
pub(in crate::syntax::parser) use crate::symbol::Name;
use crate::syntax::arena::{ArenaProgram, ArenaProgramBuilder, ArenaRange, TypeExprId};
use crate::syntax::cst::LazyCst;
use crate::syntax::grammar::{self, LineContinuation};
pub(in crate::syntax::parser) use crate::syntax::lexer::Lexer;
pub(in crate::syntax::parser) use crate::syntax::literal::{
    self, EscapeIssueKind, InterpolationChunk,
};
pub(in crate::syntax::parser) use crate::syntax::node::{
    AssignOp, BinaryOp, BlockParam, CoreCommand, DurationLiteral, Effect, FloatLiteral, IntLiteral,
    RedirectionKind, RunKind, SignalHookOptions, StreamStageKind, UnaryOp,
};
pub(in crate::syntax::parser) use crate::syntax::token::{Keyword, TokenTable, TokenTag};
mod atomically;
mod command;
pub(crate) mod expr;
mod literals;
#[cfg(test)]
pub(crate) use self::literals::{
    FmtSpecSplit, LiteralValue, NumberValue, fmt_spec_records, literal_records, number_records,
};
mod pattern;
mod stmt;
mod sugar;
mod types;
mod wait_until;
mod without;

pub(in crate::syntax::parser) use self::literals::{
    decode_bytes_literal_for, decode_interpolation_text_for,
    parse_interpolation_expr_arena_only_for,
};
pub(in crate::syntax::parser) use self::types::result_unit_type_expr;

#[derive(Clone, Debug, Default)]
pub struct ArenaParseOutput {
    pub arena: ArenaProgram,
    pub cst: LazyCst,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, Default)]
pub struct ArenaParseFragment {
    pub statements: ArenaRange,
    pub cst: LazyCst,
    pub diagnostics: Vec<Diagnostic>,
}

impl ArenaParseFragment {
    pub fn source_id(&self) -> SourceId {
        self.cst.source_id()
    }
}

pub struct Parser<'a> {
    source_id: SourceId,
    source: &'a str,
    token_table: TokenTable,
    tokens_match_source: bool,
    quoted: Vec<(usize, literal::QuotedLiteral)>,
    token_ends: Vec<u32>,
    index: usize,
    comma_is_terminator: bool,
    /// The first token of the match arm body being parsed, when its `=>`
    /// has been read and the body is not a braced block.
    arm_body_start: Option<usize>,
    pipe_is_boundary: bool,
    trailing_statement_try: bool,
    command_arg_expr: bool,
    /// A spaced postfix after a run option value starts its command target.
    run_option_value_expr: bool,
    condition_expr: bool,
    /// While the destination of `atomically replace DEST as NAME {` is
    /// parsed, the token index of the `as` that ends it. A pattern test
    /// directly before it does not take that word as its alias.
    head_as_index: Option<usize>,
    block_depth: usize,
    parenthesized_expr_depth: usize,
    /// The height of the operand the operator loop is extending: each
    /// postfix form or binary operator it applies puts one more node above
    /// everything parsed so far, without the parser recursing.
    spine_height: u32,
    /// Set once nesting passed the limit: parsing has stopped, and only that
    /// diagnostic is reported.
    nesting_exceeded: bool,
    diagnostics: Vec<Diagnostic>,
    /// Offsets of the `\` line continuations no command has accepted yet.
    /// The lexer reads a continuation as whitespace wherever it is written;
    /// the ones left here when parsing ends were written outside a command.
    stray_line_continuations: Vec<u32>,
    /// Invalid octal spellings read as literal text, not numeric expressions.
    octal_word_parts: Vec<Span>,
    /// A `>>` or `>=` read as a misspelled `]`: the token's end offset,
    /// and what its second character stands for.
    split_type_close: Option<(usize, SplitTypeClose)>,
    /// The type being read is a declared type (`declared_type_expr`), where
    /// `>` and `>>` close arguments opened with `[`. Elsewhere a type sits
    /// inside an expression, whose bracket-counting lookaheads need every
    /// `[` closed by `]`.
    declared_type: bool,
    nested_preparation_checkpoint: Option<fn()>,
}

/// The second character of a `>>` or `>=` that closed type arguments.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SplitTypeClose {
    /// `>>`: the `]` of the enclosing type arguments.
    Bracket,
    /// `>=`: the `=` of a binding.
    Equals,
}

/// The binary operator a token spells (with the keyword after it, for
/// `not in`), its precedence, and its token count, from the grammar's
/// operator table.
fn binary_op_for_token(
    tag: TokenTag,
    keyword: Option<Keyword>,
    next_keyword: Option<Keyword>,
) -> Option<(BinaryOp, u8, usize)> {
    grammar::binary_operator_at(tag, keyword, next_keyword).map(|operator| {
        (
            operator.op,
            operator.precedence,
            1 + usize::from(operator.second.is_some()),
        )
    })
}

/// Drops a literal diagnostic that repeats an earlier one. The lexer validates
/// a literal it decodes, and the parser decodes the same text again for its
/// value; the lexer's diagnostics come first, so its report is the one kept.
/// The two decoders can end an escape's span at different offsets, so a
/// repeat is the same code starting at the same offset.
fn without_repeated_literal_diagnostics(mut diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let literal_key = |diagnostic: &Diagnostic| {
        let code = diagnostic.code.filter(|code| {
            matches!(
                code,
                DiagnosticCode::LexInvalidEscape
                    | DiagnosticCode::LexInvalidBytesEscape
                    | DiagnosticCode::LexInvalidString
            )
        })?;
        let label = diagnostic.labels.first()?;
        Some((code, label.span.source_id, label.span.start()))
    };
    let mut seen = Vec::new();
    diagnostics.retain(|diagnostic| {
        let Some(key) = literal_key(diagnostic) else {
            return true;
        };
        if seen.contains(&key) {
            return false;
        }
        seen.push(key);
        true
    });
    diagnostics
}

impl<'a> Parser<'a> {
    pub fn parse_source_arena_only(source_id: SourceId, source: &'a str) -> ArenaParseOutput {
        let symbols = crate::symbol::SymbolOwner::new();
        symbols.clone().with_current(|| {
            let mut parser = Self::from_source(source_id, source, symbols.clone());
            let cst = LazyCst::new(parser.source_id, parser.source, parser.token_table.clone());
            let mut arena = ArenaProgramBuilder::with_source_and_token_capacity_and_symbols(
                parser.source,
                parser.token_table.len(),
                symbols,
            );
            parser.skip_separators();
            while !parser.at(TokenKindMatch::Eof) {
                if parser.parse_statement_arena_only(&mut arena).is_none() {
                    parser.recover_statement();
                }
                parser.skip_separators();
            }
            let mut program = arena.finish();
            program.attach_doc_comments(parser.source_id, parser.source, &parser.token_table);
            ArenaParseOutput {
                arena: program,
                cst,
                diagnostics: parser.finish_diagnostics(),
            }
        })
    }

    pub fn parse_source_into_arena_builder(
        source_id: SourceId,
        source: &'a str,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> ArenaParseFragment {
        let symbols = arena.symbol_owner().clone();
        symbols.with_current(|| {
            Self::from_source_for_preparation(source_id, source, symbols.clone()).parse_into_arena_builder(arena)
        })
    }

    pub(crate) fn from_source(source_id: SourceId, source: &'a str, symbols: crate::symbol::SymbolOwner) -> Self {
        Self::from_source_with_lexer_checkpoint(source_id, source, symbols, None)
    }

    pub(crate) fn from_source_for_preparation(
        source_id: SourceId,
        source: &'a str,
        symbols: crate::symbol::SymbolOwner,
    ) -> Self {
        Self::from_source_with_lexer_checkpoint(
            source_id,
            source,
            symbols,
            crate::runtime::process::active_preparation_checkpoint(),
        )
    }

    fn from_source_with_lexer_checkpoint(
        source_id: SourceId,
        source: &'a str,
        symbols: crate::symbol::SymbolOwner,
        checkpoint: Option<fn()>,
    ) -> Self {
        let mut lexed = Lexer::new_with_symbols(source_id, source, symbols).lex_compact_with_checkpoint(checkpoint);
        lexed.note_escaped_raw_quotes(source);
        let mut parser = Self::new_with_token_table(source_id, source, lexed.token_table);
        parser.tokens_match_source = true;
        parser.quoted = lexed.quoted;
        parser.token_ends = lexed.token_ends;
        parser.diagnostics.extend(lexed.diagnostics);
        parser
    }

    pub(crate) fn may_import_modules(&self) -> bool {
        (0..self.token_table.len()).any(|index| self.token_table.keyword_at(index) == Some(Keyword::Use))
    }

    pub fn new_with_token_table(
        source_id: SourceId,
        source: &'a str,
        token_table: TokenTable,
    ) -> Self {
        let stray_line_continuations = token_table.line_continuations().to_vec();
        Self {
            source_id,
            source,
            token_table,
            tokens_match_source: false,
            quoted: Vec::new(),
            token_ends: Vec::new(),
            stray_line_continuations,
            octal_word_parts: Vec::new(),
            index: 0,
            comma_is_terminator: false,
            arm_body_start: None,
            pipe_is_boundary: false,
            trailing_statement_try: true,
            command_arg_expr: false,
            run_option_value_expr: false,
            condition_expr: false,
            head_as_index: None,
            block_depth: 0,
            parenthesized_expr_depth: 0,
            spine_height: 0,
            nesting_exceeded: false,
            diagnostics: Vec::new(),
            split_type_close: None,
            declared_type: false,
            nested_preparation_checkpoint: None,
        }
    }

    /// Whether the token just read was a `>>` or `>=` closing type
    /// arguments whose second character stands for `rest`; reading it
    /// clears it.
    pub(in crate::syntax::parser) fn take_split_type_close(&mut self, rest: SplitTypeClose) -> bool {
        if self.index > 0 && self.split_type_close == Some((self.previous_end(), rest)) {
            self.split_type_close = None;
            return true;
        }
        false
    }

    pub fn parse_arena_only(mut self) -> ArenaParseOutput {
        let cst = LazyCst::new(self.source_id, self.source, self.token_table.clone());
        let arena = self.parse_program_arena_only();
        ArenaParseOutput {
            arena,
            cst,
            diagnostics: self.finish_diagnostics(),
        }
    }

    pub fn parse_into_arena_builder(
        mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> ArenaParseFragment {
        arena.nesting = crate::syntax::arena::NestingMeter::default();
        let cst = LazyCst::new(self.source_id, self.source, self.token_table.clone());
        self.nested_preparation_checkpoint = Some(crate::runtime::process::preparation_checkpoint);
        let start = arena.root_statement_count();
        self.skip_separators();
        while !self.at(TokenKindMatch::Eof) {
            crate::runtime::process::preparation_checkpoint();
            if self.parse_statement_arena_only(arena).is_none() {
                self.recover_statement();
            }
            self.skip_separators();
        }
        let statements = arena.finish_root_statements_from(start);
        if self.tokens_match_source {
            arena.attach_doc_comments_with_tokens(self.source_id, self.source, statements, &self.token_table);
        } else {
            arena.attach_doc_comments_for_statements(self.source_id, self.source, statements);
        }
        ArenaParseFragment {
            statements,
            cst,
            diagnostics: self.finish_diagnostics(),
        }
    }

    fn parse_program_arena_only(&mut self) -> ArenaProgram {
        let mut arena = ArenaProgramBuilder::with_source_and_token_capacity(
            self.source,
            self.token_table.len(),
        );
        self.skip_separators();
        while !self.at(TokenKindMatch::Eof) {
            if self.parse_statement_arena_only(&mut arena).is_none() {
                self.recover_statement();
            }
            self.skip_separators();
        }
        let mut program = arena.finish();
        if self.tokens_match_source {
            program.attach_doc_comments(self.source_id, self.source, &self.token_table);
        } else {
            let tokens = Lexer::new(self.source_id, self.source).lex_compact().token_table;
            program.attach_doc_comments(self.source_id, self.source, &tokens);
        }
        program
    }

    pub(in crate::syntax::parser) fn current_binary_op(&self) -> Option<(BinaryOp, u8, usize)> {
        binary_op_for_token(
            self.current_tag(),
            self.current_keyword(),
            self.peek_keyword(1),
        )
    }

    /// The line continuation that the first token after the line breaks and
    /// comments at `index` begins, with that token's index.
    fn line_continuation_at(&self, index: usize) -> Option<(LineContinuation, usize)> {
        let mut first = index;
        while matches!(
            self.token_table.tag_at(first),
            Some(TokenTag::Newline | TokenTag::Comment)
        ) {
            first += 1;
        }
        if first == index {
            return None;
        }
        let continuation = grammar::line_continuation(
            self.token_table.tag_at(first)?,
            self.token_table.keyword_at(first),
            self.token_table.tag_at(first + 1),
            self.token_table.keyword_at(first + 1),
        )?;
        // An arm body has no `=>` of its own, so `.Name ... =>` on the line
        // after one is a mistaken arm head, not a member access. Leaving it
        // for the arm parser lets it say that the head must be qualified.
        if continuation == LineContinuation::Member
            && self.line_has_top_level_fat_arrow(first)
            && self.at_arm_body_top_level(first)
        {
            return None;
        }
        Some((continuation, first))
    }

    /// Whether token `at` follows the current arm body with every bracket
    /// the body opened closed again.
    fn at_arm_body_top_level(&self, at: usize) -> bool {
        let Some(start) = self.arm_body_start else {
            return false;
        };
        let mut depth = 0usize;
        for index in start..at {
            match self.token_table.tag_at(index) {
                Some(TokenTag::LParen | TokenTag::LBracket | TokenTag::LBrace) => depth += 1,
                Some(TokenTag::RParen | TokenTag::RBracket | TokenTag::RBrace) => {
                    let Some(shallower) = depth.checked_sub(1) else {
                        return false;
                    };
                    depth = shallower;
                }
                _ => {}
            }
        }
        depth == 0
    }

    /// Whether the line starting at token `first` has `=>` outside brackets.
    fn line_has_top_level_fat_arrow(&self, first: usize) -> bool {
        let mut depth = 0usize;
        let mut index = first;
        loop {
            match self.token_table.tag_at(index) {
                Some(TokenTag::FatArrow) if depth == 0 => return true,
                Some(TokenTag::LParen | TokenTag::LBracket | TokenTag::LBrace) => depth += 1,
                Some(TokenTag::RParen | TokenTag::RBracket | TokenTag::RBrace) => {
                    let Some(shallower) = depth.checked_sub(1) else {
                        return false;
                    };
                    depth = shallower;
                }
                Some(TokenTag::Newline) if depth == 0 => return false,
                Some(TokenTag::Eof) | None => return false,
                Some(_) => {}
            }
            index += 1;
        }
    }

    /// If the current token is a newline/comment and the next line starts with
    /// a binary operator that continues lines, return the binary op info, so
    /// the expression continues across the line break.
    pub(in crate::syntax::parser) fn continuation_binary_op(
        &self,
    ) -> Option<(BinaryOp, u8, usize)> {
        let (LineContinuation::Operator, first) = self.line_continuation_at(self.index)? else {
            return None;
        };
        binary_op_for_token(
            self.token_table.tag_at(first)?,
            self.token_table.keyword_at(first),
            self.token_table.keyword_at(first + 1),
        )
    }

    /// Like `peek_tag(n)` but skips intervening newlines and comments.
    pub(in crate::syntax::parser) fn peek_tag_skip_newlines(&self, n: usize) -> Option<TokenTag> {
        let mut offset = n;
        loop {
            match self.peek_tag(offset) {
                Some(TokenTag::Newline | TokenTag::Comment) => offset += 1,
                other => return other,
            }
        }
    }

    pub(in crate::syntax::parser) fn question_is_trailing_statement_try(&self) -> bool {
        if self.current_tag() != TokenTag::Question {
            return false;
        }
        let mut offset = 1usize;
        while self.peek_tag(offset) == Some(TokenTag::Comment) {
            offset += 1;
        }
        self.peek_tag(offset).is_some_and(|tag| grammar::TRAILING_TRY_END.contains(&tag))
    }

    /// Peek past newlines and return true if the next non-newline token is `|`.
    pub(in crate::syntax::parser) fn peeked_pipe_after_newlines(&self) -> bool {
        let mut offset = 0usize;
        while matches!(
            self.peek_tag(offset),
            Some(TokenTag::Newline | TokenTag::Comment)
        ) {
            offset += 1;
        }
        self.peek_tag(offset) == Some(TokenTag::Pipe)
    }

    pub(in crate::syntax::parser) fn at_command_end(&mut self, stop_before_block: bool) -> bool {
        self.skip_command_part_gap();
        self.at_terminator()
            || (self.comma_is_terminator && self.at(TokenKindMatch::Comma))
            || self.at(TokenKindMatch::Eof)
            || self.at(TokenKindMatch::Question)
            || (stop_before_block && self.at(TokenKindMatch::LBrace))
    }

    /// Skips the comments before the next part of a command, and accepts the
    /// `\` line continuations written in that gap when a part follows them.
    /// One with only a comment or the end of the statement after it stays
    /// stray: it continues nothing.
    fn skip_command_part_gap(&mut self) {
        let gap_start = self.previous_end();
        // The comment that ends the command's line is left for the statement
        // terminator, so the command's span stops before it as every other
        // statement's does.
        while self.current_tag() == TokenTag::Comment && !self.current_comment_is_line_terminator()
        {
            self.bump();
        }
        self.accept_line_continuations_since(gap_start);
    }

    /// Accepts the line continuations between the previous token and the
    /// current one, which begins the next part of a command.
    pub(in crate::syntax::parser) fn accept_line_continuations(&mut self) {
        self.accept_line_continuations_since(self.previous_end());
    }

    fn accept_line_continuations_since(&mut self, gap_start: usize) {
        if self.stray_line_continuations.is_empty()
            || self.at_terminator()
            || self.at(TokenKindMatch::Eof)
        {
            return;
        }
        let gap = gap_start..self.current_start();
        self.stray_line_continuations
            .retain(|offset| !gap.contains(&(*offset as usize)));
    }

    /// The parser's diagnostics once parsing is done, with one for each line
    /// continuation that no command accepted.
    pub(in crate::syntax::parser) fn finish_diagnostics(&mut self) -> Vec<Diagnostic> {
        for offset in std::mem::take(&mut self.stray_line_continuations) {
            let offset = offset as usize;
            self.diagnostics.push(
                Diagnostic::error("line continuation outside a command")
                    .with_code(DiagnosticCode::ParseLineContinuation)
                    .with_label(Label::primary(
                        self.span(offset, offset + 1),
                        "a `\\` joins lines only between the parts of a command, with more of the command on the next line",
                    ))
                    .with_note("an expression continues when the next line begins with an operator, `.name`, or `|>`, or inside an open bracket"),
            );
        }
        // The lexer reports nesting it could not scan through and stops, as
        // the parser does.
        let lexer_stopped = self
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == Some(DiagnosticCode::ParseNestingDepth));
        if self.nesting_exceeded || lexer_stopped {
            // What was parsed after the limit was passed is not the program
            // that was written, so its diagnostics would only mislead.
            // An interpolation refused by the lexer is refused again
            // at each level the parser reaches it through, so one report is
            // kept.
            self.diagnostics
                .retain(|diagnostic| diagnostic.code == Some(DiagnosticCode::ParseNestingDepth));
            self.diagnostics.truncate(1);
        }
        let mut diagnostics = std::mem::take(&mut self.diagnostics);
        self.remove_octal_word_diagnostics(&mut diagnostics);
        without_repeated_literal_diagnostics(diagnostics)
    }

    fn remove_octal_word_diagnostics(&mut self, diagnostics: &mut Vec<Diagnostic>) {
        if !self.octal_word_parts.is_empty() {
            self.octal_word_parts.sort_unstable();
            diagnostics.retain(|diagnostic| {
                diagnostic.code != Some(DiagnosticCode::LexInvalidOctal)
                    || diagnostic.labels.first().is_none_or(|label| {
                        self.octal_word_parts.binary_search(&label.span).is_err()
                    })
            });
        }
    }

    /// Parses one construct that counts as a level of nesting: an
    /// expression, a statement, a block, a pattern, a type, or a
    /// destructuring target.
    ///
    /// A construct that would be nested past the limit is reported and not
    /// parsed, so the parser itself never recurses deeper than the limit;
    /// parsing then stops at once, because skipping the construct leaves
    /// nothing sensible to continue from.
    pub(in crate::syntax::parser) fn nested<T>(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        parse: impl FnOnce(&mut Self, &mut ArenaProgramBuilder<'_>) -> Option<T>,
    ) -> Option<T> {
        let start = self.current_start();
        let Some(outer) = arena.nesting.open() else {
            self.report_nesting(self.span(start, self.current_end()));
            return None;
        };
        let spine = std::mem::replace(&mut self.spine_height, 0);
        let result = parse(self, arena);
        // The construct's own node tops whatever was finished inside it, and
        // the operator loop may have put more nodes above that.
        let height = self.spine_height.max(arena.nesting.take_height() + 1);
        self.spine_height = spine;
        if !arena.nesting.close(outer, height) {
            self.report_nesting(self.span(start, self.previous_end().max(start)));
        }
        if arena.nesting.exceeded() {
            // An interpolation's own parser may have been the one to report.
            self.stop_after_nesting_limit();
            return None;
        }
        result
    }

    /// Accounts for one more node the operator loop put above its operand.
    /// `flat` is a pipeline stage, which joins the stages before it instead
    /// of enclosing them.
    pub(in crate::syntax::parser) fn extend_spine(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        operand: Span,
        flat: bool,
    ) -> bool {
        let operands = arena.nesting.take_height();
        self.spine_height = if flat {
            self.spine_height.max(operands + 1)
        } else {
            self.spine_height.max(operands) + 1
        };
        if arena.nesting.fits(self.spine_height) {
            return true;
        }
        self.report_nesting(operand);
        false
    }

    fn report_nesting(&mut self, span: Span) {
        if self.nesting_exceeded {
            return;
        }
        self.diagnostics.push(
            Diagnostic::error(format!(
                "nesting is deeper than {} levels",
                crate::syntax::arena::MAX_NESTING_DEPTH
            ))
            .with_code(DiagnosticCode::ParseNestingDepth)
            .with_label(Label::primary(
                span,
                "this is nested too deeply; name an inner part with `let` or move it into a function",
            )),
        );
        self.stop_after_nesting_limit();
    }

    fn stop_after_nesting_limit(&mut self) {
        self.nesting_exceeded = true;
        self.index = self.token_table.len().saturating_sub(1);
    }

    pub(in crate::syntax::parser) fn at_run_segment_end(&mut self) -> bool {
        self.skip_command_part_gap();
        self.at_terminator()
            || self.at(TokenKindMatch::Eof)
            || self.at(TokenKindMatch::Question)
            || self.at(TokenKindMatch::LBrace)
            || self.at(TokenKindMatch::Pipe)
            || self.at(TokenKindMatch::PipeGt)
            || (self.parenthesized_expr_depth > 0 && self.at(TokenKindMatch::RParen))
    }

    pub(in crate::syntax::parser) fn at_pipe_stage_end(&mut self) -> bool {
        self.skip_comments();
        self.at_terminator()
            || self.at(TokenKindMatch::Eof)
            || self.at(TokenKindMatch::PipeGt)
            || self.at(TokenKindMatch::RParen)
            || self.at(TokenKindMatch::RBracket)
            || self.at(TokenKindMatch::Comma)
    }

    pub(in crate::syntax::parser) fn is_word_part_start(&self) -> bool {
        grammar::is_word_part(self.current_tag(), self.parenthesized_expr_depth > 0)
            || matches!(self.current_tag(), TokenTag::String | TokenTag::DollarIdent | TokenTag::DollarLBrace)
    }

    pub(in crate::syntax::parser) fn lookahead_is_ctx_block(&self) -> bool {
        grammar::name_starts_context(|offset| self.grammar_token(offset))
    }

    pub(in crate::syntax::parser) fn lookahead_is_assignment(&self) -> bool {
        let mut offset = 1;
        loop {
            match self.peek_tag(offset) {
                Some(TokenTag::Dot) if self.peek_tag(offset + 1) != Some(TokenTag::Dot) => {
                    if self.peek_label_name(offset + 1).is_some()
                        || self.peek_tag(offset + 1) == Some(TokenTag::ProcIdent)
                    {
                        offset += 2;
                    } else {
                        return false;
                    }
                }
                Some(TokenTag::LBracket) => {
                    offset += 1;
                    let mut depth = 1usize;
                    while let Some(tag) = self.peek_tag(offset) {
                        match tag {
                            TokenTag::LBracket => depth += 1,
                            TokenTag::RBracket => {
                                depth -= 1;
                                if depth == 0 {
                                    offset += 1;
                                    break;
                                }
                            }
                            TokenTag::Eof => {
                                return false;
                            }
                            _ => {}
                        }
                        offset += 1;
                    }
                    if depth != 0 {
                        return false;
                    }
                }
                _ => break,
            }
        }
        match self.peek_tag(offset) {
            Some(TokenTag::Equals) => true,
            Some(
                TokenTag::Plus
                | TokenTag::Minus
                | TokenTag::Star
                | TokenTag::Slash
                | TokenTag::Percent,
            ) => self.peek_tag(offset + 1) == Some(TokenTag::Equals),
            _ => false,
        }
    }

    pub(in crate::syntax::parser) fn lookahead_is_expr_call_or_postfix(&self) -> bool {
        grammar::name_has_postfix(|offset| self.grammar_token(offset))
    }

    pub(in crate::syntax::parser) fn lookahead_is_dotted_command(&self) -> bool {
        grammar::name_is_dotted_command(|offset| self.grammar_token(offset))
    }

    pub(in crate::syntax::parser) fn lookahead_is_env_expr_assignment_block(&self) -> bool {
        if self.current_tag() != TokenTag::LBrace {
            return false;
        }
        let mut index = self.index + 1;
        while matches!(
            self.token_table.tag_at(index),
            Some(TokenTag::Newline | TokenTag::Semicolon | TokenTag::Comment)
        ) {
            index += 1;
        }
        self.token_table.tag_at(index) == Some(TokenTag::Ident)
            && self.token_table.tag_at(index + 1) == Some(TokenTag::Equals)
    }

    /// Whether the name at the start of a statement is followed by a binary
    /// operator, `is`, or `as`, so the statement is an expression rather than
    /// a command. A `not` counts even without `in`, and `-` counts only when
    /// it is spaced like an operator rather than written as a flag.
    pub(in crate::syntax::parser) fn lookahead_is_expr_binary(&self) -> bool {
        grammar::name_has_binary(|offset| self.grammar_token(offset))
    }



    pub(in crate::syntax::parser) fn span_text(&self, span: Span) -> &str {
        &self.source[span.start()..span.end()]
    }

    pub(in crate::syntax::parser) fn skip_separators(&mut self) {
        while matches!(
            self.current_tag(),
            TokenTag::Newline | TokenTag::Semicolon | TokenTag::Comment
        ) {
            self.bump();
        }
    }

    pub(in crate::syntax::parser) fn skip_newlines(&mut self) {
        while self.current_tag() == TokenTag::Newline {
            self.bump();
        }
    }

    pub(in crate::syntax::parser) fn skip_pipeline_newlines(&mut self) {
        if let Some((LineContinuation::Pipeline, first)) = self.line_continuation_at(self.index) {
            self.index = first;
        }
    }

    /// Skips the newlines and comment lines between an expression and the
    /// line that continues it.
    pub(in crate::syntax::parser) fn skip_line_breaks(&mut self) {
        while matches!(self.current_tag(), TokenTag::Newline | TokenTag::Comment) {
            self.bump();
        }
    }

    /// Only `.name` continues: `./path` and `../path` begin bare paths.
    pub(in crate::syntax::parser) fn skip_postfix_newlines(&mut self) {
        if let Some((LineContinuation::Member, first)) = self.line_continuation_at(self.index) {
            self.index = first;
        }
    }

    pub(in crate::syntax::parser) fn skip_comments(&mut self) {
        while self.current_tag() == TokenTag::Comment {
            self.bump();
        }
    }

    pub(in crate::syntax::parser) fn at_terminator(&self) -> bool {
        matches!(
            self.current_tag(),
            TokenTag::Newline | TokenTag::Semicolon | TokenTag::RBrace | TokenTag::Eof
        ) || self.current_comment_is_line_terminator()
            || (self.comma_is_terminator && self.current_tag() == TokenTag::Comma)
    }

    fn current_comment_is_line_terminator(&self) -> bool {
        self.current_tag() == TokenTag::Comment
            && matches!(
                self.peek_tag(1),
                Some(TokenTag::Newline | TokenTag::Semicolon | TokenTag::RBrace | TokenTag::Eof)
            )
    }

    pub(in crate::syntax::parser) fn expect_terminator(&mut self) -> usize {
        if matches!(self.current_tag(), TokenTag::Newline | TokenTag::Semicolon)
            || (self.comma_is_terminator && self.current_tag() == TokenTag::Comma)
        {
            let end = self.current_end();
            self.bump();
            end
        } else if self.current_comment_is_line_terminator() {
            let end = self.current_start();
            self.bump();
            if matches!(self.current_tag(), TokenTag::Newline | TokenTag::Semicolon) {
                self.bump();
            }
            end
        } else if matches!(self.current_tag(), TokenTag::RBrace | TokenTag::Eof) {
            self.previous_end()
        } else if let Some(diagnostic) = self.foreign_statement_continuation() {
            let end = self.previous_end();
            self.diagnostics.push(diagnostic);
            self.recover_statement();
            end
        } else {
            self.diagnostic_here(
                "expected statement terminator",
                DiagnosticCode::ParseExpectedTerminator,
            );
            self.current_start()
        }
    }

    /// Constructs from other languages that look like a complete XSH
    /// statement followed by junk: `} catch e { ... }` after a `try` block,
    /// and `cond ? a : b`, which XSH reads as `cond?` followed by `a`. The
    /// caller skips the rest of the statement, so it is reported once.
    fn foreign_statement_continuation(&self) -> Option<Diagnostic> {
        let previous = self.token_table.tag_at(self.index.checked_sub(1)?)?;
        if previous == TokenTag::RBrace
            && self
                .current_name()
                .is_some_and(|name| name == "catch" || name == "except")
        {
            return Some(
                Diagnostic::error("XSH has no `catch`: `try { ... }` produces a Result")
                    .with_code(DiagnosticCode::ParseForeignSyntax)
                    .with_label(Label::primary(
                        self.current_span(),
                        "handle the Result with `??`, `match`, or `if let Err(error) = ...`",
                    )),
            );
        }
        let mut offset = 0;
        let at_question = self.current_tag() == TokenTag::Question;
        let ternary = (previous == TokenTag::Question || at_question)
            && loop {
                match self.peek_tag(offset) {
                    Some(TokenTag::Colon) => break true,
                    None
                    | Some(
                        TokenTag::Newline
                        | TokenTag::Semicolon
                        | TokenTag::LBrace
                        | TokenTag::RBrace
                        | TokenTag::Eof,
                    ) => break false,
                    _ => offset += 1,
                }
            };
        ternary.then(|| {
            Diagnostic::error("XSH has no `? :` conditional operator")
                .with_code(DiagnosticCode::ParseForeignSyntax)
                .with_label(Label::primary(
                    if at_question {
                        self.current_span()
                    } else {
                        self.previous_span()
                    },
                    "write `if condition { a } else { b }`",
                ))
        })
    }

    /// Skip the rest of a statement that failed to parse. A `{` opened on the
    /// skipped line is skipped through its matching `}`, so the body of an
    /// unparseable head (`function f() {`, `} elif c {`) is not reparsed as
    /// statements and its closing brace is not reported as a stray token.
    pub(in crate::syntax::parser) fn recover_statement(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.current_tag() {
                TokenTag::Eof => return,
                TokenTag::LBrace => depth += 1,
                TokenTag::RBrace if depth > 0 => depth -= 1,
                _ if depth == 0 && self.at_terminator() => break,
                _ => {}
            }
            self.bump();
        }
        self.bump();
    }

    pub(in crate::syntax::parser) fn recover_match_arm(&mut self) {
        while !matches!(
            self.current_tag(),
            TokenTag::Newline | TokenTag::Comma | TokenTag::RBrace | TokenTag::Eof
        ) {
            self.bump();
        }
        if matches!(self.current_tag(), TokenTag::Comma | TokenTag::Newline) {
            self.bump();
        }
    }

    pub(in crate::syntax::parser) fn expect_ident(&mut self, message: &str) -> Option<Name> {
        if self.current_tag() != grammar::BINDING_NAME {
            self.diagnostic_expected_name_here(message, DiagnosticCode::ParseExpectedIdent);
            return None;
        }
        let name = self
            .current_name()
            .expect("identifier token has name payload");
        self.bump();
        Some(name)
    }

    /// Explicit labels retain their token spelling without declaring lexical names.
    pub(in crate::syntax::parser) fn current_label_name(&self) -> Option<Name> {
        self.peek_label_name(0)
    }

    pub(in crate::syntax::parser) fn peek_label_name(&self, distance: usize) -> Option<Name> {
        self.token_table
            .label_text_at(self.index + distance)
            .map(Name::intern)
    }

    pub(in crate::syntax::parser) fn expect_label_name(&mut self, message: &str) -> Option<Name> {
        let Some(name) = self.current_label_name() else {
            self.diagnostic_here(message, DiagnosticCode::ParseExpectedLabel);
            return None;
        };
        self.bump();
        Some(name)
    }

    pub(in crate::syntax::parser) fn require_label_binding_name(
        &mut self,
        tag: TokenTag,
        span: Span,
    ) -> bool {
        if tag == TokenTag::Ident {
            return true;
        }
        self.diagnostics.push(
            Diagnostic::error("field labels cannot declare a keyword binding")
                .with_code(DiagnosticCode::ParseKeywordLabelBinding)
                .with_label(Label::primary(
                    span,
                    "supply an explicit value or rename this field to a legal binding name",
                )),
        );
        false
    }

    pub(in crate::syntax::parser) fn expect_member_name(&mut self, message: &str) -> Option<Name> {
        let Some(name) = self.current_member_name() else {
            self.diagnostic_here(message, DiagnosticCode::ParseExpectedIdent);
            return None;
        };
        self.bump();
        Some(name)
    }

    pub(in crate::syntax::parser) fn current_member_name(&self) -> Option<Name> {
        if self.current_tag() == TokenTag::ProcIdent {
            self.current_name()
        } else {
            self.current_label_name()
        }
    }

    pub(in crate::syntax::parser) fn expect_proc_ident(&mut self, message: &str) -> Option<Name> {
        if !self.matches_terms([grammar::COMMAND_MEMBER[1]], self.current_start()) {
            self.diagnostic_expected_name_here(message, DiagnosticCode::ParseExpectedIdent);
            return None;
        }
        let name = self
            .current_name()
            .expect("identifier token has name payload");
        self.bump();
        Some(name)
    }

    pub(in crate::syntax::parser) fn expect_module_path_segment(
        &mut self,
        message: &str,
    ) -> Option<Name> {
        if !matches!(self.current_tag(), TokenTag::Ident | TokenTag::ProcIdent) {
            self.diagnostic_here(message, DiagnosticCode::ParseExpectedIdent);
            return None;
        }
        let name = self
            .current_name()
            .expect("identifier token has name payload");
        self.bump();
        Some(name)
    }

    pub(in crate::syntax::parser) fn expect_keyword(
        &mut self,
        keyword: Keyword,
        message: &str,
    ) -> Option<Span> {
        if self.at_keyword(keyword) {
            Some(self.bump())
        } else {
            self.diagnostic_here(message, DiagnosticCode::ParseExpectedKeyword);
            None
        }
    }

    pub(in crate::syntax::parser) fn consume_keyword(&mut self, keyword: Keyword) -> Option<Span> {
        if self.at_keyword(keyword) {
            Some(self.bump())
        } else {
            None
        }
    }

    pub(in crate::syntax::parser) fn at_keyword(&self, keyword: Keyword) -> bool {
        self.current_keyword() == Some(keyword)
    }

    pub(in crate::syntax::parser) fn at_ident(&self, ident: &str) -> bool {
        self.current_tag() == TokenTag::Ident
            && self.current_name().is_some_and(|name| name == ident)
    }

    pub(in crate::syntax::parser) fn expect(
        &mut self,
        kind: TokenKindMatch,
        message: &str,
    ) -> Option<Span> {
        if self.at(kind) {
            Some(self.bump())
        } else {
            self.diagnostic_here(message, DiagnosticCode::ParseExpectedToken);
            None
        }
    }

    pub(in crate::syntax::parser) fn consume(&mut self, kind: TokenKindMatch) -> Option<Span> {
        if self.at(kind) {
            Some(self.bump())
        } else {
            None
        }
    }

    /// Consume `..` (two adjacent Dot tokens). Used for slice syntax inside brackets.
    pub(in crate::syntax::parser) fn consume_dot_dot(&mut self) -> bool {
        if self.matches_terms(grammar::RANGE_MARKER, self.current_start()) {
            self.bump();
            self.bump();
            true
        } else {
            false
        }
    }

    pub(in crate::syntax::parser) fn matches_terms(
        &self, terms: impl IntoIterator<Item = grammar::Term>, previous_end: usize,
    ) -> bool {
        self.matches_terms_at(0, terms, previous_end)
    }

    pub(in crate::syntax::parser) fn matches_terms_at(
        &self, distance: usize, terms: impl IntoIterator<Item = grammar::Term>, previous_end: usize,
    ) -> bool {
        let mut end = previous_end;
        terms.into_iter().enumerate().all(|(offset, term)| {
            let at = distance + offset;
            let Some(tag) = self.peek_tag(at) else { return false };
            if term.glued && self.peek_start(at) != Some(end) {
                return false;
            }
            let matches = match term.class {
                grammar::Class::Tag(expected) => tag == expected,
                grammar::Class::Name => {
                    const NAME_TAGS: u64 = (1 << TokenTag::Ident as u8) | (1 << TokenTag::ProcIdent as u8);
                    NAME_TAGS & (1 << tag as u8) != 0
                }
                _ => self.grammar_token(at).is_some_and(|mut token| {
                    token.glued = true;
                    term.matches(&token)
                }),
            };
            if matches {
                end = self.peek_end(at).expect("token end");
            }
            matches
        })
    }

    fn grammar_token(&self, offset: usize) -> Option<grammar::GrammarToken<'a>> {
        let tag = self.peek_tag(offset)?;
        let span = self.span_at(self.index + offset)?;
        Some(grammar::GrammarToken {
            tag, keyword: self.peek_keyword(offset), text: &self.source[span.start()..span.end()],
            glued: self.index + offset > 0 && self.start_at(self.index + offset) == self.end_at(self.index + offset - 1),
            next_glued: self.end_at(self.index + offset) == self.start_at(self.index + offset + 1),
            next_line_break: matches!(self.peek_tag(offset + 1), Some(TokenTag::Newline | TokenTag::Comment)),
        })
    }

    pub(in crate::syntax::parser) fn at(&self, kind: TokenKindMatch) -> bool {
        kind.matches(self.current_tag())
    }

    pub(in crate::syntax::parser) fn current_tag(&self) -> TokenTag {
        self.peek_tag(0)
            .expect("parser index always points at EOF token")
    }

    pub(in crate::syntax::parser) fn peek_tag(&self, distance: usize) -> Option<TokenTag> {
        self.token_table.tag_at(self.index + distance)
    }

    pub(in crate::syntax::parser) fn current_name(&self) -> Option<Name> {
        self.peek_name(0)
    }

    pub(in crate::syntax::parser) fn peek_name(&self, distance: usize) -> Option<Name> {
        self.token_table.name_at(self.index + distance)
    }

    pub(in crate::syntax::parser) fn current_keyword(&self) -> Option<Keyword> {
        self.peek_keyword(0)
    }

    pub(in crate::syntax::parser) fn peek_keyword(&self, distance: usize) -> Option<Keyword> {
        self.token_table.keyword_at(self.index + distance)
    }

    pub(in crate::syntax::parser) fn current_span(&self) -> Span {
        self.span_at(self.index)
            .expect("parser index always points at EOF token")
    }

    pub(in crate::syntax::parser) fn previous_span(&self) -> Span {
        self.span_at(self.index.saturating_sub(1))
            .expect("previous parser index points at a token")
    }

    pub(in crate::syntax::parser) fn current_start(&self) -> usize {
        self.start_at(self.index)
            .expect("parser index always points at EOF token")
    }

    pub(in crate::syntax::parser) fn current_end(&self) -> usize {
        self.end_at(self.index)
            .expect("parser index always points at EOF token")
    }

    pub(in crate::syntax::parser) fn previous_end(&self) -> usize {
        self.end_at(self.index.saturating_sub(1))
            .expect("previous parser index points at a token")
    }

    pub(in crate::syntax::parser) fn previous_start(&self) -> usize {
        self.start_at(self.index.saturating_sub(1))
            .expect("previous parser index points at a token")
    }

    pub(in crate::syntax::parser) fn peek_start(&self, distance: usize) -> Option<usize> {
        self.start_at(self.index + distance)
    }

    pub(in crate::syntax::parser) fn peek_end(&self, distance: usize) -> Option<usize> {
        self.index
            .checked_add(distance)
            .and_then(|i| self.end_at(i))
    }

    pub(in crate::syntax::parser) fn start_at(&self, index: usize) -> Option<usize> {
        self.token_table.start_at(index)
    }

    fn quoted_at(&self, start: usize) -> Option<literal::QuotedLiteral> {
        self.quoted.binary_search_by_key(&start, |(offset, _)| *offset)
            .ok().map(|index| self.quoted[index].1)
    }

    fn scan_quoted_at(&self, start: usize) -> Option<literal::QuotedScan> {
        self.quoted_at(start).map(literal::QuotedScan::Terminated)
            .or_else(|| literal::scan_quoted_literal(self.source, start, true))
    }

    pub(in crate::syntax::parser) fn end_at(&self, index: usize) -> Option<usize> {
        if let Some(&end) = self.token_ends.get(index) {
            return Some(end as usize);
        }
        self.end_at_rescanned(index)
    }

    fn end_at_rescanned(&self, index: usize) -> Option<usize> {
        let tag = self.token_table.tag_at(index)?;
        if matches!(tag, TokenTag::String | TokenTag::PathString | TokenTag::GlobString
            | TokenTag::EnvString | TokenTag::FmtString | TokenTag::PathFmtString
            | TokenTag::Bytes | TokenTag::Regex)
            && let Some(quoted) = self.quoted_at(self.token_table.start_at(index)?)
        {
            return Some(quoted.end);
        }
        self.token_table.end_at(index, self.source)
    }

    pub(in crate::syntax::parser) fn span_at(&self, index: usize) -> Option<Span> {
        Some(Span::new(self.source_id, self.start_at(index)?, self.end_at(index)?))
    }

    pub(in crate::syntax::parser) fn bump(&mut self) -> Span {
        let span = self.current_span();
        if self.current_tag() != TokenTag::Eof {
            self.index += 1;
        }
        span
    }

    pub(in crate::syntax::parser) fn diagnostic_expected_name_here(
        &mut self,
        message: &str,
        code: DiagnosticCode,
    ) {
        let Some(keyword) = self.current_keyword() else {
            self.diagnostic_here(message, code);
            return;
        };
        if self.follows_invalid_source() {
            return;
        }
        let word = keyword.as_str();
        self.diagnostics.push(
            Diagnostic::error(format!("{message}, found reserved word `{word}`"))
                .with_code(code)
                .with_label(Label::primary(
                    self.current_span(),
                    format!(
                        "`{word}` is reserved and cannot be used as a name; rename it, for example `{word}_value`"
                    ),
                )),
        );
    }

    pub(in crate::syntax::parser) fn diagnostic_here(
        &mut self,
        message: &str,
        code: DiagnosticCode,
    ) {
        if self.follows_invalid_source() {
            return;
        }
        self.diagnostics.push(
            Diagnostic::error(message)
                .with_code(code)
                .with_label(Label::primary(self.current_span(), message)),
        );
    }

    /// The lexer emits no token for source it rejects (a `'...'` string or a
    /// `$(...)` substitution), and its diagnostic already names the mistake.
    /// A parse error at the token right after that gap is only its echo.
    fn follows_invalid_source(&self) -> bool {
        let gap_start = if self.index == 0 {
            0
        } else {
            self.previous_end()
        };
        let gap_end = self.current_start();
        self.diagnostics.iter().any(|diagnostic| {
            diagnostic
                .code
                .is_some_and(|code| code.family() == DiagnosticFamily::Lex)
                && diagnostic.labels.first().is_some_and(|label| {
                    label.span.start() >= gap_start && label.span.end() <= gap_end
                })
        })
    }

    pub(in crate::syntax::parser) fn diagnostic_previous(
        &mut self,
        message: &str,
        code: DiagnosticCode,
    ) {
        self.diagnostics.push(
            Diagnostic::error(message)
                .with_code(code)
                .with_label(Label::primary(self.previous_span(), message)),
        );
    }

    pub(in crate::syntax::parser) fn diagnostic_at(
        &mut self,
        span: Span,
        message: &str,
        code: DiagnosticCode,
    ) {
        self.diagnostics.push(
            Diagnostic::error(message)
                .with_code(code)
                .with_label(Label::primary(span, message)),
        );
    }

    pub(in crate::syntax::parser) fn span(&self, start: usize, end: usize) -> Span {
        Span::new(self.source_id, start, end)
    }
}

#[derive(Clone, Copy)]
enum TokenKindMatch {
    Eof,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Colon,
    Dot,
    At,
    Question,
    Bang,
    DollarLBrace,
    Equals,
    Arrow,
    FatArrow,
    Minus,
    Lt,
    Gt,
    Pipe,
    PipeGt,
    GtGt,
    ErrorGt,
    ErrorGtGt,
}

impl TokenKindMatch {
    fn matches(self, tag: TokenTag) -> bool {
        matches!(
            (self, tag),
            (Self::Eof, TokenTag::Eof)
                | (Self::LParen, TokenTag::LParen)
                | (Self::RParen, TokenTag::RParen)
                | (Self::LBrace, TokenTag::LBrace)
                | (Self::RBrace, TokenTag::RBrace)
                | (Self::LBracket, TokenTag::LBracket)
                | (Self::RBracket, TokenTag::RBracket)
                | (Self::Comma, TokenTag::Comma)
                | (Self::Colon, TokenTag::Colon)
                | (Self::Dot, TokenTag::Dot)
                | (Self::At, TokenTag::At)
                | (Self::Question, TokenTag::Question)
                | (Self::Bang, TokenTag::Bang)
                | (Self::DollarLBrace, TokenTag::DollarLBrace)
                | (Self::Equals, TokenTag::Equals)
                | (Self::Arrow, TokenTag::Arrow)
                | (Self::FatArrow, TokenTag::FatArrow)
                | (Self::Minus, TokenTag::Minus)
                | (Self::Lt, TokenTag::Lt)
                | (Self::Gt, TokenTag::Gt)
                | (Self::Pipe, TokenTag::Pipe)
                | (Self::PipeGt, TokenTag::PipeGt)
                | (Self::GtGt, TokenTag::GtGt)
                | (Self::ErrorGt, TokenTag::ErrorGt)
                | (Self::ErrorGtGt, TokenTag::ErrorGtGt)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Parser, SourceId};
    use crate::diagnostic::DiagnosticCode;
    use crate::syntax::arena::{
        ArenaCommand, ArenaCommandArgKind, ArenaRunTailOperand, ArenaStmtKind,
    };

    #[test]
    fn preparation_list_parsing_checks_between_elements() {
        std::thread_local! {
            static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }

        fn checkpoint() {
            CHECKS.with(|checks| checks.set(checks.get() + 1));
        }

        for (length, expected) in [(3, 0), (513, 2)] {
            for malformed in [false, true] {
                let items = vec!["1"; length].join(", ");
                let end = if malformed { ", )]" } else { "]" };
                let source = format!("let values = [{items}{end}\n");
                let source_id = SourceId::new(0);
                let symbols = crate::symbol::SymbolOwner::new();
                let output = symbols.clone().with_current(|| {
                    let mut parser = Parser::from_source(source_id, &source, symbols);
                    parser.nested_preparation_checkpoint = Some(checkpoint);
                    parser.parse_arena_only()
                });

                assert_eq!(CHECKS.with(|checks| checks.replace(0)), expected);
                assert_eq!(output.diagnostics.is_empty(), !malformed, "{:?}", output.diagnostics);
                if !malformed {
                    assert_eq!(output.arena.statement_ids().count(), 1);
                }
            }
        }
    }

    #[test]
    fn preparation_brace_parsing_checks_between_entries() {
        std::thread_local! {
            static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }

        fn checkpoint() {
            CHECKS.with(|checks| checks.set(checks.get() + 1));
        }

        let source_id = SourceId::new(0);
        let parse = |source: &str, instrumented| {
            let symbols = crate::symbol::SymbolOwner::new();
            symbols.clone().with_current(|| {
                let mut parser = Parser::from_source(source_id, source, symbols);
                if instrumented {
                    parser.nested_preparation_checkpoint = Some(checkpoint);
                }
                parser.parse_arena_only()
            })
        };
        for (length, expected) in [(3, 0), (513, 2)] {
            let items = (0..length).map(|i| format!("field_{i}: 1")).collect::<Vec<_>>().join(", ");
            for malformed in [false, true] {
                let end = if malformed { ", invalid: )}" } else { "}" };
                let source = format!("let values = {{{items}{end}\n");
                let standalone = parse(&source, false);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), 0);
                let instrumented = parse(&source, true);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), expected);
                assert_eq!(instrumented.diagnostics.is_empty(), !malformed);
                assert_eq!(
                    format!("{:?}", instrumented.diagnostics),
                    format!("{:?}", standalone.diagnostics)
                );
                if !malformed {
                    assert_eq!(instrumented.arena.statement_ids().count(), 1);
                }
            }
        }

        for source in [
            "let value = {...base, field: 1}\n",
            "let value = {[\"key\"]: 1}\n",
            "let value = {[x]: x for x in [1]}\n",
        ] {
            let output = parse(source, true);
            assert!(output.diagnostics.is_empty(), "{source}: {:?}", output.diagnostics);
            assert_eq!(output.arena.statement_ids().count(), 1);
            assert_eq!(CHECKS.with(|checks| checks.replace(0)), 0);
        }
    }

    #[test]
    fn preparation_list_pattern_children_check_between_groups() {
        std::thread_local! {
            static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }
        fn checkpoint() {
            CHECKS.with(|checks| checks.set(checks.get() + 1));
        }

        for length in [3, 256, 257, 513] {
            let children = vec!["_"; length].join(", ");
            for malformed in [false, true] {
                let suffix = if malformed { ", ..rest, _" } else { "" };
                let source = format!("let result = match subject {{ [{children}{suffix}] => 1 }}\n");
                let symbols = crate::symbol::SymbolOwner::new();
                let parse = |instrumented| symbols.clone().with_current(|| {
                    let mut parser = Parser::from_source(SourceId::new(0), &source, symbols.clone());
                    if instrumented {
                        parser.nested_preparation_checkpoint = Some(checkpoint);
                    }
                    parser.parse_arena_only()
                });
                let standalone = parse(false);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), 0);
                let instrumented = parse(true);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), (length + 2 * usize::from(malformed) - 1) / 256);
                assert_eq!(instrumented.diagnostics.is_empty(), !malformed, "{:?}", instrumented.diagnostics);
                assert_eq!(format!("{:?}", instrumented.diagnostics), format!("{:?}", standalone.diagnostics));
                assert_eq!(instrumented.arena, standalone.arena);
            }
        }
    }

    #[test]
    fn preparation_declaration_parameters_check_between_groups() {
        std::thread_local! {
            static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }
        fn checkpoint() {
            CHECKS.with(|checks| checks.set(checks.get() + 1));
        }

        for length in [3, 256, 257, 513] {
            let params = (0..length).map(|index| format!("arg{index}: Int = {index}")).collect::<Vec<_>>().join(", ");
            for malformed in [false, true] {
                let suffix = if malformed { ", :" } else { "" };
                let source = format!("pure sample({params}{suffix}) -> Int {{ 1 }}\n");
                let symbols = crate::symbol::SymbolOwner::new();
                let parse = |instrumented| symbols.clone().with_current(|| {
                    let mut parser = Parser::from_source(SourceId::new(0), &source, symbols.clone());
                    if instrumented {
                        parser.nested_preparation_checkpoint = Some(checkpoint);
                    }
                    parser.parse_arena_only()
                });
                let standalone = parse(false);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), 0);
                let instrumented = parse(true);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), (length + usize::from(malformed) - 1) / 256);
                assert_eq!(instrumented.diagnostics.is_empty(), !malformed, "{:?}", instrumented.diagnostics);
                assert_eq!(format!("{:?}", instrumented.diagnostics), format!("{:?}", standalone.diagnostics));
                assert_eq!(instrumented.arena, standalone.arena);
            }
        }
    }

    #[test]
    fn preparation_record_schema_fields_check_between_groups() {
        std::thread_local! {
            static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }
        fn checkpoint() {
            CHECKS.with(|checks| checks.set(checks.get() + 1));
        }

        for length in [3, 256, 257, 513] {
            let fields = (0..length).map(|index| format!("field{index}: Int = {index}")).collect::<Vec<_>>().join(", ");
            for (suffix, malformed) in [("", false), (",\n", false), (",\n:", true)] {
                let source = format!("type Row = {{{fields}{suffix}}}\nassert true\n");
                let symbols = crate::symbol::SymbolOwner::new();
                let parse = |instrumented| symbols.clone().with_current(|| {
                    let mut parser = Parser::from_source(SourceId::new(0), &source, symbols.clone());
                    if instrumented {
                        parser.nested_preparation_checkpoint = Some(checkpoint);
                    }
                    parser.parse_arena_only()
                });
                let standalone = parse(false);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), 0);
                let instrumented = parse(true);
                let attempts = length + usize::from(malformed);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), (attempts - 1) / 256);
                assert_eq!(instrumented.diagnostics.is_empty(), !malformed, "{:?}", instrumented.diagnostics);
                assert_eq!(format!("{:?}", instrumented.diagnostics), format!("{:?}", standalone.diagnostics));
                assert_eq!(instrumented.arena, standalone.arena);
            }
        }
    }

    #[test]
    fn preparation_block_statements_check_between_groups() {
        std::thread_local! {
            static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }
        fn checkpoint() {
            CHECKS.with(|checks| checks.set(checks.get() + 1));
        }

        for length in [3, 256, 257, 513] {
            let statements = (0..length).map(|index| format!("let local{index} = {index}")).collect::<Vec<_>>().join("\n");
            for malformed in [false, true] {
                let suffix = if malformed { "\nlet = 1\n" } else { "\n" };
                let source = format!("if true {{\n{statements}{suffix}}}\n");
                let symbols = crate::symbol::SymbolOwner::new();
                let parse = |instrumented| symbols.clone().with_current(|| {
                    let mut parser = Parser::from_source(SourceId::new(0), &source, symbols.clone());
                    if instrumented {
                        parser.nested_preparation_checkpoint = Some(checkpoint);
                    }
                    parser.parse_arena_only()
                });
                let standalone = parse(false);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), 0);
                let instrumented = parse(true);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), (length + usize::from(malformed) - 1) / 256);
                assert_eq!(instrumented.diagnostics.is_empty(), !malformed, "{:?}", instrumented.diagnostics);
                assert_eq!(format!("{:?}", instrumented.diagnostics), format!("{:?}", standalone.diagnostics));
                assert_eq!(instrumented.arena, standalone.arena);
            }
        }
    }

    #[test]
    fn preparation_match_arms_check_between_groups() {
        std::thread_local! {
            static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }
        fn checkpoint() {
            CHECKS.with(|checks| checks.set(checks.get() + 1));
        }

        for length in [3, 256, 257, 513] {
            let arms = (0..length).map(|index| format!("{index} => {index}")).collect::<Vec<_>>().join("\n");
            for malformed in [false, true] {
                let suffix = if malformed { "\n99999\n" } else { "\n" };
                let source = format!("let value = match 1 {{\n{arms}{suffix}}}\n");
                let symbols = crate::symbol::SymbolOwner::new();
                let parse = |instrumented| symbols.clone().with_current(|| {
                    let mut parser = Parser::from_source(SourceId::new(0), &source, symbols.clone());
                    if instrumented {
                        parser.nested_preparation_checkpoint = Some(checkpoint);
                    }
                    parser.parse_arena_only()
                });
                let standalone = parse(false);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), 0);
                let instrumented = parse(true);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), (length + usize::from(malformed) - 1) / 256);
                assert_eq!(instrumented.diagnostics.is_empty(), !malformed, "{:?}", instrumented.diagnostics);
                assert_eq!(format!("{:?}", instrumented.diagnostics), format!("{:?}", standalone.diagnostics));
                assert_eq!(instrumented.arena, standalone.arena);
            }
        }
    }

    #[test]
    fn preparation_match_statement_arms_check_between_groups() {
        std::thread_local! {
            static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }
        fn checkpoint() {
            CHECKS.with(|checks| checks.set(checks.get() + 1));
        }

        for length in [3, 256, 257, 513] {
            let arms = (0..length)
                .map(|index| format!("{index} => assert true"))
                .collect::<Vec<_>>()
                .join("\n");
            for malformed in [false, true] {
                let suffix = if malformed { "\n99999\n" } else { "\n" };
                let source = format!("match 1 {{\n{arms}{suffix}}}\nassert true\n");
                let symbols = crate::symbol::SymbolOwner::new();
                let parse = |instrumented| symbols.clone().with_current(|| {
                    let mut parser = Parser::from_source(SourceId::new(0), &source, symbols.clone());
                    if instrumented {
                        parser.nested_preparation_checkpoint = Some(checkpoint);
                    }
                    parser.parse_arena_only()
                });
                let standalone = parse(false);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), 0);
                let instrumented = parse(true);
                // A malformed arm still counts as an attempt at the next boundary.
                assert_eq!(
                    CHECKS.with(|checks| checks.replace(0)),
                    (length + usize::from(malformed) - 1) / 256,
                    "{length}, {malformed}"
                );
                assert_eq!(instrumented.diagnostics.is_empty(), !malformed, "{:?}", instrumented.diagnostics);
                assert_eq!(format!("{:?}", instrumented.diagnostics), format!("{:?}", standalone.diagnostics));
                assert_eq!(instrumented.arena, standalone.arena);
                let mut statements = instrumented.arena.statement_ids();
                let first = statements.next().expect("match statement");
                let arena = &instrumented.arena.arena;
                let ArenaStmtKind::Match { arms, .. } = arena.stmt(first).kind else {
                    panic!("expected a match statement");
                };
                assert_eq!(arena.match_arms(arms).len(), length);
                assert!(matches!(
                    arena.stmt(statements.next().expect("statement after match")).kind,
                    ArenaStmtKind::Assert { .. }
                ));
                assert!(statements.next().is_none());
            }
        }
    }

    #[test]
    fn preparation_call_arguments_check_between_groups() {
        use crate::syntax::arena::{ArenaExprKind, ArenaExprOrRun};

        std::thread_local! {
            static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }
        fn checkpoint() {
            CHECKS.with(|checks| checks.set(checks.get() + 1));
        }

        for (length, expected) in [(3, 0), (256, 0), (257, 1), (513, 2)] {
            for malformed in [false, true] {
                let items = vec!["1"; length].join(", ");
                let end = if malformed { ", })" } else { ")" };
                let source = format!("let value = operation({items}{end}\n");
                let symbols = crate::symbol::SymbolOwner::new();
                let parse = |instrumented| symbols.clone().with_current(|| {
                    let mut parser = Parser::from_source(SourceId::new(0), &source, symbols.clone());
                    if instrumented {
                        parser.nested_preparation_checkpoint = Some(checkpoint);
                    }
                    parser.parse_arena_only()
                });
                let standalone = parse(false);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), 0);
                let instrumented = parse(true);
                // A malformed argument at the next boundary is still an attempt.
                let checks = if malformed && length == 256 { 1 } else { expected };
                assert_eq!(CHECKS.with(|actual| actual.replace(0)), checks, "{length}, {malformed}");
                assert_eq!(instrumented.diagnostics.is_empty(), !malformed, "{:?}", instrumented.diagnostics);
                assert_eq!(format!("{:?}", instrumented.diagnostics), format!("{:?}", standalone.diagnostics));
                assert_eq!(instrumented.arena, standalone.arena);
                if !malformed {
                    let arena = &instrumented.arena.arena;
                    let root = instrumented.arena.statement_ids().next().expect("one call binding");
                    let ArenaStmtKind::Let { initializer: ArenaExprOrRun::Expr(call), .. } = arena.stmt(root).kind else {
                        panic!("expected call binding");
                    };
                    let ArenaExprKind::Call { args, .. } = arena.expr_kind(call) else {
                        panic!("expected a call");
                    };
                    assert_eq!(arena.call_args(args).len(), length);
                }
            }
        }
    }

    #[test]
    fn command_path_octals_do_not_turn_into_expression_integers() {
        use crate::syntax::grammar::{earley::Recognizer, grammar, lex_grammar_tokens};

        let recognizer = Recognizer::new(grammar());
        for (source, accepted) in [
            ("run /tmp/0otmp/true\n", true),
            ("run printf /tmp/0o/0o9 /tmp/0xtmp /tmp/0btmp\n", true),
            ("let octal = 0o17\n", true),
            ("let invalid = 1/0otmp\n", false),
            ("run printf /tmp/0otmp (1/0o9)\n", false),
        ] {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            let grammar_tokens = lex_grammar_tokens(source).expect("octal tokens");
            assert_eq!(recognizer.recognize(&grammar_tokens).is_ok(), accepted, "{source}");
            assert_eq!(parsed.diagnostics.is_empty(), accepted, "{source}: {:?}", parsed.diagnostics);
            if !accepted {
                assert_eq!(parsed.diagnostics.iter().filter(|diag| {
                    diag.code == Some(DiagnosticCode::LexInvalidOctal)
                }).count(), 1, "{source}: {:?}", parsed.diagnostics);
            }
        }
    }

    #[test]
    fn supplied_token_table_does_not_replace_source_doc_comments() {
        let source_id = SourceId::new(0);
        let source = "##! doc\nlet x = 1\n";
        let lexed = super::Lexer::new(source_id, "       \nlet x = 1\n").lex_compact();
        let output = Parser::new_with_token_table(source_id, source, lexed.token_table).parse_arena_only();
        assert_eq!(output.arena.module_doc(), Some(super::Span::new(source_id, 0, "##! doc\n".len())));
    }

    #[test]
    fn preparation_run_tail_operands_check_between_groups() {
        std::thread_local! {
            static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }
        fn checkpoint() {
            CHECKS.with(|checks| checks.set(checks.get() + 1));
        }

        for length in [3, 256, 257, 513] {
            let redirect = length / 2;
            let tail = (0..length)
                .map(|index| if index == redirect {
                    "> output.log".to_owned()
                } else {
                    format!("word_{index}")
                })
                .collect::<Vec<_>>()
                .join(" ");
            for malformed in [false, true] {
                let suffix = if malformed { " @" } else { "" };
                let source = format!("run /bin/true {tail}{suffix}\nassert true\n");
                let symbols = crate::symbol::SymbolOwner::new();
                let parse = |instrumented| symbols.clone().with_current(|| {
                    let mut parser = Parser::from_source(SourceId::new(0), &source, symbols.clone());
                    if instrumented {
                        parser.nested_preparation_checkpoint = Some(checkpoint);
                    }
                    parser.parse_arena_only()
                });
                let standalone = parse(false);
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), 0);
                let instrumented = parse(true);
                assert_eq!(
                    CHECKS.with(|checks| checks.replace(0)),
                    (length + usize::from(malformed) - 1) / 256,
                    "{length}, {malformed}"
                );
                assert_eq!(instrumented.diagnostics.is_empty(), !malformed, "{:?}", instrumented.diagnostics);
                assert_eq!(format!("{:?}", instrumented.diagnostics), format!("{:?}", standalone.diagnostics));
                assert_eq!(instrumented.arena, standalone.arena);
                let arena = &instrumented.arena.arena;
                let first = instrumented.arena.statement_ids().next().expect("run statement");
                let ArenaStmtKind::Command(cmd_id) = arena.stmt(first).kind else {
                    panic!("expected command");
                };
                let ArenaCommand::Run(run_id) = &arena.command_stmt(cmd_id).command else {
                    panic!("expected run");
                };
                let form = arena.run_form(*run_id);
                let [segment] = arena.run_segments(form.segments) else {
                    panic!("expected one run segment");
                };
                assert!(!segment.grouped);
                let operands = arena.run_tail_operands(segment.tail);
                assert_eq!(operands.len(), length);
                for (index, operand) in operands.iter().enumerate() {
                    assert_eq!(matches!(operand, ArenaRunTailOperand::Redirection(_)), index == redirect);
                }
            }
        }
    }

    #[test]
    fn parses_run_compound_word_and_result_operator() {
        let output =
            Parser::parse_source_arena_only(SourceId::new(0), "run make -j${cpu.count()} ?\n");

        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let arena = &output.arena.arena;
        let root: Vec<_> = output.arena.statement_ids().collect();
        let ArenaStmtKind::Command(cmd_id) = arena.stmt(root[0]).kind else {
            panic!("expected command");
        };
        let ArenaCommand::Run(run_id) = &arena.command_stmt(cmd_id).command else {
            panic!("expected run");
        };
        let form = arena.run_form(*run_id);
        assert!(form.propagate);
        let segments = arena.run_segments(form.segments);
        let [ArenaRunTailOperand::Argument(arg_id)] = arena.run_tail_operands(segments[0].tail)
        else {
            panic!("expected one run argument");
        };
        let arg = arena.command_arg(*arg_id);
        let ArenaCommandArgKind::Word(parts) = &arg.kind else {
            panic!("expected word");
        };
        assert_eq!(arena.word_parts(*parts).len(), 2);
    }

    #[test]
    fn parses_bare_command_as_proc_not_run() {
        let output = Parser::parse_source_arena_only(SourceId::new(0), "make -j4\n");

        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let arena = &output.arena.arena;
        let root: Vec<_> = output.arena.statement_ids().collect();
        let ArenaStmtKind::Command(cmd_id) = arena.stmt(root[0]).kind else {
            panic!("expected command");
        };
        assert!(matches!(
            arena.command_stmt(cmd_id).command,
            ArenaCommand::Proc { .. }
        ));
    }

    #[test]
    fn rejects_proc_without_signature() {
        let output = Parser::parse_source_arena_only(SourceId::new(0), "proc build { }\n");

        assert!(
            output
                .diagnostics
                .iter()
                .any(|diag| diag.code == Some(DiagnosticCode::ParseRequiredSignature))
        );
    }

    #[test]
    fn parses_declarations_control_flow_and_records() {
        let source = r#"
use fs
proc main(args: List[Str]) -> Result[Unit] {
  let pkg = { name: "x", version }
  if true { print "ok" } else { return Err(Error(kind: "x")) }
  for arg in args { print ${arg} }
}
"#;
        let output = Parser::parse_source_arena_only(SourceId::new(0), source);

        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        assert_eq!(output.arena.statement_ids().count(), 2);
    }

    #[test]
    fn rejects_expression_string_interpolation() {
        let output = Parser::parse_source_arena_only(SourceId::new(0), "let x = \"${name}\"\n");

        let diagnostic = output
            .diagnostics
            .iter()
            .find(|diag| diag.code == Some(DiagnosticCode::ParseExprStringInterpolation))
            .expect("expected interpolation diagnostic");
        assert!(diagnostic.message.contains("raw strings"));
        assert!(diagnostic.notes.iter().any(|note| note.contains("r\"\"\"")));
    }

    #[test]
    fn rejects_interpolation_in_path_strings() {
        let output = Parser::parse_source_arena_only(SourceId::new(0), "let x = p\"${name}\"\n");

        let diagnostic = output
            .diagnostics
            .iter()
            .find(|diag| diag.code == Some(DiagnosticCode::ParsePathStringInterpolation))
            .expect("expected p-string interpolation diagnostic");
        assert!(diagnostic.message.contains("do not interpolate"));
        assert!(diagnostic.notes.iter().any(|note| note.contains("literal")));

        let escaped = Parser::parse_source_arena_only(SourceId::new(0), "let x = p\"\\${name}\"\n");
        assert!(
            escaped.diagnostics.is_empty(),
            "escaped interpolation marker should remain literal: {:?}",
            escaped.diagnostics
        );
    }

    #[test]
    fn explains_dollar_names_in_expression_context() {
        let output =
            Parser::parse_source_arena_only(SourceId::new(0), "env { FOO = $foo } { print ok }\n");

        let diagnostic = output
            .diagnostics
            .iter()
            .find(|diag| diag.code == Some(DiagnosticCode::ParseDollarName))
            .expect("dollar name diagnostic");
        assert!(diagnostic.message.contains("command-word syntax"));
        assert!(diagnostic.message.contains("use `name` directly"));
    }
}
