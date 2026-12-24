#![allow(clippy::single_call_fn)]

use super::Span;
use super::{
    BinaryOp, Diagnostic, DurationLiteral, FixHint, FloatLiteral, IntLiteral, Keyword, Label, Name,
    Parser, StreamStageKind, TokenKindMatch, TokenTag, UnaryOp, decode_bytes_literal_for, literal,
};
use crate::diagnostic::DiagnosticCode;
use crate::syntax::arena::{
    ArenaCallArgInput, ArenaCompQualifier, ArenaExprKind, ArenaListElementInput, ArenaPipeStage,
    ArenaPipeStageKind, ArenaProgramBuilder, ArenaRange, ArenaRecordFieldInput, ArenaStreamStage,
    BlockId, ExprId, RunFormId,
};
use crate::syntax::grammar::{self, LineContinuation, PrimaryForm};
use crate::syntax::grouping;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub(super) struct ArenaOnlyExpr {
    pub(super) id: ExprId,
    pub(super) span: Span,
    bare_ident: Option<Name>,
}

/// One entry of a brace literal, before its entries say whether it is a
/// record or a set.
enum BraceEntry {
    Field(ArenaRecordFieldInput),
    /// A bare name: a punned field in a record, an element in a set.
    Shorthand {
        name: Name,
        value: ExprId,
        span: Span,
    },
    Element {
        value: ExprId,
        span: Span,
    },
}

/// Accumulates `a |> b |> c` stages across loop iterations of
/// `parse_precedence_arena_only`, deferring the arena commit until the chain
/// ends (no more `|>` follows). This is cheaper than the old with_arena
/// bridge, which rebuilt and re-lowered the whole accumulated tree on every
/// additional stage. `input` is the already-committed `ExprId` the chain
/// started from; `left.id` is stale while a chain is pending (only `left.span`
/// stays accurate) — every other postfix branch must seal first.
enum ArenaPendingPipeline {
    Value {
        input: ExprId,
    },
    Pipeline {
        input: ExprId,
        stages: Vec<ArenaPipeStage>,
    },
    Structured {
        input: ExprId,
        stages: Vec<ArenaStreamStage>,
    },
}

impl ArenaPendingPipeline {
    fn seal(self, arena: &mut ArenaProgramBuilder<'_>, span: Span) -> ExprId {
        match self {
            ArenaPendingPipeline::Value { input } => input,
            ArenaPendingPipeline::Pipeline { input, stages } => {
                arena.build_pipeline_expr(input, stages, span)
            }
            ArenaPendingPipeline::Structured { input, stages } => {
                arena.build_structured_pipeline_expr(input, stages, span)
            }
        }
    }
}

/// Fold one more `|>` stage into the pending pipeline state. `input` is only
/// used when `pending` is `None` (the very first stage in the chain) — it
/// must be the `ExprId` of the operand the chain started from. A `Structured`
/// (stream-only) pipeline that then receives an `Expr` stage gets sealed into
/// a concrete node and wrapped as the input of a new mixed `Pipeline`,
/// mirroring the old with_arena bridge's `_ => Pipeline { input: Box::new(left), .. }`
/// fallback arm.
fn extend_arena_pending_pipeline(
    arena: &mut ArenaProgramBuilder<'_>,
    pending: Option<ArenaPendingPipeline>,
    input: ExprId,
    prev_span: Span,
    stage_kind: ArenaPipeStageKind,
    stage_span: Span,
) -> ArenaPendingPipeline {
    match (pending, stage_kind) {
        (None, ArenaPipeStageKind::Stream(stream)) => ArenaPendingPipeline::Structured {
            input,
            stages: vec![stream],
        },
        (None, ArenaPipeStageKind::Expr(expr_id)) => {
            if let Some(input) = arena.build_value_pipeline_stage(input, expr_id, stage_span) {
                ArenaPendingPipeline::Value { input }
            } else {
                let stage = arena.build_pipe_stage(ArenaPipeStageKind::Expr(expr_id), stage_span);
                ArenaPendingPipeline::Pipeline {
                    input,
                    stages: vec![stage],
                }
            }
        }
        (
            Some(ArenaPendingPipeline::Structured { input, mut stages }),
            ArenaPipeStageKind::Stream(stream),
        ) => {
            stages.push(stream);
            ArenaPendingPipeline::Structured { input, stages }
        }
        (
            Some(ArenaPendingPipeline::Structured { input, stages }),
            ArenaPipeStageKind::Expr(expr_id),
        ) => {
            let sealed = arena.build_structured_pipeline_expr(input, stages, prev_span);
            if let Some(input) = arena.build_value_pipeline_stage(sealed, expr_id, stage_span) {
                ArenaPendingPipeline::Value { input }
            } else {
                let stage = arena.build_pipe_stage(ArenaPipeStageKind::Expr(expr_id), stage_span);
                ArenaPendingPipeline::Pipeline {
                    input: sealed,
                    stages: vec![stage],
                }
            }
        }
        (Some(ArenaPendingPipeline::Value { input }), ArenaPipeStageKind::Expr(expr_id)) => {
            if let Some(input) = arena.build_value_pipeline_stage(input, expr_id, stage_span) {
                ArenaPendingPipeline::Value { input }
            } else {
                let stage = arena.build_pipe_stage(ArenaPipeStageKind::Expr(expr_id), stage_span);
                ArenaPendingPipeline::Pipeline {
                    input,
                    stages: vec![stage],
                }
            }
        }
        (Some(ArenaPendingPipeline::Value { input }), ArenaPipeStageKind::Stream(stream)) => {
            ArenaPendingPipeline::Structured {
                input,
                stages: vec![stream],
            }
        }
        (Some(ArenaPendingPipeline::Pipeline { input, mut stages }), kind) => {
            stages.push(arena.build_pipe_stage(kind, stage_span));
            ArenaPendingPipeline::Pipeline { input, stages }
        }
    }
}

impl<'a> Parser<'a> {
    fn parse_if_expr_arena_only(
        &mut self,
        start: usize,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        self.bump();
        arena.begin_if_expr_branches();
        let Some(condition) = self.parse_condition_arena_only(arena) else {
            arena.discard_if_expr_branches();
            return None;
        };
        let Some((value, mut end)) = self.parse_braced_value_expr_arena_only("if branch", arena)
        else {
            arena.discard_if_expr_branches();
            return None;
        };
        arena.push_if_expr_branch_input(condition.id, value.id);
        let mut else_value = None;
        while let Some(implied_if) = self.consume_else() {
            if implied_if || self.consume_keyword(Keyword::If).is_some() {
                let Some(condition) = self.parse_condition_arena_only(arena) else {
                    arena.discard_if_expr_branches();
                    return None;
                };
                let Some((value, branch_end)) =
                    self.parse_braced_value_expr_arena_only("else-if branch", arena)
                else {
                    arena.discard_if_expr_branches();
                    return None;
                };
                end = branch_end;
                arena.push_if_expr_branch_input(condition.id, value.id);
            } else {
                let Some((value, branch_end)) =
                    self.parse_braced_value_expr_arena_only("else branch", arena)
                else {
                    arena.discard_if_expr_branches();
                    return None;
                };
                end = branch_end;
                else_value = Some(value.id);
                break;
            }
        }
        let else_value = match else_value {
            Some(value) => value,
            None => {
                self.diagnostic_here(
                    "if expressions require an `else` branch",
                    DiagnosticCode::ParseIfExpressionElse,
                );
                arena.push_null_expr(self.current_span())
            }
        };
        let branches = arena.finish_if_expr_branches();
        let span = self.span(start, end);
        Some(ArenaOnlyExpr {
            id: arena.push_if_expr(branches, else_value, span),
            span,
            bare_ident: None,
        })
    }

    fn parse_braced_value_expr_arena_only(
        &mut self,
        _context: &str,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<(ArenaOnlyExpr, usize)> {
        let start = self.current_start();
        let block = self.parse_block_arena_only(arena)?;
        let span = self.span(start, self.previous_end());
        Some((
            ArenaOnlyExpr {
                id: arena.push_value_block_expr(block, span),
                span,
                bare_ident: None,
            },
            span.end(),
        ))
    }

    fn parse_match_expr_arena_only(
        &mut self,
        start: usize,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        self.bump();
        let value = self.parse_head_expr_arena_only(arena)?;
        self.expect(TokenKindMatch::LBrace, "expected `{` to start match arms")?;
        self.skip_separators();
        arena.begin_match_expr_arms();
        let mut else_arm = None;
        self.in_nested_group(|parser| {
            let mut attempted = 0usize;
            while !parser.at(TokenKindMatch::RBrace) && !parser.at(TokenKindMatch::Eof) {
                if attempted != 0 && attempted & 255 == 0
                    && let Some(checkpoint) = parser.nested_preparation_checkpoint
                {
                    checkpoint();
                }
                attempted += 1;
                if parser
                    .parse_match_expr_arm_arena_only(arena, &mut else_arm)
                    .is_none()
                {
                    parser.recover_match_arm();
                }
                parser.skip_separators();
            }
        });
        let end = self
            .expect(TokenKindMatch::RBrace, "expected `}` to close match")
            .map(|span| span.end())
            .unwrap_or_else(|| self.current_end());
        let span = self.span(start, end);
        let arms = arena.finish_match_expr_arms();
        Some(ArenaOnlyExpr {
            id: arena.push_match_expr(value.id, arms, span),
            span,
            bare_ident: None,
        })
    }

    fn parse_match_expr_arm_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        else_arm: &mut Option<Span>,
    ) -> Option<()> {
        let start = self.current_start();
        let (pattern, guard, spelling) = self.parse_match_arm_head_arena_only(arena, else_arm)?;
        let value_start = self.current_start();
        let value = if self.at(TokenKindMatch::LBrace)
            && !self.brace_starts_record_value()
            && !self.brace_starts_set()
        {
            self.parse_braced_value_expr_arena_only("match arm", arena)?
                .0
                .id
        } else {
            let outer_arm_body = self.arm_body_start.replace(self.index);
            let value = self.parse_expr_id_arena_only(arena);
            self.arm_body_start = outer_arm_body;
            value?
        };
        let value_end = self.previous_end();
        if !self.at(TokenKindMatch::Comma) && !self.at_terminator() {
            let body = self.span(value_start, value_end);
            if self.span_text(body) == "fail" {
                self.diagnostics.push(
                    Diagnostic::error("`fail` in a match that gives a value needs braces")
                        .with_code(DiagnosticCode::ParseExpectedTerminator)
                        .with_label(Label::primary(body, "this arm must give a value"))
                        .with_note("write `=> { fail FAILURE }`"),
                );
                return None;
            }
            self.diagnostic_here("expected `,` or newline after match arm", DiagnosticCode::ParseExpectedTerminator);
        }
        if self.consume(TokenKindMatch::Comma).is_some() {
            self.skip_newlines();
        }
        let span = self.span(start, value_end);
        arena.push_match_expr_arm_input_id(pattern, guard, value, spelling, span);
        Some(())
    }

    fn brace_starts_record_value(&self) -> bool {
        self.brace_starts_record(true)
    }

    /// Whether `{` starts a record whose first field is written out as
    /// `name:`, `"key":`, `[key]:`, or `...spread`; a `match` statement arm
    /// body is otherwise a block.
    pub(super) fn brace_starts_field_record(&self) -> bool {
        self.brace_starts_record(false)
    }

    /// `shorthand` also accepts `{}` and a first shorthand field `{name, ...}`.
    fn brace_starts_record(&self, shorthand_or_empty: bool) -> bool {
        let mut offset = 1;
        while matches!(
            self.peek_tag(offset),
            Some(TokenTag::Newline | TokenTag::Comment)
        ) {
            offset += 1;
        }
        if (shorthand_or_empty && self.peek_tag(offset) == Some(TokenTag::RBrace))
            || (self.peek_tag(offset) == Some(TokenTag::Dot)
                && self.peek_tag(offset + 1) == Some(TokenTag::Dot))
        {
            return true;
        }
        if self.peek_tag(offset) == Some(TokenTag::LBracket) {
            let mut depth = 1;
            offset += 1;
            while depth > 0 {
                match self.peek_tag(offset) {
                    Some(TokenTag::LBracket) => depth += 1,
                    Some(TokenTag::RBracket) => depth -= 1,
                    None | Some(TokenTag::Eof) => return false,
                    _ => {}
                }
                offset += 1;
            }
            while matches!(
                self.peek_tag(offset),
                Some(TokenTag::Newline | TokenTag::Comment)
            ) {
                offset += 1;
            }
            return self.peek_tag(offset) == Some(TokenTag::Colon);
        }
        let mut shorthand = shorthand_or_empty && self.peek_tag(offset) == Some(TokenTag::Ident)
            || shorthand_or_empty
                && (self.peek_tag(offset) == Some(TokenTag::Keyword)
                    && !self
                        .peek_keyword(offset)
                        .is_some_and(|keyword| grammar::BLOCK_ONLY_KEYWORDS.contains(&keyword)));
        if self.peek_label_name(offset).is_none() && self.peek_tag(offset) != Some(TokenTag::String)
        {
            return false;
        }
        offset += 1;
        while self.peek_tag(offset) == Some(TokenTag::Dot)
            && self.peek_label_name(offset + 1).is_some()
        {
            shorthand = false;
            offset += 2;
        }
        while matches!(
            self.peek_tag(offset),
            Some(TokenTag::Newline | TokenTag::Comment)
        ) {
            offset += 1;
        }
        self.peek_tag(offset) == Some(TokenTag::Colon)
            || (shorthand
                && matches!(
                    self.peek_tag(offset),
                    Some(TokenTag::Comma | TokenTag::RBrace)
                ))
    }

    /// Whether `{` opens a set literal or set comprehension that
    /// `brace_starts_record` does not already send to the brace-literal
    /// parser: the first entry is an expression, not a bare name, and a `,`
    /// or a comprehension's `for` follows it before the entry's line ends.
    /// A block's first statement never has a `,` outside brackets unless it
    /// starts with a statement keyword or is a command, and a command starts
    /// with a name that an operand, not a call, an index, a member, or an
    /// operator, follows.
    pub(super) fn brace_starts_set(&mut self) -> bool {
        let mut offset = 1;
        while matches!(
            self.peek_tag(offset),
            Some(TokenTag::Newline | TokenTag::Comment)
        ) {
            offset += 1;
        }
        let first = offset;
        match self.peek_tag(first) {
            Some(TokenTag::Ident | TokenTag::ProcIdent) => {
                // A comprehension's projection may be a dotted name, which
                // before any other word would be a command.
                let mut after_name = first + 1;
                while self.peek_tag(after_name) == Some(TokenTag::Dot)
                    && self.peek_start(after_name) == self.peek_end(after_name - 1)
                    && matches!(
                        self.peek_tag(after_name + 1),
                        Some(TokenTag::Ident | TokenTag::ProcIdent)
                    )
                {
                    after_name += 2;
                }
                while matches!(
                    self.peek_tag(after_name),
                    Some(TokenTag::Newline | TokenTag::Comment)
                ) {
                    after_name += 1;
                }
                let comprehension = self.peek_tag(after_name) == Some(TokenTag::Keyword)
                    && self.peek_keyword(after_name) == Some(Keyword::For);
                let conversion = self.peek_name(first + 1).is_some_and(|name| name == "as");
                // The statement parser's own test of the name, read from
                // where the name is.
                let brace = self.index;
                self.index += first;
                let expression = !self.lookahead_is_assignment()
                    && !self.lookahead_is_dotted_command()
                    && (self.lookahead_is_expr_call_or_postfix()
                        || self.lookahead_is_expr_binary());
                self.index = brace;
                if !(expression || comprehension || conversion || self.line_continuation_at(self.index + first + 1).is_some()) {
                    return false;
                }
            }
            Some(TokenTag::Keyword) => {
                if !matches!(
                    self.peek_keyword(first),
                    Some(
                        Keyword::True
                            | Keyword::False
                            | Keyword::Null
                            | Keyword::Not
                            | Keyword::If
                            | Keyword::Match
                    )
                ) {
                    return false;
                }
            }
            Some(
                TokenTag::String
                | TokenTag::PathString
                | TokenTag::FmtString
                | TokenTag::PathFmtString
                | TokenTag::EnvString
                | TokenTag::Int
                | TokenTag::Float
                | TokenTag::Duration
                | TokenTag::Bytes
                | TokenTag::LParen
                | TokenTag::Minus
                | TokenTag::Bang,
            ) => {}
            _ => return false,
        }
        let mut depth = 0usize;
        loop {
            match self.peek_tag(offset) {
                Some(
                    TokenTag::LParen
                    | TokenTag::LBracket
                    | TokenTag::LBrace
                    | TokenTag::DollarLBrace,
                ) => depth += 1,
                Some(TokenTag::RParen | TokenTag::RBracket | TokenTag::RBrace) => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                Some(TokenTag::Comma) if depth == 0 => return true,
                Some(TokenTag::Keyword)
                    if depth == 0 && self.peek_keyword(offset) == Some(Keyword::For) =>
                {
                    return offset > first;
                }
                // An entry continues after an operator or onto a continuation
                // line. A plain next statement still makes this a block.
                Some(TokenTag::Newline | TokenTag::Comment) if depth == 0 => {
                    let mut previous = offset - 1;
                    while previous > first && matches!(self.peek_tag(previous), Some(TokenTag::Newline | TokenTag::Comment)) { previous -= 1; }
                    let pending = grammar::binary_operator_at(self.peek_tag(previous).expect("entry token"), self.peek_keyword(previous), self.peek_keyword(previous + 1)).is_some()
                        || self.peek_name(previous).is_some_and(|name| name == "is" || name == "as");
                    if !pending && self.line_continuation_at(self.index + offset).is_none() {
                        return match self.peek_tag_skip_newlines(offset) {
                            Some(TokenTag::Comma) => true,
                            Some(TokenTag::Keyword) => {
                                let mut next = offset;
                                while matches!(self.peek_tag(next), Some(TokenTag::Newline | TokenTag::Comment)) { next += 1; }
                                self.peek_keyword(next) == Some(Keyword::For)
                            }
                            _ => false,
                        };
                    }
                }
                Some(TokenTag::Semicolon | TokenTag::Equals) if depth == 0 => return false,
                Some(TokenTag::Eof) | None => return false,
                _ => {}
            }
            offset += 1;
        }
    }

    /// Shell `[ -f x ]`, `[[ -n $x ]]`, and `[ $x -lt 3 ]` conditions. A list
    /// literal never starts with a flag word or `$name`, so these shapes are
    /// reported once and skipped through the last `]` on the line, along
    /// with a following `; then` or `; do`. A bare `[[` is not enough: a
    /// nested list or comprehension (`[[a, 2] for x in xs]`) starts the same way.
    fn skip_shell_test(&mut self) -> bool {
        if self.current_tag() != TokenTag::LBracket {
            return false;
        }
        let shell_word = |at: usize| {
            (self.peek_tag(at) == Some(TokenTag::Minus)
                && self.peek_tag(at + 1) == Some(TokenTag::Ident)
                && self.peek_start(at + 1) == self.peek_end(at))
                || matches!(
                    self.peek_tag(at),
                    Some(TokenTag::DollarIdent | TokenTag::DollarLBrace)
                )
        };
        let shell_test =
            shell_word(1) || (self.peek_tag(1) == Some(TokenTag::LBracket) && shell_word(2));
        if !shell_test {
            return false;
        }
        let start = self.current_start();
        let mut offset = 0;
        let mut last_close = None;
        while let Some(tag) = self.peek_tag(offset) {
            match tag {
                TokenTag::RBracket => last_close = Some(offset),
                TokenTag::LBrace | TokenTag::Newline | TokenTag::Semicolon | TokenTag::Eof => break,
                _ => {}
            }
            offset += 1;
        }
        let Some(last_close) = last_close else {
            return false;
        };
        let end = self.peek_end(last_close).unwrap_or(start);
        self.diagnostics.push(
            Diagnostic::error(
                "`[ ... ]` is shell test syntax; an XSH condition is a Bool expression",
            )
            .with_code(DiagnosticCode::ParseForeignSyntax)
            .with_label(Label::primary(
                self.span(start, end),
                "write an expression such as `p\"x\".exists()?` or `count < 3`",
            )),
        );
        for _ in 0..=last_close {
            self.bump();
        }
        if self.current_tag() == TokenTag::Semicolon
            && self
                .peek_label_name(1)
                .is_some_and(|name| name == "then" || name == "do")
        {
            self.bump();
            self.bump();
        }
        true
    }

    pub(super) fn parse_condition_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        self.parse_condition_with_body_boundary_arena_only(arena, true)
    }

    pub(super) fn parse_guard_condition_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        self.parse_condition_with_body_boundary_arena_only(arena, false)
    }

    fn parse_condition_with_body_boundary_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        followed_by_body: bool,
    ) -> Option<ArenaOnlyExpr> {
        let previous = self.condition_expr;
        self.condition_expr = followed_by_body;
        let condition = (|| {
            let start = self.current_start();
            if self.skip_shell_test() {
                // The block still parses when it follows; a shell `; then`
                // line ends here and statement recovery takes over.
                if !self.at(TokenKindMatch::LBrace) {
                    return None;
                }
                let span = self.span(start, self.previous_end());
                return Some(ArenaOnlyExpr {
                    id: arena.push_bool_expr(true, span),
                    span,
                    bare_ident: None,
                });
            }
            if self.consume_keyword(Keyword::Let).is_some() {
                self.skip_newlines();
                let (pattern, _) = self.parse_pattern_arena_only(arena)?;
                self.skip_newlines();
                self.expect(
                    TokenKindMatch::Equals,
                    "expected `=` after condition pattern",
                );
                self.skip_newlines();
                let value = self.parse_precedence_arena_only(0, arena)?;
                let span = self.span(start, value.span.end());
                Some(ArenaOnlyExpr {
                    id: arena.push_pattern_condition_expr(value.id, pattern, span),
                    span,
                    bare_ident: None,
                })
            } else {
                self.parse_precedence_arena_only(0, arena)
            }
        })();
        self.condition_expr = previous;
        condition
    }

    /// An expression that a body block follows (a `for` iterable, a `match`
    /// subject, a `with` value), read like a condition: a qualified pattern
    /// test such as `x is E.V {` ends before the block unless the brace holds
    /// a payload.
    pub(super) fn parse_head_expr_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        let previous = std::mem::replace(&mut self.condition_expr, true);
        let expr = self.parse_precedence_arena_only(0, arena);
        self.condition_expr = previous;
        expr
    }

    /// Runs `parse` inside a bracket, brace, or argument list. What the
    /// enclosing construct changed about where an expression ends stops at
    /// the delimiter: inside it a `|>` adds a stage even within a pipeline
    /// stage, a spaced `?` before the closer tries the expression even
    /// within a command argument, `,` does not end a statement even within a
    /// `match` arm or `with` binding, and a brace after a qualified pattern
    /// test is its payload even within a condition.
    pub(super) fn in_nested_group<T>(&mut self, parse: impl FnOnce(&mut Self) -> T) -> T {
        let pipe_is_boundary = std::mem::replace(&mut self.pipe_is_boundary, false);
        let trailing_statement_try = std::mem::replace(&mut self.trailing_statement_try, true);
        let comma_is_terminator = std::mem::replace(&mut self.comma_is_terminator, false);
        let condition_expr = std::mem::replace(&mut self.condition_expr, false);
        let result = parse(self);
        self.pipe_is_boundary = pipe_is_boundary;
        self.trailing_statement_try = trailing_statement_try;
        self.comma_is_terminator = comma_is_terminator;
        self.condition_expr = condition_expr;
        result
    }

    pub(super) fn parse_expr_id_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ExprId> {
        self.parse_precedence_arena_only(0, arena)
            .map(|expr| expr.id)
    }

    /// Whether the next two tokens spell `||` or `&&`, with or without a
    /// gap. A single `|` or `&` is a set operator; a doubled one is the
    /// C-style boolean operator and is reported before it can be read as two
    /// set operators.
    fn at_doubled_boolean_operator(&self) -> bool {
        matches!(
            (self.current_tag(), self.peek_tag(1)),
            (TokenTag::Pipe, Some(TokenTag::Pipe)) | (TokenTag::Amp, Some(TokenTag::Amp))
        )
    }

    /// When the precedence loop stops on a token that looks like a C-style
    /// boolean operator (`||`, `&&`) or a `then` keyword, emit a
    /// constructive diagnostic that names the offending token and points the
    /// agent at the word-form `or`/`and` operators instead of the block brace
    /// that follows. This turns a ~10-turn operator-spelling discovery into a
    /// one-line fix without changing any valid-program parsing.
    ///
    /// An adjacent `&&` or `||` is unambiguous, so the parse continues as
    /// `and`/`or` (returned with its token count) and the brace that follows
    /// is not reported a second time.
    fn report_unsupported_boolean_operator(&mut self) -> Option<(BinaryOp, usize)> {
        let adjacent = self.peek_start(1) == Some(self.current_end());
        let (unsupported, supported, span, recovered) = match (self.current_tag(), self.peek_tag(1))
        {
            (TokenTag::Pipe, Some(TokenTag::Pipe)) => {
                let span = self.span(self.current_start(), self.peek_end(1).unwrap());
                ("||", "or", span, adjacent.then_some(BinaryOp::Or))
            }
            (TokenTag::Amp, Some(TokenTag::Amp)) => {
                let span = self.span(self.current_start(), self.peek_end(1).unwrap());
                ("&&", "and", span, adjacent.then_some(BinaryOp::And))
            }
            (TokenTag::Ident, _) if self.at_ident("then") => {
                let span = self.current_span();
                self.diagnostics.push(
                    Diagnostic::error("the `then` keyword is not used in XSH")
                        .with_code(DiagnosticCode::ParseUnsupportedThen)
                        .with_label(Label::primary(
                            span,
                            "XSH `if`/`while`/`for` heads are followed directly by `{`, not `then`",
                        )),
                );
                return None;
            }
            _ => return None,
        };
        let spaced = |text: Option<char>| text.is_none_or(char::is_whitespace);
        let before = if spaced(self.source[..span.start()].chars().next_back()) { "" } else { " " };
        let after = if spaced(self.source[span.end()..].chars().next()) { "" } else { " " };
        self.diagnostics.push(
            Diagnostic::error(format!(
                "unsupported operator '{unsupported}': XSH boolean operators are the word forms '{supported}'"
            ))
            .with_code(DiagnosticCode::ParseUnsupportedBooleanOperator)
            .with_label(Label::primary(
                span,
                format!("use '{supported}' instead of '{unsupported}'"),
            ))
            .with_fix_hint(FixHint::replacement(
                span,
                format!("replace with `{supported}`"),
                format!("{before}{supported}{after}"),
            ).exact()),
        );
        recovered.map(|op| (op, 2))
    }

    fn report_comparison_chain(
        &mut self,
        arena: &ArenaProgramBuilder<'_>,
        pairs: &[ExprId],
        chain: crate::source::Span,
    ) {
        let mut operands = Vec::new();
        let mut operators = Vec::new();
        for pair in pairs {
            let ArenaExprKind::Binary { op, left, right } = arena.expr_kind(*pair) else {
                return;
            };
            if operands.is_empty() {
                operands.push(left);
            }
            operands.push(right);
            operators.push(match op {
                BinaryOp::Lt => "<",
                BinaryOp::Le => "<=",
                BinaryOp::Gt => ">",
                _ => ">=",
            });
        }
        let texts = operands
            .iter()
            .map(|operand| {
                let span = arena.expr_span(*operand);
                self.source[span.start()..span.end()].to_string()
            })
            .collect::<Vec<_>>();
        let is_plain = |text: &str| {
            !text.is_empty()
                && text
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        };
        let middle_is_plain = texts[1..texts.len() - 1].iter().all(|text| is_plain(text));
        let note = if middle_is_plain {
            let rewritten = operators
                .iter()
                .enumerate()
                .map(|(index, op)| format!("{} {op} {}", texts[index], texts[index + 1]))
                .collect::<Vec<_>>()
                .join(" and ");
            format!("write `{rewritten}`")
        } else {
            "bind each middle operand with `let` so it is evaluated once, then write `a < b and b < c` with the bound names".to_string()
        };
        self.diagnostics.push(
            Diagnostic::error("an ordering chain is written as comparisons joined by `and`")
                .with_code(DiagnosticCode::ParseComparisonChain)
                .with_label(Label::primary(chain, "this chain compares more than two operands"))
                .with_note(note),
        );
    }

    /// Report the unsupported integer-division spellings while retaining a
    /// division-shaped AST for parser recovery. Int `/` is the documented
    /// truncating integer-division spelling; `//` and `div` are not operators.
    fn report_unsupported_integer_division(&mut self) -> Option<usize> {
        let (span, replacement, tokens) = if self.current_tag() == TokenTag::Slash
            && self.peek_tag(1) == Some(TokenTag::Slash)
            && self.peek_start(1) == Some(self.current_end())
        {
            (
                self.span(self.current_start(), self.peek_end(1).unwrap()),
                "//",
                2,
            )
        } else if self.current_tag() == TokenTag::Ident && self.at_ident("div") {
            (self.current_span(), "div", 1)
        } else {
            return None;
        };

        self.diagnostics.push(
            Diagnostic::error(format!(
                "unsupported integer-division operator '{replacement}': use `/` on Int operands"
            ))
            .with_code(DiagnosticCode::ParseUnsupportedIntegerDivision)
            .with_label(Label::primary(
                span,
                "use `/` on Int operands; it truncates the result",
            ))
            .with_fix_hint(FixHint::replacement(
                span,
                "replace with integer `/`",
                "/",
            )),
        );
        Some(tokens)
    }

    fn parse_precedence_arena_only(
        &mut self,
        min_prec: u8,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        self.nested(arena, |parser, arena| {
            let command_arg_root = parser.command_arg_expr;
            if command_arg_root {
                parser.command_arg_expr = false;
            }
            let left = parser.parse_prefix_arena_only(arena)?;
            parser.spine_height = arena.nesting.take_height() + 1;
            parser.parse_operators_after_arena_only(left, min_prec, command_arg_root, arena)
        })
    }

    /// Whether a run form that just ended heads a pipeline: `|>` follows it,
    /// directly or on the next line, after an optional `?` that propagates
    /// the run form's failure.
    pub(super) fn at_run_pipeline(&self) -> bool {
        let after_try = self.index + usize::from(self.current_tag() == TokenTag::Question);
        self.token_table.tag_at(after_try) == Some(TokenTag::PipeGt)
            || matches!(
                self.line_continuation_at(after_try),
                Some((LineContinuation::Pipeline, _))
            )
    }

    /// The pipeline that a run form heads in statement or initializer
    /// position, where a run form is otherwise a command: the run form is the
    /// pipeline's first value, and the rest reads as any expression does.
    pub(super) fn parse_run_pipeline_arena_only(
        &mut self,
        run_id: RunFormId,
        run_span: Span,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        let head = self.run_value_arena_only(run_id, run_span, arena);
        self.parse_operators_after_arena_only(head, 0, false, arena)
    }

    /// A run form as a value. The `?` before a pipeline belongs to the run
    /// form, as a trailing `?` always does; elsewhere a `?` is left for the
    /// operator loop.
    fn run_value_arena_only(
        &mut self,
        run_id: RunFormId,
        run_span: Span,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> ArenaOnlyExpr {
        let value = ArenaOnlyExpr {
            id: arena.push_run_expr_id(run_id, run_span),
            span: run_span,
            bare_ident: None,
        };
        if !(self.at(TokenKindMatch::Question) && self.at_run_pipeline()) {
            return value;
        }
        self.bump();
        let span = self.span(run_span.start(), self.previous_end());
        ArenaOnlyExpr {
            id: arena.push_try_expr(value.id, span),
            span,
            bare_ident: None,
        }
    }

    /// Applies the postfix forms, binary operators, pattern tests, and
    /// pipeline stages that follow `left`, down to `min_prec`.
    fn parse_operators_after_arena_only(
        &mut self,
        mut left: ArenaOnlyExpr,
        min_prec: u8,
        command_arg_root: bool,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        let mut pending_pipeline: Option<ArenaPendingPipeline> = None;
        let mut extended = false;
        // The conversion this loop built last, while it is still `left`.
        let mut conversion: Option<ExprId> = None;
        let mut pattern_test: Option<ExprId> = None;
        loop {
            // Coming round again means the pass before applied one form to
            // `left`.
            if extended && !self.extend_spine(arena, left.span, pending_pipeline.is_some()) {
                return None;
            }
            extended = true;
            self.skip_postfix_newlines();
            self.skip_pipeline_newlines();
            if self.at_run_option_grouped_boundary(left.span.end()) {
                break;
            }
            // A typed command argument ends at whitespace or a line break.
            if command_arg_root
                && (self.current_start() > left.span.end()
                    || matches!(self.current_tag(), TokenTag::Newline | TokenTag::Comment))
            {
                break;
            }
            let continues_pipeline = pending_pipeline.is_some()
                && min_prec == 0
                && !self.pipe_is_boundary
                && self.at(TokenKindMatch::PipeGt);
            if !continues_pipeline && let Some(pending) = pending_pipeline.take() {
                left.id = pending.seal(arena, left.span);
            }
            // A conversion takes no member, index, or call suffix: its type
            // has already read every `.`, `[`, and `?` written directly after
            // it, so one that reached here would apply to the conversion only
            // by an accident of spacing. Write `(text as Int).float()`.
            let after_conversion = conversion == Some(left.id) && pending_pipeline.is_none();
            let after_pattern_test = pattern_test == Some(left.id);
            if !after_conversion
                && self.matches_terms(grammar::PostfixForm::SafeMember.lead(command_arg_root), left.span.end())
            {
                let try_end = self.current_end();
                self.bump();
                self.bump();
                let name = self.expect_member_name("expected field name after `?.`")?;
                if matches!(name.as_str().as_str(), "require" | "require_exact" | "require_stripped") && self.consume(TokenKindMatch::LParen).is_some() {
                    while matches!(self.current_tag(), TokenTag::Newline | TokenTag::Comment) {
                        self.bump();
                    }
                    let schema = if self.at(TokenKindMatch::RParen) {
                        None
                    } else {
                        Some(self.parse_type_expr(arena)?)
                    };
                    while matches!(self.current_tag(), TokenTag::Newline | TokenTag::Comment) {
                        self.bump();
                    }
                    self.expect(TokenKindMatch::RParen, "expected `)` after require schema");
                    let try_span = self.span(left.span.start(), try_end);
                    let try_id = arena.push_try_expr(left.id, try_span);
                    let span = self.span(left.span.start(), self.previous_end());
                    let id = arena.push_require_with_policy(try_id, schema, match name.as_str().as_str() { "require_exact" => crate::syntax::arena::UnknownFields::Reject, "require_stripped" => crate::syntax::arena::UnknownFields::Strip, _ => crate::syntax::arena::UnknownFields::Preserve }, span);
                    left = ArenaOnlyExpr {
                        id,
                        span,
                        bare_ident: None,
                    };
                } else {
                    let span = self.span(left.span.start(), self.previous_end());
                    let id = arena.push_null_safe_field_expr(left.id, name, span);
                    left = ArenaOnlyExpr {
                        id,
                        span,
                        bare_ident: None,
                    };
                }
            } else if self.at(TokenKindMatch::Question)
                && !(after_pattern_test && self.current_start() == left.span.end())
                && !self.matches_terms(grammar::PostfixForm::SafeIndex.lead(command_arg_root), left.span.end())
                && (self.matches_terms(grammar::PostfixForm::Propagation.lead(command_arg_root), left.span.end())
                    || (self.trailing_statement_try && self.question_is_trailing_statement_try()))
            {
                self.bump();
                let span = self.span(left.span.start(), self.previous_end());
                let id = arena.push_try_expr(left.id, span);
                left = ArenaOnlyExpr {
                    id,
                    span,
                    bare_ident: None,
                };
            } else if min_prec == 0
                && !self.pipe_is_boundary
                && self.consume(TokenKindMatch::PipeGt).is_some()
            {
                let (stage_kind, stage_span) = self.parse_pipe_stage_arena_only(arena)?;
                let prev_span = left.span;
                let span = self.span(left.span.start(), stage_span.end());
                pending_pipeline = Some(extend_arena_pending_pipeline(
                    arena,
                    pending_pipeline.take(),
                    left.id,
                    prev_span,
                    stage_kind,
                    stage_span,
                ));
                left = ArenaOnlyExpr {
                    id: left.id,
                    span,
                    bare_ident: None,
                };
            } else if !after_conversion
                && self.matches_terms(grammar::PostfixForm::Member.lead(command_arg_root), left.span.end())
                && self.peek_tag(1) != Some(TokenTag::Dot)
            {
                self.bump();
                let name = self.expect_member_name("expected field name after `.`")?;
                // These receivers also name user callable fields and removed
                // contract calls; ordinary arguments reach semantic resolution.
                let is_contract_call = left
                    .bare_ident
                    .is_some_and(|module| matches!(module.as_str().as_str(), "record" | "module"));
                if matches!(name.as_str().as_str(), "require" | "require_exact" | "require_stripped")
                    && !is_contract_call
                    && self.consume(TokenKindMatch::LParen).is_some()
                {
                    while matches!(self.current_tag(), TokenTag::Newline | TokenTag::Comment) {
                        self.bump();
                    }
                    let schema = if self.at(TokenKindMatch::RParen) {
                        None
                    } else {
                        Some(self.parse_type_expr(arena)?)
                    };
                    while matches!(self.current_tag(), TokenTag::Newline | TokenTag::Comment) {
                        self.bump();
                    }
                    self.expect(TokenKindMatch::RParen, "expected `)` after require schema");
                    let span = self.span(left.span.start(), self.previous_end());
                    let id = arena.push_require_with_policy(left.id, schema, match name.as_str().as_str() { "require_exact" => crate::syntax::arena::UnknownFields::Reject, "require_stripped" => crate::syntax::arena::UnknownFields::Strip, _ => crate::syntax::arena::UnknownFields::Preserve }, span);
                    left = ArenaOnlyExpr {
                        id,
                        span,
                        bare_ident: None,
                    };
                } else {
                    let span = self.span(left.span.start(), self.previous_end());
                    let id = arena.push_field_expr(left.id, name, span);
                    left = ArenaOnlyExpr {
                        id,
                        span,
                        bare_ident: None,
                    };
                }
            } else if !after_conversion
                && (self.matches_terms(grammar::PostfixForm::Index.lead(command_arg_root), left.span.end())
                    || self.matches_terms(grammar::PostfixForm::SafeIndex.lead(command_arg_root), left.span.end()))
            {
                let guarded = self.consume(TokenKindMatch::Question).is_some();
                self.expect(TokenKindMatch::LBracket, "expected `[` after `?`");
                let bounds = self.in_nested_group(
                    |parser| -> Option<(Option<ExprId>, Option<Option<ExprId>>)> {
                        if parser.consume_dot_dot() {
                            let end = if parser.at(TokenKindMatch::RBracket) {
                                None
                            } else {
                                Some(parser.parse_precedence_arena_only(0, arena)?.id)
                            };
                            return Some((None, Some(end)));
                        }
                        let first = parser.parse_precedence_arena_only(0, arena)?;
                        if !parser.consume_dot_dot() {
                            return Some((Some(first.id), None));
                        }
                        let end = if parser.at(TokenKindMatch::RBracket) {
                            None
                        } else {
                            Some(parser.parse_precedence_arena_only(0, arena)?.id)
                        };
                        Some((Some(first.id), Some(end)))
                    },
                )?;
                self.expect(
                    TokenKindMatch::RBracket,
                    "expected `]` after index expression",
                );
                let span = self.span(left.span.start(), self.previous_end());
                let id = match bounds {
                    (Some(index), None) if guarded => {
                        arena.push_guarded_index_expr(left.id, index, span)
                    }
                    (Some(index), None) => arena.push_index_expr(left.id, index, span),
                    (start, end) if guarded => {
                        arena.push_guarded_slice_expr(left.id, start, end.flatten(), span)
                    }
                    (start, end) => arena.push_slice_expr(left.id, start, end.flatten(), span),
                };
                left = ArenaOnlyExpr {
                    id,
                    span,
                    bare_ident: None,
                };
            } else if !after_conversion
                && self.matches_terms(grammar::PostfixForm::Call.lead(command_arg_root), left.span.end())
            {
                self.bump();
                if let Some(id) = self.parse_schema_intrinsic(arena, left)? {
                    left = ArenaOnlyExpr { id, span: self.span(left.span.start(), self.previous_end()), bare_ident: None };
                    continue;
                }
                let args = self.parse_call_args_arena_only(arena);
                self.expect(TokenKindMatch::RParen, "expected `)` after call arguments");
                let span = self.span(left.span.start(), self.previous_end());
                let id = arena.push_call_expr(left.id, args, span);
                left = ArenaOnlyExpr {
                    id,
                    span,
                    bare_ident: None,
                };
            } else if self.at(TokenKindMatch::LBrace)
                && !self.condition_expr
                && arena_expr_is_process_command(arena, left.id)
            {
                self.skip_removed_builder_block_arena_only(arena, left.span)?;
            } else {
                if self.current_binary_op().is_none() && self.continuation_binary_op().is_some() {
                    self.skip_line_breaks();
                }
                // `as` converts only where no other form owns the word: the
                // `as` that ends an `atomically replace` destination is found
                // before the destination is parsed, and a pattern reads its
                // own `as NAME` before control returns here.
                if self.at_ident("as") && !self.at_head_as() {
                    if min_prec > grammar::CONVERSION {
                        break;
                    }
                    if let Some(pending) = pending_pipeline.take() {
                        left.id = pending.seal(arena, left.span);
                    }
                    self.bump();
                    let target = self.parse_type_expr(arena)?;
                    let span = self.span(left.span.start(), self.previous_end());
                    left = ArenaOnlyExpr {
                        id: arena.push_convert_expr(left.id, target, span),
                        span,
                        bare_ident: None,
                    };
                    conversion = Some(left.id);
                    continue;
                }
                if self.at_ident("is") {
                    if min_prec > grammar::PATTERN_TEST {
                        break;
                    }
                    if let Some(pending) = pending_pipeline.take() {
                        left.id = pending.seal(arena, left.span);
                    }
                    self.bump();
                    self.skip_newlines();
                    let (pattern, pattern_span) = self.parse_pattern_test_arena_only(arena)?;
                    let span = self.span(left.span.start(), pattern_span.end());
                    let inner_span = arena.expr_span(left.id);
                    let grouped = left.span.start() < inner_span.start()
                        && left.span.end() > inner_span.end();
                    if !grouped
                        && matches!(
                            arena.expr_kind(left.id),
                            ArenaExprKind::Binary {
                                op: BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge,
                                ..
                            }
                        )
                    {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "group ordering comparisons explicitly when mixing pattern tests",
                            )
                            .with_code(DiagnosticCode::ParseMixedComparison)
                            .with_label(Label::primary(
                                span,
                                "add parentheses around the intended comparison",
                            )),
                        );
                    }
                    left = ArenaOnlyExpr {
                        id: arena.push_pattern_test_expr(left.id, pattern, span),
                        span,
                        bare_ident: None,
                    };
                    pattern_test = Some(left.id);
                    continue;
                }
                let unsupported_integer_division = self.report_unsupported_integer_division();
                let (op, prec, tokens) = if let Some(tokens) = unsupported_integer_division {
                    (
                        BinaryOp::Div,
                        grammar::binary_precedence(BinaryOp::Div),
                        tokens,
                    )
                } else if self.at_doubled_boolean_operator() {
                    let Some((op, tokens)) = self.report_unsupported_boolean_operator() else {
                        break;
                    };
                    (op, grammar::binary_precedence(op), tokens)
                } else if let Some((op, prec, tokens)) = self.current_binary_op() {
                    (op, prec, tokens)
                } else if let Some((op, tokens)) = self.report_unsupported_boolean_operator() {
                    (op, grammar::binary_precedence(op), tokens)
                } else {
                    break;
                };
                if prec < min_prec {
                    break;
                }
                for _ in 0..tokens {
                    self.bump();
                }
                let right_min_prec = grammar::binary_right_operand_precedence(op);
                self.skip_newlines();
                let right = self.parse_precedence_arena_only(right_min_prec, arena)?;
                let span = self.span(left.span.start(), right.span.end());
                if grouping::is_comparison(op) {
                    for operand in [left, right] {
                        let inner_span = arena.expr_span(operand.id);
                        let grouped = operand.span.start() < inner_span.start()
                            && operand.span.end() > inner_span.end();
                        if !grouped
                            && grouping::comparison_family(&arena.expr_kind(operand.id))
                                .is_some_and(|inner_ordering| {
                                    inner_ordering != grouping::is_ordering(op)
                                })
                        {
                            self.diagnostics.push(Diagnostic::error("group ordering comparisons explicitly when mixing equality, membership, or pattern tests")
                                .with_code(DiagnosticCode::ParseMixedComparison)
                                .with_label(Label::primary(span, "add parentheses around the intended comparison")));
                        }
                    }
                }
                let mut id = arena.push_binary_expr(op, left.id, right.id, span);
                if grouping::is_ordering(op) {
                    let mut pairs = vec![id];
                    let mut previous = right;
                    loop {
                        if self.current_binary_op().is_none()
                            && self.continuation_binary_op().is_some()
                        {
                            self.skip_line_breaks();
                        }
                        let Some((next_op, next_prec, next_tokens)) = self.current_binary_op()
                        else {
                            break;
                        };
                        if next_prec != prec || !grouping::is_ordering(next_op) {
                            break;
                        }
                        for _ in 0..next_tokens {
                            self.bump();
                        }
                        self.skip_newlines();
                        let next = self.parse_precedence_arena_only(prec + 1, arena)?;
                        let pair_span = self.span(previous.span.start(), next.span.end());
                        pairs.push(arena.push_binary_expr(
                            next_op,
                            previous.id,
                            next.id,
                            pair_span,
                        ));
                        previous = next;
                    }
                    if pairs.len() > 1 {
                        let chain = self.span(left.span.start(), previous.span.end());
                        self.report_comparison_chain(arena, &pairs, chain);
                        id = pairs[1..].iter().fold(pairs[0], |joined, pair| {
                            arena.push_binary_expr(BinaryOp::And, joined, *pair, chain)
                        });
                    }
                }
                left = ArenaOnlyExpr {
                    id,
                    span: self.span(span.start(), self.previous_end()),
                    bare_ident: None,
                };
            }
        }
        if let Some(pending) = pending_pipeline.take() {
            left.id = pending.seal(arena, left.span);
        }
        Some(left)
    }

    fn parse_prefix_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        let start = self.current_start();
        if self.consume(TokenKindMatch::Bang).is_some() {
            let expr = self.parse_precedence_arena_only(grammar::PREFIX_OPERAND, arena)?;
            let span = self.span(start, expr.span.end());
            let id = arena.push_unary_expr(UnaryOp::Not, expr.id, span);
            return Some(ArenaOnlyExpr {
                id,
                span,
                bare_ident: None,
            });
        }
        if self.at_keyword(Keyword::Not) {
            return self.parse_not_prefix_arena_only(arena);
        }
        if self.consume(TokenKindMatch::Minus).is_some() {
            let expr = self.parse_precedence_arena_only(grammar::PREFIX_OPERAND, arena)?;
            let span = self.span(start, expr.span.end());
            let id = arena.push_unary_expr(UnaryOp::Neg, expr.id, span);
            return Some(ArenaOnlyExpr {
                id,
                span,
                bare_ident: None,
            });
        }
        self.parse_primary_arena_only(arena)
    }

    fn parse_not_prefix_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        let start = self.current_start();
        let keyword = self.bump();
        let comparison = grammar::binary_precedence(BinaryOp::And) + 1;
        let expr = self.parse_precedence_arena_only(comparison, arena)?;
        let span = self.span(start, expr.span.end());
        let operand = self.source[expr.span.range()].trim();
        let grouped = expr.span.start() < arena.expr_span(expr.id).start();
        let loose = matches!(
            arena.expr_kind(expr.id),
            ArenaExprKind::Binary { .. }
                | ArenaExprKind::PatternTest { .. }
                | ArenaExprKind::Convert { .. }
        );
        let negated = if loose && !grouped {
            format!("!({operand})")
        } else {
            format!("!{operand}")
        };
        let mut diagnostic = Diagnostic::error(format!(
            "`not` is not a prefix operator; negate with `{negated}`"
        ))
        .with_code(DiagnosticCode::ParseNotPrefix)
        .with_label(Label::primary(
            keyword,
            "XSH negates with `!`; `not` only appears in `not in`",
        ));
        let help = format!("write `{negated}`");
        let gap = self.span(keyword.end(), expr.span.start());
        diagnostic = if self.source[gap.range()].trim().is_empty() {
            diagnostic.with_edit(self.source, FixHint::replacement(span, help, negated).exact())
        } else {
            diagnostic.with_fix_hint(FixHint::new(help))
        };
        self.diagnostics.push(diagnostic);
        let id = arena.push_unary_expr(UnaryOp::Not, expr.id, span);
        Some(ArenaOnlyExpr {
            id,
            span,
            bare_ident: None,
        })
    }

    fn brace_starts_parameter_block(&self) -> bool {
        let mut offset = 1;
        while matches!(
            self.peek_tag(offset),
            Some(TokenTag::Newline | TokenTag::Comment)
        ) {
            offset += 1;
        }
        self.peek_tag(offset) == Some(TokenTag::Pipe)
    }

    pub(super) fn within_scope_suffix_lookahead(&self) -> Option<bool> {
        grammar::within_scope_suffix_lookahead(|offset| self.grammar_token(offset))
    }

    pub(super) fn context_scope_suffix_lookahead(&self) -> Option<bool> {
        grammar::context_scope_suffix_lookahead(|offset| self.grammar_token(offset))
    }

    /// `tempdir NAME {` or `tempdir NAME at` on one line. Neither word is
    /// reserved: `tempdir` starts a scope only before a binder name and then
    /// a block or the word `at`. Nothing else puts three names in a row at
    /// the start of a statement or of an expression, so the path after `at`
    /// is an ordinary head expression, as the source of a `for` is.
    pub(super) fn lookahead_is_tempdir_scope(&self) -> bool {
        self.current_tag() == TokenTag::Ident
            && self.current_name().is_some_and(|name| name == "tempdir")
            && self.peek_tag(1) == Some(TokenTag::Ident)
            && (self.peek_tag(2) == Some(TokenTag::LBrace) || self.tempdir_scope_has_path())
    }

    /// Whether the third token of a `tempdir NAME ...` head is the word `at`.
    fn tempdir_scope_has_path(&self) -> bool {
        self.peek_tag(2) == Some(TokenTag::Ident)
            && self.peek_name(2).is_some_and(|name| name == "at")
    }

    /// `with NAME = VALUE, ... { ... }` where a value is expected: a resource
    /// scope whose value is its body's tail. In statement position the
    /// statement parser reads the same head, and an `else` after the body
    /// makes that statement the grouping form instead; a value has no such
    /// form, so the scope ends at its body.
    pub(super) fn parse_resource_scope_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        let start = self.current_start();
        self.bump();
        let bindings = self.parse_with_bindings_arena_only(arena)?;
        if bindings.is_empty() {
            self.expect_ident("expected binding name in `with`")?;
        }
        let block = self.parse_block_arena_only(arena)?;
        let span = self.span(start, self.previous_end());
        let bindings = arena.push_with_bindings(&bindings);
        Some(ArenaOnlyExpr {
            id: arena.push_resource_scope_expr(bindings, block, true, span),
            span,
            bare_ident: None,
        })
    }

    pub(super) fn parse_tempdir_scope_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        value_body: bool,
    ) -> Option<ArenaOnlyExpr> {
        let start = self.current_start();
        // The word `at` is read from the `tempdir` word, as the lookahead
        // reads it.
        let has_path = self.tempdir_scope_has_path();
        self.bump();
        let name_start = self.current_start();
        let name = self.expect_ident("expected a directory name after `tempdir`")?;
        let bound = crate::syntax::node::BlockParam {
            name,
            span: self.span(name_start, self.previous_end()),
        };
        let path = if has_path {
            self.bump();
            Some(self.parse_head_expr_arena_only(arena)?.id)
        } else {
            None
        };
        let block = self.parse_block_with_params_arena_only(arena, Some(bound))?;
        let span = self.span(start, self.previous_end());
        Some(ArenaOnlyExpr {
            id: arena.push_tempdir_scope_expr(path, block, value_body, span),
            span,
            bare_ident: None,
        })
    }

    /// `collect {` on one line. `collect` is contextual: the name directly
    /// before a `{` always begins the expression, wherever an expression may
    /// start, so a value named `collect` that a block follows is written
    /// `(collect)`. A `|> collect()` stage and a `.collect()` call are not
    /// read here.
    pub(super) fn lookahead_is_collect(&self) -> bool {
        grammar::name_starts_collect(|offset| self.grammar_token(offset))
    }

    pub(super) fn parse_within_scope_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        value_body: bool,
    ) -> Option<ArenaOnlyExpr> {
        let start = self.current_start();
        self.bump();
        let limit = self.parse_duration_operand_arena_only("within", arena)?.expr;
        let block = self.parse_block_arena_only(arena)?;
        let span = self.span(start, self.previous_end());
        Some(ArenaOnlyExpr {
            id: arena.push_context_scope_expr(
                crate::syntax::arena::ContextScopeKind::Within,
                limit,
                block,
                value_body,
                span,
            ),
            span,
            bare_ident: None,
        })
    }

    pub(super) fn parse_context_scope_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        value_body: bool,
    ) -> Option<ArenaOnlyExpr> {
        let start = self.current_start();
        let kind = if self.current_name()? == "cd" {
            crate::syntax::arena::ContextScopeKind::Cwd
        } else {
            crate::syntax::arena::ContextScopeKind::Env
        };
        self.bump();
        self.expect(
            TokenKindMatch::LParen,
            "expected `(` before scoped context input",
        )?;
        let input = self.in_nested_group(|parser| parser.parse_expr_id_arena_only(arena))?;
        self.expect(
            TokenKindMatch::RParen,
            "expected `)` after scoped context input",
        )?;
        self.skip_separators();
        let block = self.parse_block_arena_only(arena)?;
        let span = self.span(start, self.previous_end());
        Some(ArenaOnlyExpr {
            id: arena.push_context_scope_expr(kind, input, block, value_body, span),
            span,
            bare_ident: None,
        })
    }

    /// A primary expression that a keyword begins, as the grammar's primary
    /// keyword table dispatches it.
    fn parse_keyword_primary_arena_only(
        &mut self,
        form: PrimaryForm,
        span: Span,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        match form {
            PrimaryForm::Null => {
                self.bump();
                Some(ArenaOnlyExpr {
                    id: arena.push_null_expr(span),
                    span,
                    bare_ident: None,
                })
            }
            PrimaryForm::True => {
                self.bump();
                Some(ArenaOnlyExpr {
                    id: arena.push_bool_expr(true, span),
                    span,
                    bare_ident: None,
                })
            }
            PrimaryForm::False => {
                self.bump();
                Some(ArenaOnlyExpr {
                    id: arena.push_bool_expr(false, span),
                    span,
                    bare_ident: None,
                })
            }
            PrimaryForm::If => self.parse_if_expr_arena_only(span.start(), arena),
            PrimaryForm::Match => self.parse_match_expr_arena_only(span.start(), arena),
            PrimaryForm::Loop => {
                let start = span.start();
                self.bump();
                let block_id = self.parse_block_arena_only(arena)?;
                let span = self.span(start, self.previous_end());
                Some(ArenaOnlyExpr {
                    id: arena.push_loop_expr(block_id, span),
                    span,
                    bare_ident: None,
                })
            }
            PrimaryForm::Try => {
                self.bump();
                // `try run...` is the run form with its `Result` as the value.
                if self.at_keyword(Keyword::Run) {
                    let (run_id, _run_span) = self.parse_run_form_arena_only(arena)?;
                    if arena.run_form_propagation_written(run_id)
                        || self.at(TokenKindMatch::Question)
                    {
                        self.diagnostic_here(
                            "`try` keeps the run form's failure as a value, and `?` would propagate it; write one of them",
                            DiagnosticCode::ParseExpectedToken,
                        );
                        return None;
                    }
                    arena.set_run_form_captured(run_id);
                    let span = self.span(span.start(), self.previous_end());
                    return Some(ArenaOnlyExpr {
                        id: arena.push_run_expr_id(run_id, span),
                        span,
                        bare_ident: None,
                    });
                }
                if !self.at(TokenKindMatch::LBrace)
                    && !self.at_terminator()
                    && !self.at(TokenKindMatch::Eof)
                {
                    return self.recover_try_expression_arena_only(span, arena);
                }
                let block = self.parse_block_arena_only(arena)?;
                let span = self.span(span.start(), self.previous_end());
                Some(ArenaOnlyExpr {
                    id: arena.push_capture_expr(block, span),
                    span,
                    bare_ident: None,
                })
            }
            PrimaryForm::Retry => self.parse_retry_expr_arena_only(span.start(), arena),
            PrimaryForm::Run => {
                let (run_id, _run_span) = self.parse_run_form_arena_only(arena)?;
                let span = self.span(span.start(), self.previous_end());
                Some(self.run_value_arena_only(run_id, span, arena))
            }
            PrimaryForm::Spawn => self.parse_spawn_expr_arena_only(span.start(), arena),
            PrimaryForm::Wait => self.parse_wait_expr_arena_only(span.start(), arena),
        }
    }

    pub(super) fn parse_primary_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        let span = self.current_span();
        if self.current_tag() == TokenTag::Ident
            && self.context_scope_suffix_lookahead().is_some()
        {
            return self.parse_context_scope_arena_only(arena, true);
        }
        if self.lookahead_is_tempdir_scope() {
            return self.parse_tempdir_scope_arena_only(arena, true);
        }
        if self.at_keyword(Keyword::Within) {
            return self.parse_within_scope_arena_only(arena, true);
        }
        if self.lookahead_is_collect() {
            let start = self.current_start();
            self.bump();
            let block = self.parse_block_arena_only(arena)?;
            let span = self.span(start, self.previous_end());
            return Some(ArenaOnlyExpr {
                id: arena.push_collect_expr(block, span),
                span,
                bare_ident: None,
            });
        }
        if self.current_keyword() == Some(Keyword::With) {
            return self.parse_resource_scope_arena_only(arena);
        }
        if let Some(form) = self.current_keyword().and_then(grammar::primary_form) {
            return self.parse_keyword_primary_arena_only(form, span, arena);
        }
        match (self.current_tag(), self.current_keyword()) {
            (TokenTag::Ident | TokenTag::ProcIdent, _) if self.lookahead_is_ctx_block() => {
                let start = self.current_start();
                self.bump();
                let previous = self.condition_expr;
                self.condition_expr = true;
                let message = self.parse_precedence_arena_only(0, arena);
                self.condition_expr = previous;
                let message = message?;
                let block = self.parse_block_arena_only(arena)?;
                let span = self.span(start, self.previous_end());
                Some(ArenaOnlyExpr {
                    id: arena.push_error_context_expr(message.id, block, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::Ident, _) => {
                let name = self
                    .current_name()
                    .expect("identifier token has name payload");
                let span = self.bump();
                Some(ArenaOnlyExpr {
                    id: arena.push_ident_expr(name, span),
                    span,
                    bare_ident: Some(name),
                })
            }
            (TokenTag::Int, _) => {
                let span = self.bump();
                let value = IntLiteral::from_text(self.span_text(span));
                Some(ArenaOnlyExpr {
                    id: arena.push_int_expr(&value, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::Float, _) => {
                let span = self.bump();
                let value = FloatLiteral::from_text(self.span_text(span));
                Some(ArenaOnlyExpr {
                    id: arena.push_float_expr(&value, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::Duration, _) => {
                let span = self.bump();
                let value = DurationLiteral::from_text(self.span_text(span));
                Some(ArenaOnlyExpr {
                    id: arena.push_duration_expr(&value, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::String, _) => {
                let flags = self
                    .token_table
                    .string_flags_at(self.index)
                    .expect("string token has flags payload");
                let span = self.bump();
                if flags.has_interpolation {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "expression string literals do not interpolate; use raw strings for literal `$` or formatted strings for interpolation",
                        )
                        .with_code(DiagnosticCode::ParseExprStringInterpolation)
                        .with_label(Label::primary(
                            span,
                            "interpolation is only valid in command words",
                        ))
                        .with_note(
                            "use `r\"\"\"...\"\"\"` for literal `$` characters, or `f\"\"\"...\"\"\"` for intentional interpolation",
                        ),
                    );
                }
                let value: Arc<str> = self.decoded_quoted_text(span, flags.raw_literal);
                Some(ArenaOnlyExpr {
                    id: arena.push_str_expr(&value, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::Regex, _) => {
                let span = self.bump();
                let pattern = self.decoded_quoted_text(span, true);
                Some(ArenaOnlyExpr {
                    id: arena.push_regex_expr(&pattern, self.span_text(span), span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::PathString, _) => {
                let span = self.bump();
                self.reject_path_string_interpolation(span);
                let value: Arc<str> = self.decoded_quoted_text(span, false);
                Some(ArenaOnlyExpr {
                    id: arena.push_path_str_expr(&value, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::GlobString, _) => {
                let span = self.bump();
                let value: Arc<str> = self.decoded_quoted_text(span, false);
                Some(ArenaOnlyExpr {
                    id: arena.push_glob_str_expr(&value, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::EnvString, _) => {
                let span = self.bump();
                let name = self.env_string_name(span);
                Some(ArenaOnlyExpr {
                    id: arena.push_env_string_expr(name, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::FmtString, _) => {
                let flags = self
                    .token_table
                    .string_flags_at(self.index)
                    .expect("formatted string token has flags payload");
                let span = self.bump();
                let parts = self.fmt_string_parts_arena_only(arena, span, flags.raw_literal);
                Some(ArenaOnlyExpr {
                    id: arena.push_fmt_string_expr(parts, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::PathFmtString, _) => {
                let span = self.bump();
                let parts = self.fmt_string_parts_arena_only(arena, span, false);
                Some(ArenaOnlyExpr {
                    id: arena.push_path_fmt_string_expr(parts, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::Bytes, _) => {
                let span = self.bump();
                let raw = self.quoted_content(span);
                let (bytes, diagnostics) =
                    decode_bytes_literal_for(self.source_id, raw, self.string_content_offset(span));
                self.diagnostics.extend(diagnostics);
                Some(ArenaOnlyExpr {
                    id: arena.push_bytes_expr(&bytes, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::Slash, _) => self.parse_removed_bare_path_arena_only(arena),
            (TokenTag::Dot, _) if self.starts_removed_bare_path_literal() => {
                self.parse_removed_bare_path_arena_only(arena)
            }
            (TokenTag::Dot, _) if !self.starts_removed_bare_path_literal() => {
                self.bump();
                let item_id = arena.push_item_expr(span);
                if self.current_member_name().is_some() {
                    let name = self.expect_member_name("expected field name after `.`")?;
                    let span = self.span(span.start(), self.previous_end());
                    Some(ArenaOnlyExpr {
                        id: arena.push_field_expr(item_id, name, span),
                        span,
                        bare_ident: None,
                    })
                } else if self.current_tag() == TokenTag::Dot {
                    self.diagnostic_here("expected field name after `.`", DiagnosticCode::ParseExpectedIdent);
                    None
                } else {
                    Some(ArenaOnlyExpr {
                        id: item_id,
                        span,
                        bare_ident: None,
                    })
                }
            }
            (TokenTag::LastStatus, _) => {
                self.bump();
                self.diagnostics.push(
                    Diagnostic::error("`$?` was removed")
                        .with_code(DiagnosticCode::ParseLastStatus)
                        .with_label(Label::primary(span, "no expression reads the last status"))
                        .with_note(
                            "bind the status that `run.status` returns: `let status = run.status COMMAND`",
                        ),
                );
                None
            }
            (TokenTag::LBracket, _) => self.parse_list_arena_only(arena),
            (TokenTag::LBrace, _) if self.brace_starts_parameter_block() => {
                let block = self.parse_block_arena_only(arena)?;
                let span = self.span(span.start(), self.previous_end());
                if arena.block_parameter_count(block) == 0 {
                    self.diagnostics.push(
                        Diagnostic::error("error fallback block requires an error parameter")
                            .with_code(DiagnosticCode::ParseFallbackBlockParams)
                            .with_label(Label::primary(
                                span,
                                "use one name or `_` between the pipes",
                            )),
                    );
                }
                Some(ArenaOnlyExpr {
                    id: arena.push_value_block_expr(block, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::LBrace, _)
                if self.brace_starts_record_value() || self.brace_starts_set() =>
            {
                self.parse_record_arena_only(arena)
            }
            (TokenTag::LBrace, _) => self
                .parse_braced_value_expr_arena_only("lexical block", arena)
                .map(|(expr, _)| expr),
            // `()` is the Unit value, an empty value block.
            (TokenTag::LParen, _) if self.peek_tag(1) == Some(TokenTag::RParen) => {
                self.bump();
                self.bump();
                let span = self.span(span.start(), self.previous_end());
                let block = arena.push_block_of(&[], span);
                Some(ArenaOnlyExpr {
                    id: arena.push_value_block_expr(block, span),
                    span,
                    bare_ident: None,
                })
            }
            (TokenTag::LParen, _) => {
                self.bump();
                self.skip_newlines();
                // A grouped expression owns its closing delimiter, including run argv.
                self.parenthesized_expr_depth += 1;
                let expr =
                    self.in_nested_group(|parser| parser.parse_precedence_arena_only(0, arena));
                self.parenthesized_expr_depth -= 1;
                let expr = expr?;
                self.skip_newlines();
                self.expect(TokenKindMatch::RParen, "expected `)` after expression");
                let span = self.span(span.start(), self.previous_end());
                arena.record_paren_group(expr.id, span);
                Some(ArenaOnlyExpr {
                    span,
                    bare_ident: None,
                    ..expr
                })
            }
            (TokenTag::DollarIdent, _) => {
                let name = self
                    .current_name()
                    .expect("dollar identifier token has name payload");
                let assigned = self.lookahead_is_assignment();
                let span = self.bump();
                let mut diagnostic = Diagnostic::error(
                    "`$name` is command-word syntax; in expression context, use `name` directly",
                )
                .with_code(DiagnosticCode::ParseDollarName)
                .with_label(Label::primary(
                    span,
                    format!("use `{name}` here, not `${name}`"),
                ));
                if Keyword::from_ident(name.as_str().as_str()).is_none() {
                    diagnostic = diagnostic.with_edit(
                        self.source,
                        FixHint::replacement(span, format!("write `{name}`"), name.to_string()).exact(),
                    );
                }
                self.diagnostics.push(diagnostic);
                if assigned {
                    return None;
                }
                Some(ArenaOnlyExpr {
                    id: arena.push_ident_expr(name, span),
                    span,
                    bare_ident: Some(name),
                })
            }
            (TokenTag::DollarLBrace, _) => {
                self.bump();
                self.diagnostics.push(
                    Diagnostic::error(
                        "`${...}` is command-word syntax; in expression context, use the expression directly",
                    )
                    .with_code(DiagnosticCode::ParseExpectedExpression)
                    .with_label(Label::primary(
                        span,
                        "remove `$` and braces in expression context",
                    )),
                );
                None
            }
            _ => {
                self.diagnostic_here(
                    "expected expression",
                    DiagnosticCode::ParseExpectedExpression,
                );
                None
            }
        }
    }

    fn parse_removed_bare_path_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        let start = self.current_start();
        let Some(end) = literal::scan_bare_path_at(self.source, start) else {
            self.diagnostic_here(
                "expected path literal",
                DiagnosticCode::ParseExpectedExpression,
            );
            return None;
        };
        let value: Arc<str> = self.source[start..end].into();
        while !self.at(TokenKindMatch::Eof) && self.current_end() <= end {
            self.bump();
        }
        let span = self.span(start, end);
        self.report_bare_path_literal(span);
        Some(ArenaOnlyExpr {
            id: arena.push_path_str_expr(&value, span),
            span,
            bare_ident: None,
        })
    }

    fn report_bare_path_literal(&mut self, path: Span) {
        let line_start = self.source[..path.start()]
            .rfind('\n')
            .map_or(0, |newline| newline + 1);
        let line_end = self.source[path.end()..]
            .find('\n')
            .map_or(self.source.len(), |newline| path.end() + newline);
        let rewritten = format!(
            "{}p\"{}\"{}",
            &self.source[line_start..path.start()],
            &self.source[path.start()..path.end()],
            &self.source[path.end()..line_end]
        );
        self.diagnostics.push(
            Diagnostic::error("a path literal is written `p\"...\"`")
                .with_code(DiagnosticCode::ParseBarePathLiteral)
                .with_label(Label::primary(path, "write this path as `p\"...\"`"))
                .with_note(format!("write `{}`", rewritten.trim())),
        );
    }

    fn parse_list_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        self.in_nested_group(|parser| parser.parse_list_inner(arena))
    }

    fn parse_list_inner(&mut self, arena: &mut ArenaProgramBuilder<'_>) -> Option<ArenaOnlyExpr> {
        let start = self.current_start();
        self.bump();
        self.skip_comp_layout();
        if self.at(TokenKindMatch::RBracket) || self.at(TokenKindMatch::Eof) {
            let end = self
                .expect(TokenKindMatch::RBracket, "expected `]` after list")
                .map(|span| span.end())
                .unwrap_or_else(|| self.previous_end());
            let span = self.span(start, end);
            return Some(ArenaOnlyExpr {
                id: arena.push_list_expr_range(ArenaRange::default(), span),
                span,
                bare_ident: None,
            });
        }
        let first_start = self.current_start();
        let first_splice = self.consume(TokenKindMatch::At).is_some();
        self.skip_comp_layout();
        let first = self.parse_precedence_arena_only(0, arena)?;
        self.skip_comp_layout();
        if self.at_keyword(Keyword::For) && !first_splice {
            return self.parse_list_comp_arena_only(arena, start, first.id);
        }
        arena.begin_list_elements();
        arena.push_list_element_input(ArenaListElementInput {
            value: first.id,
            splice_span: first_splice.then(|| self.span(first_start, first.span.end())),
        });
        let mut parsed = 1usize;
        while self.consume(TokenKindMatch::Comma).is_some() {
            self.skip_comp_layout();
            if self.at(TokenKindMatch::RBracket) || self.at(TokenKindMatch::Eof) {
                break;
            }
            // Keep a single large list from delaying the preparation gate.
            if parsed.is_multiple_of(256)
                && let Some(checkpoint) = self.nested_preparation_checkpoint
            {
                checkpoint();
            }
            let item_start = self.current_start();
            let splice = self.consume(TokenKindMatch::At).is_some();
            self.skip_comp_layout();
            let Some(item) = self.parse_precedence_arena_only(0, arena) else {
                arena.discard_list_elements();
                return None;
            };
            arena.push_list_element_input(ArenaListElementInput {
                value: item.id,
                splice_span: splice.then(|| self.span(item_start, item.span.end())),
            });
            parsed += 1;
            self.skip_comp_layout();
        }
        self.skip_comp_layout();
        let end = self
            .expect(TokenKindMatch::RBracket, "expected `]` after list")
            .map(|span| span.end())
            .unwrap_or_else(|| self.previous_end());
        let items = arena.finish_list_elements();
        let span = self.span(start, end);
        Some(ArenaOnlyExpr {
            id: arena.push_list_elements(items, span),
            span,
            bare_ident: None,
        })
    }

    fn parse_list_comp_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        start: usize,
        expr: ExprId,
    ) -> Option<ArenaOnlyExpr> {
        let qualifiers = self.parse_comp_qualifiers_arena_only(arena)?;
        let end = self
            .expect(
                TokenKindMatch::RBracket,
                "expected `]` after list comprehension",
            )
            .map(|span| span.end())
            .unwrap_or_else(|| self.previous_end());
        let span = self.span(start, end);
        Some(ArenaOnlyExpr {
            id: arena.push_list_comp_expr(expr, qualifiers, span),
            span,
            bare_ident: None,
        })
    }

    fn parse_record_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        self.in_nested_group(|parser| parser.parse_record_inner(arena))
    }

    fn parse_record_inner(&mut self, arena: &mut ArenaProgramBuilder<'_>) -> Option<ArenaOnlyExpr> {
        let start = self.current_start();
        self.bump();
        self.skip_comp_layout();
        let mut entries: Vec<BraceEntry> = Vec::new();
        // Whether an entry so far is written as a field: `name: v`,
        // `[key]: v`, or a spread.
        let mut written_field = false;
        // The start of the first entry, once an entry has been read: a
        // comprehension after it would otherwise replace those entries.
        let mut first_entry: Option<usize> = None;
        while !self.at(TokenKindMatch::RBrace) && !self.at(TokenKindMatch::Eof) {
            // Check only between complete entries on the preparation path.
            if !entries.is_empty()
                && entries.len().is_multiple_of(256)
                && let Some(checkpoint) = self.nested_preparation_checkpoint
            {
                checkpoint();
            }
            let field_start = self.current_start();
            let leading_entries = first_entry.map(|first| {
                let written = self.source[first..field_start]
                    .trim_end()
                    .trim_end_matches(',')
                    .trim_end();
                self.span(first, first + written.len())
            });
            first_entry.get_or_insert(field_start);
            if self.at(TokenKindMatch::Dot)
                && self.peek_tag(1) == Some(TokenTag::Dot)
                && self.peek_tag(2) == Some(TokenTag::Dot)
            {
                self.bump();
                self.bump();
                self.bump();
                let expr = self.parse_precedence_arena_only(0, arena)?;
                written_field = true;
                entries.push(BraceEntry::Field(ArenaRecordFieldInput::Spread {
                    expr: expr.id,
                    span: self.span(field_start, expr.span.end()),
                }));
                self.skip_comp_layout();
                if self.consume(TokenKindMatch::Comma).is_none() {
                    break;
                }
                self.skip_comp_layout();
                continue;
            }
            if self.consume(TokenKindMatch::LBracket).is_some() {
                self.skip_comp_layout();
                let key = self.parse_precedence_arena_only(0, arena)?;
                self.skip_comp_layout();
                self.expect(
                    TokenKindMatch::RBracket,
                    "expected `]` after computed map key",
                );
                self.expect(TokenKindMatch::Colon, "expected `:` after computed map key");
                let value = self.parse_precedence_arena_only(0, arena)?;
                self.skip_comp_layout();
                if self.at_keyword(Keyword::For) {
                    self.report_map_comprehension_entries(leading_entries);
                    return self.parse_map_comp_tail_arena_only(arena, start, key.id, value.id);
                }
                written_field = true;
                entries.push(BraceEntry::Field(ArenaRecordFieldInput::Computed {
                    key: key.id,
                    value: value.id,
                    span: self.span(field_start, value.span.end()),
                }));
                self.skip_comp_layout();
                if self.consume(TokenKindMatch::Comma).is_none() {
                    break;
                }
                self.skip_comp_layout();
                continue;
            }
            if self.brace_entry_is_element(written_field) {
                let element = self.parse_precedence_arena_only(0, arena)?;
                self.skip_comp_layout();
                if self.consume(TokenKindMatch::Colon).is_some() {
                    self.report_unbracketed_map_key(element.span);
                    let value = self.parse_precedence_arena_only(0, arena)?;
                    self.skip_comp_layout();
                    if self.at_keyword(Keyword::For) {
                        self.report_map_comprehension_entries(leading_entries);
                        return self.parse_map_comp_tail_arena_only(arena, start, element.id, value.id);
                    }
                    written_field = true;
                    entries.push(BraceEntry::Field(ArenaRecordFieldInput::Computed {
                        key: element.id,
                        value: value.id,
                        span: self.span(field_start, value.span.end()),
                    }));
                    if self.consume(TokenKindMatch::Comma).is_none() {
                        break;
                    }
                    self.skip_comp_layout();
                    continue;
                }
                if entries.is_empty() && self.at_keyword(Keyword::For) {
                    return self.parse_set_comp_tail_arena_only(arena, start, element.id, element.span);
                }
                entries.push(BraceEntry::Element {
                    value: element.id,
                    span: element.span,
                });
                if self.consume(TokenKindMatch::Comma).is_none() {
                    break;
                }
                self.skip_comp_layout();
                continue;
            }
            let label_tag = self.current_tag();
            let label_span = self.current_span();
            let name = if label_tag == TokenTag::String {
                let flags = self
                    .token_table
                    .string_flags_at(self.index)
                    .expect("record string key has flags payload");
                let name = Name::intern(self.decoded_quoted_text(label_span, flags.raw_literal));
                self.bump();
                name
            } else {
                self.expect_label_name("expected record field label")?
            };
            let mut key_id =
                arena.push_ident_expr(name, self.span(field_start, self.previous_end()));
            let mut dotted_key = false;
            let mut path = vec![name];
            while self.consume(TokenKindMatch::Dot).is_some() {
                dotted_key = true;
                let Some(field_name) = self.expect_label_name("expected field name") else {
                    break;
                };
                let end = self.previous_end();
                path.push(field_name);
                key_id = arena.push_field_expr(key_id, field_name, self.span(field_start, end));
            }
            if self.consume(TokenKindMatch::Colon).is_some() {
                let value = self.parse_precedence_arena_only(0, arena)?;
                self.skip_comp_layout();
                if self.at_keyword(Keyword::For) {
                    self.report_map_comprehension_entries(leading_entries);
                    return self.parse_map_comp_tail_arena_only(arena, start, key_id, value.id);
                }
                if dotted_key {
                    written_field = true;
                    entries.push(BraceEntry::Field(ArenaRecordFieldInput::Path {
                        path,
                        value: value.id,
                        span: self.span(field_start, value.span.end()),
                    }));
                } else {
                    written_field = true;
                    let field = self.span(field_start, value.span.end());
                    if label_tag == TokenTag::String && literal::is_label_text(&name.as_str()) {
                        self.report_quoted_field_label(label_span, name, field);
                    }
                    entries.push(BraceEntry::Field(ArenaRecordFieldInput::Named {
                        name,
                        value: value.id,
                        span: field,
                    }));
                }
            } else {
                if dotted_key {
                    self.diagnostic_here(
                        "dotted update paths require `:` and a replacement value",
                        DiagnosticCode::ParseExpectedRecordUpdateValue,
                    );
                    break;
                }
                if !self.require_label_binding_name(label_tag, label_span) {
                    return None;
                }
                entries.push(BraceEntry::Shorthand {
                    name,
                    value: key_id,
                    span: self.span(field_start, self.previous_end()),
                });
            }
            self.skip_comp_layout();
            if self.consume(TokenKindMatch::Comma).is_none() {
                break;
            }
            self.skip_comp_layout();
        }
        self.skip_comp_layout();
        let end = self
            .expect(TokenKindMatch::RBrace, "expected `}` after record")
            .map(|span| span.end())
            .unwrap_or_else(|| self.previous_end());
        let span = self.span(start, end);
        let first_element = entries.iter().find_map(|entry| match entry {
            BraceEntry::Element { span, .. } => Some(*span),
            _ => None,
        });
        let Some(first_element) = first_element else {
            arena.begin_record_fields();
            for entry in entries {
                arena.push_record_field_input(match entry {
                    BraceEntry::Field(field) => field,
                    BraceEntry::Shorthand { name, span, .. } => {
                        ArenaRecordFieldInput::Shorthand { name, span }
                    }
                    BraceEntry::Element { .. } => unreachable!("no entry is an element"),
                });
            }
            let fields = arena.finish_record_fields();
            return Some(ArenaOnlyExpr {
                id: arena.push_record_expr(fields, span),
                span,
                bare_ident: None,
            });
        };
        self.report_set_literal(span, first_element);
        arena.begin_list_elements();
        for entry in entries {
            match entry {
                BraceEntry::Shorthand { value, .. } | BraceEntry::Element { value, .. } => {
                    arena.push_list_element_input(ArenaListElementInput {
                        value,
                        splice_span: None,
                    });
                }
                BraceEntry::Field(_) => {}
            }
        }
        let items = arena.finish_list_elements();
        Some(ArenaOnlyExpr {
            id: arena.push_list_elements(items, span),
            span,
            bare_ident: None,
        })
    }

    /// A set literal or comprehension is read as the list it would build, so
    /// the rest of the file still parses, and reported with the `set.from`
    /// call that replaces it.
    fn report_set_literal(&mut self, braces: Span, first_element: Span) {
        let inner = self
            .span_text(braces)
            .strip_prefix('{')
            .and_then(|text| text.strip_suffix('}'))
            .unwrap_or_default()
            .trim();
        self.diagnostics.push(
            Diagnostic::error("a set is built with `set.from` over a list")
                .with_code(DiagnosticCode::ParseSetLiteral)
                .with_label(Label::primary(braces, "braces hold fields, never set elements"))
                .with_label(Label::secondary(first_element, "this entry is a value, not a field"))
                .with_note(format!("write `set.from([{inner}])`")),
        );
    }

    /// An entry `EXPR: value` is read as the map entry it means, and reported
    /// with the brackets that a computed key needs.
    fn report_unbracketed_map_key(&mut self, key: Span) {
        let rewritten = format!("[{}]:", self.span_text(key));
        self.diagnostics.push(
            Diagnostic::error("a computed map key needs brackets")
                .with_code(DiagnosticCode::ParseExpectedToken)
                .with_label(Label::primary(key, "this key is an expression, not a field name"))
                .with_note(format!("write `{rewritten}`")),
        );
    }

    /// Whether the entry at the cursor of a brace literal is a set element:
    /// an expression rather than a field (`name: v`, `"key": v`,
    /// `a.b: v`) or a bare name. After a written field, an entry that starts
    /// with a name is still read as a field so that its own error is
    /// reported.
    ///
    /// The `:` after a label decides first, whatever the label's spelling:
    /// `null: v`, `true: v`, and `if: v` are fields, although each word
    /// also begins an expression. Only without the `:` are `true`, `false`,
    /// and `null` the literals they spell, which no field can pun.
    fn brace_entry_is_element(&self, written_field: bool) -> bool {
        let label = self.peek_label_name(0).is_some();
        if !label && self.current_tag() != TokenTag::String {
            return true;
        }
        let mut offset = 1;
        while self.peek_tag(offset) == Some(TokenTag::Dot)
            && self.peek_label_name(offset + 1).is_some()
        {
            offset += 2;
        }
        if self.peek_tag_skip_newlines(offset) == Some(TokenTag::Colon) {
            return false;
        }
        let literal_word = matches!(
            self.peek_keyword(0),
            Some(Keyword::True | Keyword::False | Keyword::Null)
        );
        if literal_word {
            return true;
        }
        match self.peek_tag_skip_newlines(offset) {
            Some(TokenTag::Comma | TokenTag::RBrace) if label && offset == 1 => false,
            _ => !(label && written_field),
        }
    }

    fn parse_set_comp_tail_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        start: usize,
        expr: ExprId,
        expr_span: Span,
    ) -> Option<ArenaOnlyExpr> {
        let qualifiers = self.parse_comp_qualifiers_arena_only(arena)?;
        let end = self
            .expect(
                TokenKindMatch::RBrace,
                "expected `}` after set comprehension",
            )
            .map(|span| span.end())
            .unwrap_or_else(|| self.previous_end());
        let span = self.span(start, end);
        self.report_set_literal(span, expr_span);
        Some(ArenaOnlyExpr {
            id: arena.push_list_comp_expr(expr, qualifiers, span),
            span,
            bare_ident: None,
        })
    }

    /// A map comprehension is the only entry of its braces. Entries before
    /// it are an error rather than silently dropped; the comprehension still
    /// parses so later diagnostics stay accurate.
    fn report_map_comprehension_entries(&mut self, leading_entries: Option<Span>) {
        let Some(leading_entries) = leading_entries else {
            return;
        };
        self.diagnostics.push(
            Diagnostic::error("a map comprehension must be the only entry in its braces")
                .with_code(DiagnosticCode::ParseMapComprehensionEntries)
                .with_label(Label::primary(leading_entries, "these entries come before the comprehension"))
                .with_label(Label::secondary(self.current_span(), "its `for` clause"))
                .with_note("build the comprehension on its own and add the other entries with `.set(key, value)`"),
        );
    }

    fn report_quoted_field_label(&mut self, label: Span, name: Name, field: Span) {
        let written = self.span_text(field);
        let rewritten = if written.contains('\n') {
            format!("{name}:")
        } else {
            let value = written
                .split_once(':')
                .map_or("", |(_, value)| value)
                .trim_start();
            format!("{name}: {value}")
        };
        let bare = name.to_string();
        self.diagnostics.push(
            Diagnostic::error("a field label that is an identifier is written without quotes")
                .with_code(DiagnosticCode::ParseQuotedFieldLabel)
                .with_label(Label::primary(label, "write the label bare"))
                .with_note(format!("write `{rewritten}`"))
                .with_note(format!(
                    "the rule: a label that is an identifier is written bare and still names the key \"{bare}\"; quotes are only for labels that are not identifiers, such as `\"a-b\": 1`"
                ))
                .with_edit(self.source, FixHint::replacement(label, "write the label bare", bare).exact()),
        );
    }

    fn parse_map_comp_tail_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        start: usize,
        key: ExprId,
        value: ExprId,
    ) -> Option<ArenaOnlyExpr> {
        let qualifiers = self.parse_comp_qualifiers_arena_only(arena)?;
        let end = self
            .expect(
                TokenKindMatch::RBrace,
                "expected `}` after map comprehension",
            )
            .map(|span| span.end())
            .unwrap_or_else(|| self.previous_end());
        let span = self.span(start, end);
        Some(ArenaOnlyExpr {
            id: arena.push_map_comp_expr(key, value, qualifiers, span),
            span,
            bare_ident: None,
        })
    }

    fn skip_call_argument_trivia(&mut self) {
        while matches!(self.current_tag(), TokenTag::Newline | TokenTag::Comment) {
            self.bump();
        }
    }

    fn skip_comp_layout(&mut self) {
        while matches!(self.current_tag(), TokenTag::Newline | TokenTag::Comment) {
            self.bump();
        }
    }

    fn parse_comp_qualifiers_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaRange> {
        let mut qualifiers = Vec::new();
        loop {
            self.skip_comp_layout();
            let start = self.current_start();
            if self.consume_keyword(Keyword::For).is_some() {
                let target = self.parse_binding_target_arena_only(
                    "expected binding target in comprehension",
                    arena,
                )?;
                self.expect_keyword(Keyword::In, "expected `in` in comprehension");
                let iter = self.parse_expr_id_arena_only(arena)?;
                qualifiers.push(ArenaCompQualifier::For {
                    target,
                    iter,
                    span: self.span(start, self.previous_end()),
                });
            } else if self.consume_keyword(Keyword::If).is_some() {
                let condition = self.parse_expr_id_arena_only(arena)?;
                qualifiers.push(ArenaCompQualifier::If {
                    condition,
                    span: self.span(start, self.previous_end()),
                });
            } else {
                break;
            }
        }
        Some(arena.push_comp_qualifiers(qualifiers))
    }

    fn parse_schema_intrinsic(&mut self, arena: &mut ArenaProgramBuilder<'_>, callee: ArenaOnlyExpr) -> Option<Option<ExprId>> {
        let ArenaExprKind::Field { base, name } = arena.expr_kind(callee.id) else { return Some(None) };
        let ArenaExprKind::Ident(module) = arena.expr_kind(base) else { return Some(None) };
        if module == "codec" && let Some(kind) = xsh_registry::signature::CodecSchemaIntrinsic::parse(&name.as_str()) {
            let (format, input, schema) = self.parse_codec_schema_args(arena, kind)?;
            let span = self.span(callee.span.start(), self.previous_end());
            return Some(Some(arena.push_codec_schema_expr(kind, format, input, schema, span)));
        }
        if module == "json" && name == "schema" {
            let schema = self.in_nested_group(|parser| {
                parser.skip_call_argument_trivia();
                let schema = parser.parse_type_expr(arena)?;
                parser.skip_call_argument_trivia();
                parser.expect(TokenKindMatch::RParen, "expected `)` after the schema type");
                Some(schema)
            })?;
            let span = self.span(callee.span.start(), self.previous_end());
            return Some(Some(arena.push_json_schema_expr(schema, span)));
        }
        Some(None)
    }

    fn parse_codec_schema_args(&mut self, arena: &mut ArenaProgramBuilder<'_>, kind: xsh_registry::signature::CodecSchemaIntrinsic) -> Option<(ExprId, ExprId, crate::syntax::arena::TypeExprId)> {
        self.in_nested_group(|parser| {
            let mut values = [None, None];
            for ordinal in 0..2 {
                parser.skip_call_argument_trivia();
                let span = parser.current_span();
                if parser.at(TokenKindMatch::At) || parser.at(TokenKindMatch::Dot) {
                    parser.diagnostics.push(Diagnostic::error("typed codec schema calls do not accept argument spreads").with_label(Label::primary(span, "supply format, input, and an explicit schema"))); return None;
                }
                let slot = if parser.current_label_name().is_some() && parser.peek_tag(1) == Some(TokenTag::Colon) {
                    let name = parser.current_label_name()?;
                    parser.bump(); parser.bump();
                    if name == "format" { 0 } else if name.as_str().as_str() == kind.input_name() { 1 } else {
                        parser.diagnostics.push(Diagnostic::error("unknown typed codec value argument").with_label(Label::primary(span, "expected format or input argument"))); return None;
                    }
                } else { ordinal };
                if slot != ordinal { parser.diagnostics.push(Diagnostic::error("typed codec schema calls require value operands in declared order").with_label(Label::primary(span, "supply format before input, then the schema"))); return None; }
                if values[slot].is_some() { parser.diagnostics.push(Diagnostic::error("duplicate typed codec value argument").with_label(Label::primary(span, "argument already supplied"))); return None; }
                parser.skip_call_argument_trivia();
                values[slot] = Some(parser.parse_precedence_arena_only(0, arena)?.id);
                parser.expect(TokenKindMatch::Comma, "expected `,` before the next codec operand");
            }
            parser.skip_call_argument_trivia();
            let schema = parser.parse_type_expr(arena)?;
            parser.skip_call_argument_trivia();
            parser.expect(TokenKindMatch::RParen, "expected `)` after codec schema");
            Some((values[0]?, values[1]?, schema))
        })
    }

    pub(super) fn parse_call_args_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> crate::syntax::arena::ArenaRange {
        self.in_nested_group(|parser| parser.parse_call_args_inner(arena))
    }

    fn parse_call_args_inner(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> crate::syntax::arena::ArenaRange {
        arena.begin_call_args();
        self.skip_call_argument_trivia();
        let mut parsed = 0usize;
        while !self.at(TokenKindMatch::RParen) && !self.at(TokenKindMatch::Eof) {
            if parsed != 0
                && parsed.is_multiple_of(256)
                && let Some(checkpoint) = self.nested_preparation_checkpoint
            {
                checkpoint();
            }
            if self.at(TokenKindMatch::Dot)
                && self.peek_tag(1) == Some(TokenTag::Dot)
                && self.peek_tag(2) == Some(TokenTag::Dot)
            {
                let start = self.current_start();
                self.bump();
                self.bump();
                self.bump();
                self.skip_call_argument_trivia();
                let Some(value) = self.parse_precedence_arena_only(0, arena) else {
                    break;
                };
                arena.push_call_arg_input(ArenaCallArgInput::NamedSpread {
                    value: value.id,
                    span: self.span(start, value.span.end()),
                });
            } else if self.consume(TokenKindMatch::At).is_some() {
                let start = self.previous_end().saturating_sub(1);
                let Some(value) = self.parse_precedence_arena_only(0, arena) else {
                    break;
                };
                arena.push_call_arg_input(ArenaCallArgInput::Splice {
                    value: value.id,
                    span: self.span(start, value.span.end()),
                });
            } else {
                let named = self.current_label_name().is_some()
                    && self.peek_tag(1) == Some(TokenTag::Colon);
                if named {
                    let start = self.current_start();
                    let name_span = self.current_span();
                    let label_tag = self.current_tag();
                    let name = self.expect_label_name("expected named argument").unwrap();
                    self.bump();
                    let colon_end = self.previous_end();
                    self.skip_call_argument_trivia();
                    let (value, end) =
                        if self.at(TokenKindMatch::Comma) || self.at(TokenKindMatch::RParen) {
                            if !self.require_label_binding_name(label_tag, name_span) {
                                break;
                            }
                            // The implied value is an ordinary lexical identifier; its
                            // span stays on the written name for resolution diagnostics.
                            (arena.push_ident_expr(name, name_span), colon_end)
                        } else {
                            let Some(value) = self.parse_precedence_arena_only(0, arena) else {
                                break;
                            };
                            (value.id, self.previous_end())
                        };
                    arena.push_call_arg_input(ArenaCallArgInput::Named {
                        name,
                        value,
                        span: self.span(start, end),
                    });
                } else if let Some(expr) = self.parse_precedence_arena_only(0, arena) {
                    arena.push_call_arg_input(ArenaCallArgInput::Positional(expr.id));
                } else {
                    break;
                }
            }
            parsed += 1;
            self.skip_call_argument_trivia();
            if self.consume(TokenKindMatch::Comma).is_none() {
                break;
            }
            self.skip_call_argument_trivia();
        }
        arena.finish_call_args()
    }

    fn parse_pipe_stage_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<(ArenaPipeStageKind, Span)> {
        if self.pipe_stage_is_value_expr() {
            let start = self.current_start();
            let expr_id =
                self.with_pipe_boundary(|parser| parser.parse_expr_id_arena_only(arena))?;
            let span = self.span(start, self.previous_end());
            if let Err(hole_span) = arena.value_pipeline_hole(expr_id) {
                self.diagnostics.push(Diagnostic::new(super::Severity::Error, "a value pipeline call requires exactly one whole argument placeholder")
                    .with_code(DiagnosticCode::ParsePipelineHole)
                    .with_label(Label::primary(hole_span, "place `_` as one positional argument or named argument value of the immediate call")));
            }
            return Some((ArenaPipeStageKind::Expr(expr_id), span));
        }
        let start = self.current_start();
        let stage = self.parse_stream_stage_arena_only(arena)?;
        let span = self.span(start, self.previous_end());
        Some((ArenaPipeStageKind::Stream(stage), span))
    }

    fn parse_stream_stage_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaStreamStage> {
        let start = self.current_start();
        let name = self.expect_stage_name()?;
        let member = if grammar::is_stream_stage_namespace(&name.as_str())
            && self.consume(TokenKindMatch::Dot).is_some()
        {
            Some(self.expect_member_name("expected stream stage method")?)
        } else {
            None
        };
        let stage = grammar::stream_stage_named(
            &name.as_str(),
            member.map(|member| member.as_str()).as_deref(),
        )
        .unwrap_or_else(|| {
            self.diagnostic_previous(
                "unknown stream stage",
                DiagnosticCode::ParseUnknownStreamStage,
            );
            grammar::stream_stage(StreamStageKind::Map)
        });
        let kind = stage.kind;
        let mut args = self.parse_legacy_stream_stage_flags_arena_only(arena)?;
        let mut empty_call = false;
        if self.consume(TokenKindMatch::LParen).is_some() {
            args = self.parse_call_args_arena_only(arena);
            self.expect(TokenKindMatch::RParen, "expected `)` after stage arguments");
            empty_call = args.is_empty();
        }
        let body_follows = self.condition_expr && empty_call && self.at(TokenKindMatch::LBrace);
        let block = if self.at(TokenKindMatch::LBrace) && stage.block && !body_follows {
            Some(self.parse_block_arena_only(arena)?)
        } else if stage.inline && !body_follows && !self.at_pipe_stage_end() {
            Some(self.parse_inline_stream_block_arena_only(arena)?)
        } else {
            None
        };
        let end = self.previous_end();
        let span = self.span(start, end);
        let settled = kind == StreamStageKind::ParMap && arena.has_true_argument(args, "settle");
        let block = match block {
            Some(body) if settled => Some(arena.settle_stream_block(body, span)),
            block => block,
        };
        Some(arena.build_stream_stage(kind, block, args, span))
    }

    fn parse_inline_stream_block_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<BlockId> {
        let start = self.current_start();
        let expr_id = self.with_pipe_boundary(|parser| parser.parse_expr_id_arena_only(arena))?;
        let span = self.span(start, self.previous_end());
        arena.begin_block();
        arena.push_expr_statement(expr_id, span);
        Some(arena.finish_block(&[], span))
    }

    fn parse_legacy_stream_stage_flags_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaRange> {
        arena.begin_call_args();
        let migration_start = self.current_start();
        let mut named_arguments = Vec::new();
        let mut migration_end = migration_start;
        while self.at(TokenKindMatch::Minus)
            && self.peek_tag(1) == Some(TokenTag::Minus)
            && self.peek_start(1) == Some(self.current_end())
        {
            let start = self.current_start();
            self.bump();
            self.bump();
            let Some(name) = self.expect_stream_option_name() else {
                break;
            };
            let mut value_text = "true".to_string();
            let value = if self.consume(TokenKindMatch::Equals).is_some() {
                if self.consume(TokenKindMatch::DollarLBrace).is_some() {
                    let value_start = self.current_start();
                    let Some(value) =
                        self.in_nested_group(|parser| parser.parse_expr_id_arena_only(arena))
                    else {
                        let _ = arena.finish_call_args();
                        return None;
                    };
                    value_text = self.source[value_start..self.previous_end()].to_string();
                    self.expect(
                        TokenKindMatch::RBrace,
                        "expected `}` after option interpolation",
                    );
                    Some(value)
                } else {
                    let value_start = self.current_start();
                    let Some(value) = self.parse_legacy_stream_option_expr_arena_only(arena) else {
                        let _ = arena.finish_call_args();
                        return None;
                    };
                    value_text = self.source[value_start..self.previous_end()].to_string();
                    Some(value)
                }
            } else {
                None
            };
            let end = self.previous_end();
            let value = value.unwrap_or_else(|| arena.push_bool_expr(true, self.span(start, end)));
            arena.push_call_arg_input(ArenaCallArgInput::Named {
                name: Name::intern(name.as_str().replace('-', "_").as_str()),
                value,
                span: self.span(start, end),
            });
            named_arguments.push(format!("{}: {value_text}", name.as_str().replace('-', "_")));
            migration_end = end;
        }
        if !named_arguments.is_empty() {
            let span = self.span(migration_start, migration_end);
            let mut diagnostic =
                Diagnostic::error("structured stream options use ordinary named arguments")
                    .with_code(DiagnosticCode::ParseStreamOptionMigration)
                    .with_label(Label::primary(
                        span,
                        "replace stage flags with named arguments",
                    ));
            if !self.source[span.range()].contains('#') && !self.at(TokenKindMatch::LParen) {
                diagnostic = diagnostic.with_fix_hint(FixHint::replacement(
                    span,
                    "use named stage arguments",
                    format!("({})", named_arguments.join(", ")),
                ));
            }
            self.diagnostics.push(diagnostic);
        }
        Some(arena.finish_call_args())
    }

    // Only migration recovery reads expressions outside an ordinary argument list.
    fn parse_legacy_stream_option_expr_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ExprId> {
        let mut left = self.parse_prefix_arena_only(arena)?;
        loop {
            left = if self.consume(TokenKindMatch::Question).is_some() {
                let span = self.span(left.span.start(), self.previous_end());
                ArenaOnlyExpr {
                    id: arena.push_try_expr(left.id, span),
                    span,
                    bare_ident: None,
                }
            } else if self.at(TokenKindMatch::Dot) && self.peek_tag(1) != Some(TokenTag::Dot) {
                self.bump();
                let name = self.expect_member_name("expected field name after `.`")?;
                let span = self.span(left.span.start(), self.previous_end());
                ArenaOnlyExpr {
                    id: arena.push_field_expr(left.id, name, span),
                    span,
                    bare_ident: None,
                }
            } else if self.consume(TokenKindMatch::LBracket).is_some() {
                let (start, end) = if self.consume_dot_dot() {
                    let end = if self.at(TokenKindMatch::RBracket) {
                        None
                    } else {
                        Some(self.parse_expr_id_arena_only(arena)?)
                    };
                    (None, end)
                } else {
                    let first = self.parse_expr_id_arena_only(arena)?;
                    if self.consume_dot_dot() {
                        let end = if self.at(TokenKindMatch::RBracket) {
                            None
                        } else {
                            Some(self.parse_expr_id_arena_only(arena)?)
                        };
                        (Some(first), end)
                    } else {
                        self.expect(
                            TokenKindMatch::RBracket,
                            "expected `]` after index expression",
                        );
                        let span = self.span(left.span.start(), self.previous_end());
                        left = ArenaOnlyExpr {
                            id: arena.push_index_expr(left.id, first, span),
                            span,
                            bare_ident: None,
                        };
                        continue;
                    }
                };
                self.expect(
                    TokenKindMatch::RBracket,
                    "expected `]` after index expression",
                );
                let span = self.span(left.span.start(), self.previous_end());
                ArenaOnlyExpr {
                    id: arena.push_slice_expr(left.id, start, end, span),
                    span,
                    bare_ident: None,
                }
            } else if self.consume(TokenKindMatch::LParen).is_some() {
                let args = self.parse_call_args_arena_only(arena);
                self.expect(TokenKindMatch::RParen, "expected `)` after call arguments");
                let span = self.span(left.span.start(), self.previous_end());
                ArenaOnlyExpr {
                    id: arena.push_call_expr(left.id, args, span),
                    span,
                    bare_ident: None,
                }
            } else {
                break;
            };
        }
        Some(left.id)
    }

    pub(super) fn pipe_stage_is_value_expr(&self) -> bool {
        let Some(name) = self.stage_name_at(self.index) else {
            return true;
        };
        if let Some((namespace, member, _)) = self.dotted_stage_name_at(self.index) {
            return grammar::stream_stage_named(&namespace.as_str(), Some(&member.as_str()))
                .is_none();
        }
        grammar::stream_stage_named(&name.as_str(), None).is_none()
    }

    pub(super) fn stage_name_at(&self, index: usize) -> Option<Name> {
        matches!(
            self.token_table.tag_at(index)?,
            TokenTag::Ident | TokenTag::ProcIdent
        )
        .then(|| self.token_table.name_at(index))
        .flatten()
    }

    pub(super) fn dotted_stage_name_at(&self, index: usize) -> Option<(Name, Name, usize)> {
        let namespace = self.stage_name_at(index)?;
        if self.token_table.tag_at(index + 1) != Some(TokenTag::Dot)
            || self.start_at(index + 1)? != self.end_at(index)?
        {
            return None;
        }
        if self.start_at(index + 2)? != self.end_at(index + 1)? {
            return None;
        }
        let member = match self.token_table.tag_at(index + 2)? {
            TokenTag::Ident | TokenTag::ProcIdent => self.token_table.name_at(index + 2)?,
            TokenTag::Keyword => Name::intern(self.token_table.keyword_at(index + 2)?.as_str()),
            _ => return None,
        };
        Some((namespace, member, index + 3))
    }

    pub(super) fn with_pipe_boundary<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Option<T>,
    ) -> Option<T> {
        let previous = self.pipe_is_boundary;
        self.pipe_is_boundary = true;
        let result = f(self);
        self.pipe_is_boundary = previous;
        result
    }

    pub(super) fn with_command_arg_expr<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Option<T>,
    ) -> Option<T> {
        let previous_trailing_try = self.trailing_statement_try;
        let previous_command_arg_expr = self.command_arg_expr;
        self.trailing_statement_try = false;
        self.command_arg_expr = true;
        let result = f(self);
        self.command_arg_expr = previous_command_arg_expr;
        self.trailing_statement_try = previous_trailing_try;
        result
    }

    pub(super) fn expect_stage_name(&mut self) -> Option<Name> {
        if !matches!(self.current_tag(), TokenTag::Ident | TokenTag::ProcIdent) {
            self.diagnostic_here(
                "expected stream stage name",
                DiagnosticCode::ParseExpectedStreamStage,
            );
            return None;
        }
        let name = self
            .current_name()
            .expect("stream stage name token has payload");
        self.bump();
        Some(name)
    }

    pub(super) fn expect_stream_option_name(&mut self) -> Option<Name> {
        if !matches!(self.current_tag(), TokenTag::Ident | TokenTag::ProcIdent) {
            self.diagnostic_here(
                "expected stream stage option name",
                DiagnosticCode::ParseExpectedIdent,
            );
            return None;
        }
        let name = self
            .current_name()
            .expect("stream option name token has payload");
        self.bump();
        Some(name)
    }

    fn parse_retry_expr_arena_only(
        &mut self,
        start: usize,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        self.bump();
        if self.at_keyword(Keyword::Backoff) {
            return self.parse_retry_backoff_arena_only(start, arena);
        }
        self.expect(
            TokenKindMatch::LBracket,
            "expected `[` or `backoff` after `retry`",
        )?;
        self.skip_newlines();
        arena.begin_expr_ids();
        while !self.at(TokenKindMatch::RBracket) && !self.at(TokenKindMatch::Eof) {
            let Some(delay) =
                self.in_nested_group(|parser| parser.parse_precedence_arena_only(0, arena))
            else {
                arena.discard_expr_ids();
                return None;
            };
            arena.push_expr_id_input(delay.id);
            self.skip_newlines();
            if self.consume(TokenKindMatch::Comma).is_none() {
                break;
            }
            self.skip_newlines();
        }
        if self
            .expect(TokenKindMatch::RBracket, "expected `]` after retry delays")
            .is_none()
        {
            arena.discard_expr_ids();
            return None;
        }
        let Some(pattern) = self.parse_retry_selection_arena_only(arena) else {
            arena.discard_expr_ids();
            return None;
        };
        self.join_detached_retry_block();
        let Some(block_id) = self.parse_block_arena_only(arena) else {
            arena.discard_expr_ids();
            return None;
        };
        let span = self.span(start, self.previous_end());
        let delays = arena.finish_expr_ids();
        Some(ArenaOnlyExpr {
            id: arena.push_retry_expr(delays, pattern, block_id, span),
            span,
            bare_ident: None,
        })
    }

    /// The optional `on (PATTERN)` of a `retry`. The outer `None` is a parse
    /// failure.
    fn parse_retry_selection_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<Option<crate::syntax::arena::PatternId>> {
        self.join_detached_retry_part(
            |parser, offset| {
                parser
                    .peek_label_name(offset)
                    .is_some_and(|name| name == "on")
            },
            "`on (...)` must be on the same line as `retry [...]`",
            "a newline before `on` ends the `retry` header",
            "join `on` to the `retry` header",
        );
        if !self.current_name().is_some_and(|name| name == "on") {
            return Some(None);
        }
        self.bump();
        self.join_detached_retry_part(
            |parser, offset| parser.peek_tag(offset) == Some(TokenTag::LParen),
            "the `(` of `on (...)` must be on the same line as `on`",
            "a newline after `on` ends the `retry` header",
            "join `(` to `on`",
        );
        if !self.at(TokenKindMatch::LParen) {
            let written = self.current_span();
            self.diagnostics.push(
                Diagnostic::error("`retry ... on` takes its pattern in parentheses")
                    .with_code(DiagnosticCode::ParseExpectedToken)
                    .with_label(Label::primary(written, "expected `(` after retry `on`"))
                    .with_fix_hint(FixHint::new(
                        "write `retry [...] on (A {..} | B {..}) { ... }`",
                    )),
            );
            let (pattern, _) = self.parse_pattern_test_rhs_arena_only(arena)?;
            return Some(Some(pattern));
        }
        let (pattern, _) = self.parse_pattern_test_arena_only(arena)?;
        Some(Some(pattern))
    }

    fn recover_try_expression_arena_only(
        &mut self,
        try_span: Span,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        let is_scope = self.current_tag() == TokenTag::Ident
                && self.context_scope_suffix_lookahead().is_some()
            || self.lookahead_is_tempdir_scope()
            || self.at_keyword(Keyword::Within)
            || self.current_keyword() == Some(Keyword::With);
        let first = self.index;
        let operand = self.parse_precedence_arena_only(0, arena)?;
        let propagates = (first..self.index).any(|index| {
            self.token_table.tag_at(index) == Some(TokenTag::Question)
                && !matches!(
                    self.token_table.tag_at(index + 1),
                    Some(TokenTag::Dot | TokenTag::LBracket)
                )
        });
        let operand_kind = arena.expr_kind(operand.id);
        let ends_propagated = matches!(operand_kind, ArenaExprKind::Try(_));
        let written = self.source[operand.span.range()].trim();
        let first_line = written.lines().next().unwrap_or(written);
        let shown = if first_line.len() == written.len() {
            first_line.to_string()
        } else {
            format!("{first_line} ...")
        };
        let whole = self.span(try_span.start(), operand.span.end());
        let mut diagnostic = Diagnostic::error(format!(
            "`try` takes a block or a run form, not the expression `{shown}`"
        ))
        .with_code(DiagnosticCode::ParseTryExpression)
        .with_label(Label::primary(
            operand.span,
            if is_scope {
                "this scope block already yields a `Result`"
            } else {
                "expected `{` to start block"
            },
        ));
        let single_line = first_line.len() == written.len();
        let block = if matches!(operand_kind, ArenaExprKind::Call { .. }) {
            format!("try {{ {shown}? }}")
        } else {
            format!("try {{ {shown} }}")
        };
        diagnostic = if is_scope {
            diagnostic.with_fix_hint(FixHint::deletion(
                self.span(try_span.start(), operand.span.start()),
                "the scope block already yields a `Result` when used as a value: drop `try`",
            ).exact())
        } else {
            let (help, fix) = if propagates {
                (
                    format!(
                        "`?` passes a failure on, so capture it inside a block: write `{block}`"
                    ),
                    ends_propagated.then_some(block),
                )
            } else {
                (
                    format!(
                        "a call that can fail already returns its `Result`: drop `try` (`let r = {shown}`) to keep the `Result`, or write `{block}` to capture failures inside a larger block"
                    ),
                    Some(shown),
                )
            };
            diagnostic.with_fix_hint(match fix.filter(|_| single_line) {
                Some(fix) => FixHint::replacement(whole, help, fix).exact(),
                None => FixHint::new(help),
            })
        };
        self.diagnostics.push(diagnostic);
        Some(operand)
    }

    fn join_detached_retry_block(&mut self) {
        self.join_detached_retry_part(
            |parser, offset| parser.peek_tag(offset) == Some(TokenTag::LBrace),
            "the block of `retry` must start on the same line as the end of `retry [...]` or `on (...)`",
            "a newline before `{` ends the `retry` header",
            "join `{` to the `retry` header",
        );
    }

    fn join_detached_retry_part(
        &mut self,
        is_part: impl Fn(&Self, usize) -> bool,
        message: &str,
        label: &str,
        fix: &str,
    ) {
        let mut offset = 0;
        while matches!(
            self.peek_tag(offset),
            Some(TokenTag::Newline | TokenTag::Comment)
        ) {
            offset += 1;
        }
        if offset == 0 || !is_part(self, offset) {
            return;
        }
        let (Some(start), Some(end)) = (self.peek_start(offset), self.peek_end(offset)) else {
            return;
        };
        let gap = self.span(self.previous_end(), start);
        let mut diagnostic = Diagnostic::error(message)
            .with_code(DiagnosticCode::ParseExpectedToken)
            .with_label(Label::primary(self.span(start, end), label));
        diagnostic = if self.source[gap.range()].trim().is_empty() {
            diagnostic.with_fix_hint(FixHint::replacement(gap, fix, " "))
        } else {
            diagnostic.with_fix_hint(FixHint::new(fix))
        };
        self.diagnostics.push(diagnostic);
        for _ in 0..offset {
            self.bump();
        }
    }

    /// `backoff FIRST..CAP within LIMIT`, an optional `on (PATTERN)`, and the
    /// block, after the `retry` word.
    fn parse_retry_backoff_arena_only(
        &mut self,
        start: usize,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        self.bump();
        let first = self.parse_duration_operand_arena_only("backoff", arena)?;
        self.expect_backoff_range()?;
        let cap = self.parse_duration_operand_arena_only("..", arena)?;
        self.expect_within_word("the intervals of `retry backoff`")?;
        let limit = self.parse_duration_operand_arena_only("within", arena)?;
        let pattern = self.parse_retry_selection_arena_only(arena)?;
        self.join_detached_retry_block();
        let block = self.parse_block_arena_only(arena)?;
        let span = self.span(start, self.previous_end());
        let backoff = crate::syntax::arena::RetryBackoff {
            first: first.expr,
            cap: cap.expr,
            limit: limit.expr,
        };
        Some(ArenaOnlyExpr {
            id: arena.push_retry_backoff_expr(backoff, pattern, block, span),
            span,
            bare_ident: None,
        })
    }

    fn parse_spawn_expr_arena_only(
        &mut self,
        start: usize,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        self.bump();
        if self.at_keyword(Keyword::Run) {
            let (run_id, _run_span) = self.parse_run_form_arena_only(arena)?;
            let span = self.span(start, self.previous_end());
            return Some(ArenaOnlyExpr {
                id: arena.push_spawn_run_expr_id(run_id, span, span),
                span,
                bare_ident: None,
            });
        }
        let command = self.parse_postfix_operand_without_try_arena_only(arena)?;
        let span = self.span(start, command.span.end());
        Some(ArenaOnlyExpr {
            id: arena.push_spawn_command_expr(command.id, span, span),
            span,
            bare_ident: None,
        })
    }

    fn parse_wait_expr_arena_only(
        &mut self,
        start: usize,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        if self.lookahead_is_wait_until() {
            self.diagnostic_here(
                "`wait until` is a statement and has no value; write it on a line of its own",
                DiagnosticCode::ParseExpectedExpression,
            );
            return None;
        }
        self.bump();
        let target = self.parse_postfix_operand_without_try_arena_only(arena)?;
        let span = self.span(start, target.span.end());
        Some(ArenaOnlyExpr {
            id: arena.push_wait_expr(target.id, span, span),
            span,
            bare_ident: None,
        })
    }

    fn parse_postfix_operand_without_try_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaOnlyExpr> {
        let mut left = self.parse_prefix_arena_only(arena)?;
        loop {
            self.skip_postfix_newlines();
            if self.at_run_option_grouped_boundary(left.span.end()) {
                break;
            }
            if self.at(TokenKindMatch::Dot) && self.peek_tag(1) != Some(TokenTag::Dot) {
                self.bump();
                let name = self.expect_member_name("expected field name after `.`")?;
                let span = self.span(left.span.start(), self.previous_end());
                left = ArenaOnlyExpr {
                    id: arena.push_field_expr(left.id, name, span),
                    span,
                    bare_ident: None,
                };
            } else if self.consume(TokenKindMatch::LBracket).is_some() {
                let (start, end) = if self.consume_dot_dot() {
                    let end = if self.at(TokenKindMatch::RBracket) {
                        None
                    } else {
                        Some(self.in_nested_group(|parser| parser.parse_precedence_arena_only(0, arena))?.id)
                    };
                    (None, end)
                } else {
                    let first = self.in_nested_group(|parser| parser.parse_precedence_arena_only(0, arena))?;
                    if self.consume_dot_dot() {
                        let end = if self.at(TokenKindMatch::RBracket) {
                            None
                        } else {
                            Some(self.in_nested_group(|parser| parser.parse_precedence_arena_only(0, arena))?.id)
                        };
                        (Some(first.id), end)
                    } else {
                        self.expect(
                            TokenKindMatch::RBracket,
                            "expected `]` after index expression",
                        );
                        let span = self.span(left.span.start(), self.previous_end());
                        left = ArenaOnlyExpr {
                            id: arena.push_index_expr(left.id, first.id, span),
                            span,
                            bare_ident: None,
                        };
                        continue;
                    }
                };
                self.expect(
                    TokenKindMatch::RBracket,
                    "expected `]` after index expression",
                );
                let span = self.span(left.span.start(), self.previous_end());
                left = ArenaOnlyExpr {
                    id: arena.push_slice_expr(left.id, start, end, span),
                    span,
                    bare_ident: None,
                };
            } else if self.consume(TokenKindMatch::LParen).is_some() {
                if let Some(id) = self.parse_schema_intrinsic(arena, left)? {
                    left = ArenaOnlyExpr { id, span: self.span(left.span.start(), self.previous_end()), bare_ident: None };
                    continue;
                }
                let args = self.parse_call_args_arena_only(arena);
                self.expect(TokenKindMatch::RParen, "expected `)` after call arguments");
                let span = self.span(left.span.start(), self.previous_end());
                left = ArenaOnlyExpr {
                    id: arena.push_call_expr(left.id, args, span),
                    span,
                    bare_ident: None,
                };
            } else if self.at(TokenKindMatch::LBrace)
                && !self.condition_expr
                && arena_expr_is_process_command(arena, left.id)
            {
                self.skip_removed_builder_block_arena_only(arena, left.span)?;
            } else {
                break;
            }
        }
        Some(left)
    }

    fn at_run_option_grouped_boundary(&self, previous_end: usize) -> bool {
        self.run_option_value_expr
            && self.current_start() > previous_end
            && self.at(TokenKindMatch::LParen)
            && matches!(self.peek_tag(1), Some(TokenTag::Newline | TokenTag::Comment))
    }
}

fn arena_expr_is_process_command(arena: &ArenaProgramBuilder<'_>, id: ExprId) -> bool {
    match arena.expr_kind(id) {
        ArenaExprKind::Call { callee, .. } => match arena.expr_kind(callee) {
            ArenaExprKind::Field { base, name } => matches!(
                arena.expr_kind(base),
                ArenaExprKind::Ident(module) if module.as_str() == "process" && name.as_str() == "command"
            ),
            _ => false,
        },
        ArenaExprKind::Field { base, name } => matches!(
            arena.expr_kind(base),
            ArenaExprKind::Ident(module) if module.as_str() == "process" && name.as_str() == "command"
        ),
        _ => false,
    }
}
