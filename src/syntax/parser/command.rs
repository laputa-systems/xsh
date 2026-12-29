use super::{
    CoreCommand, Diagnostic, DurationLiteral, FixHint, IntLiteral, Keyword, Label, Name, Parser,
    RedirectionKind, RunKind, Severity, Span, TokenKindMatch, TokenTag,
    decode_interpolation_text_for, parse_interpolation_expr_arena_only_for,
};
use crate::diagnostic::DiagnosticCode;
use crate::syntax::arena::{
    ArenaCommand, ArenaCommandArg, ArenaEnvAssignmentValue, ArenaProgramBuilder, ArenaRange,
    ArenaRedirection, ArenaRedirectionTarget, ArenaRunOption, ArenaRunTailOperandInput, ExprId,
    RunFormId,
};
use crate::syntax::grammar::{self, RemovedScopeCommand};
use std::sync::Arc;

fn run_mode_note(name: &str) -> String {
    format!("the mode comes first: write `run.{name} --text` or `run.{name} --bytes`, then the other options and the command")
}

impl<'a> Parser<'a> {
    pub(super) fn parse_command_statement_arena_only(
        &mut self,
        start: usize,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<()> {
        if let Some(scope) =
            grammar::removed_scope_command_at(|offset| self.grammar_token(offset))
        {
            return self.parse_removed_scope_command_arena_only(scope, start, arena);
        }
        let (arena_command, command_propagate) = if self.at_keyword(Keyword::Run) {
            let (run_id, run_span) = self.parse_run_form_arena_only(arena)?;
            if self.at_run_pipeline() {
                let pipeline = self.parse_run_pipeline_arena_only(run_id, run_span, arena)?;
                let end = self.expect_terminator();
                arena.push_expr_statement(pipeline.id, self.span(start, end));
                return Some(());
            }
            let propagate = self.consume(TokenKindMatch::Question).is_some();
            if propagate {
                arena.set_run_form_propagation_written(run_id);
            }
            (ArenaCommand::Run(run_id), false)
        } else {
            let arena_command = self.parse_command_arena_only(arena)?;
            let propagate = self.consume(TokenKindMatch::Question).is_some();
            // Only `print` and `eprint` take a postfix guard: any other
            // command reads the word as an argument.
            let prints = matches!(
                arena_command,
                ArenaCommand::Core {
                    name: CoreCommand::Print | CoreCommand::Eprint,
                    ..
                }
            );
            if prints && (self.at_keyword(Keyword::When) || self.at_keyword(Keyword::Unless)) {
                let inner = arena.push_command_statement(
                    arena_command,
                    propagate,
                    self.span(start, self.previous_end()),
                );
                return self.parse_guarded_stmt_arena_only(start, inner, arena);
            }
            (arena_command, propagate)
        };
        let end = self.expect_terminator();
        let span = self.span(start, end);
        arena.push_command_statement(arena_command, command_propagate, span);
        Some(())
    }

    pub(super) fn parse_command_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaCommand> {
        match (self.current_tag(), self.current_keyword()) {
            (TokenTag::Keyword, Some(Keyword::Run)) => {
                let (run_id, _span) = self.parse_run_form_arena_only(arena)?;
                Some(ArenaCommand::Run(run_id))
            }
            (TokenTag::Keyword, Some(Keyword::True)) => {
                self.bump();
                let args = self.parse_command_args_arena_only(false, arena);
                Some(ArenaCommand::Proc {
                    name: Name::intern("true"),
                    args,
                })
            }
            (TokenTag::Keyword, Some(Keyword::False)) => {
                self.bump();
                let args = self.parse_command_args_arena_only(false, arena);
                Some(ArenaCommand::Proc {
                    name: Name::intern("false"),
                    args,
                })
            }
            (TokenTag::Ident | TokenTag::ProcIdent, _) => {
                if let Some(command) = crate::syntax::grammar::core_command_at(|offset| self.grammar_token(offset)) {
                    self.parse_core_command_arena_only(command, arena)
                } else {
                    let name = self.parse_command_name()?;
                    let args = self.parse_command_args_arena_only(false, arena);
                    Some(ArenaCommand::Proc { name, args })
                }
            }
            _ => {
                self.diagnostic_here("expected command", DiagnosticCode::ParseExpectedCommand);
                None
            }
        }
    }

    pub(super) fn parse_command_name(&mut self) -> Option<Name> {
        let first = self.expect_proc_ident("expected command name")?;
        if !self.matches_terms([crate::syntax::grammar::COMMAND_MEMBER[0]], self.current_start()) {
            return Some(first);
        }
        self.bump();
        let field = self.expect_proc_ident("expected command name after `.`")?;
        let mut name = String::with_capacity(first.as_str().len() + field.as_str().len() + 1);
        name.push_str(&first.as_str());
        name.push('.');
        name.push_str(&field.as_str());
        while self.matches_terms([crate::syntax::grammar::COMMAND_MEMBER[0]], self.current_start()) {
            self.bump();
            let field = self.expect_proc_ident("expected command name after `.`")?;
            name.push('.');
            name.push_str(&field.as_str());
        }
        Some(Name::intern(name))
    }

    pub(super) fn parse_core_command_arena_only(
        &mut self,
        name: CoreCommand,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaCommand> {
        self.bump();
        // A word `when` or `unless` begins the statement's postfix
        // guard. Quoted, it is text to print.
        arena.begin_command_args();
        while !self.at_command_end(false)
            && !self.at_keyword(Keyword::When)
            && !self.at_keyword(Keyword::Unless)
        {
            let Some(arg) = self.parse_command_arg_arena_only(arena) else {
                break;
            };
            arena.push_command_arg_input(arg);
        }
        let args = arena.finish_command_args();
        Some(ArenaCommand::Core { name, args })
    }

    pub(super) fn parse_removed_scope_command_arena_only(
        &mut self,
        scope: RemovedScopeCommand,
        start: usize,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<()> {
        let keyword = self.current_span();
        self.bump();
        let mut hints = Vec::new();
        let mut written = String::new();
        let mut note = None;
        match scope {
            RemovedScopeCommand::Cd => {
                let arg_start = self.current_start();
                let (_, count) = self.parse_command_args_arena_only_limit(true, 1, arena);
                let arg_end = self.previous_end();
                if count > 1 {
                    note = Some("`cd` takes one path");
                } else if count == 1 {
                    let raw = &self.source[arg_start..arg_end];
                    if let Some(call) = scope_command_path_input(raw) {
                        written = format!("cd ({call}) {{ ... }}");
                        hints.push(FixHint::replacement(
                            self.span(arg_start, arg_end),
                            "write the path as an expression",
                            format!("({call})"),
                        ));
                    }
                }
            }
            RemovedScopeCommand::Env => {
                let mut fields = Vec::new();
                let mut complete = true;
                let mut first_start = None;
                let mut last_end = 0;
                arena.begin_env_assignments();
                while !self.at(TokenKindMatch::LBrace) && !self.at(TokenKindMatch::Eof) {
                    let assignment_start = self.current_start();
                    if self.parse_env_assignment_arena_only(arena).is_none() {
                        note = Some("only NAME=value assignments may stand before the block");
                        complete = false;
                        break;
                    }
                    first_start.get_or_insert(assignment_start);
                    last_end = self.previous_end();
                    let raw = &self.source[assignment_start..last_end];
                    let (name, value) = raw.split_once('=').unwrap_or((raw, ""));
                    match scope_command_env_value(value) {
                        Some(value) => fields.push(format!("{name}: {value}")),
                        None => complete = false,
                    }
                }
                arena.finish_env_assignments();
                if let (true, Some(first_start)) = (complete, first_start) {
                    let overlay = format!("{{{}}}", fields.join(", "));
                    written = format!("env ({overlay}) {{ ... }}");
                    hints.push(FixHint::replacement(
                        self.span(first_start, last_end),
                        "write the overlay as a record",
                        format!("({overlay})"),
                    ));
                }
                self.accept_line_continuations();
            }
        }
        let head = self.span(start, self.previous_end());
        let word = scope.as_str();
        let call = match scope {
            RemovedScopeCommand::Cd => "cd (PATH) { ... }",
            RemovedScopeCommand::Env => "env (OVERLAY) { ... }",
        };
        let message = if written.is_empty() {
            format!("`{word}` takes its {} in parentheses: write `{call}`", scope.operand())
        } else {
            format!("`{word}` takes its {} in parentheses: write `{written}`", scope.operand())
        };
        let mut diagnostic = Diagnostic::error(&message)
            .with_code(DiagnosticCode::ParseScopeCommand)
            .with_label(Label::primary(head, format!("write `{call}`")))
            .with_label(Label::secondary(keyword, format!("this `{word}`")));
        if let Some(note) = note {
            diagnostic = diagnostic.with_note(note);
        }
        for hint in hints {
            diagnostic = diagnostic.with_fix_hint(hint);
        }
        if !self.at(TokenKindMatch::LBrace) {
            diagnostic = diagnostic.with_note(format!(
                "a script never changes its own working directory or environment; `{word}` scopes only its block"
            ));
            self.diagnostics.push(diagnostic);
            return None;
        }
        self.diagnostics.push(diagnostic);
        let block = self.parse_block_arena_only(arena)?;
        let span = self.span(start, self.previous_end());
        let scope = arena.push_value_block_expr(block, span);
        self.consume(TokenKindMatch::Question);
        let end = self.expect_terminator();
        arena.push_expr_statement(scope, self.span(start, end));
        Some(())
    }

    pub(super) fn parse_run_form_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<(RunFormId, Span)> {
        let start = self.current_start();
        arena.begin_run_segments();
        let Some(first_span) = self.parse_run_segment_arena_only(arena) else {
            arena.discard_run_segments();
            return None;
        };
        let mut end = first_span.end();
        while self.consume(TokenKindMatch::Pipe).is_some() {
            if !self.at_keyword(Keyword::Run) {
                self.diagnostic_here(
                    "byte pipeline segments must start with `run`",
                    DiagnosticCode::ParsePipelineRun,
                );
                break;
            }
            let Some(seg_span) = self.parse_run_segment_arena_only(arena) else {
                arena.discard_run_segments();
                return None;
            };
            end = seg_span.end();
        }
        let span = self.span(start, end);
        let id = arena.finish_run_form(false, span);
        Some((id, span))
    }

    fn parse_run_segment_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<Span> {
        let start = self.current_start();
        self.bump();
        let mut kind = RunKind::Plain;
        // `run.text` selects a run form only when the dot touches `run`;
        // `run ./tool` runs a relative command path.
        if self.current_start() == self.previous_end()
            && self.consume(TokenKindMatch::Dot).is_some()
        {
            let name = self.expect_member_name("expected run form after `run.`")?;
            if name == "builtin" {
                let alias_span = self.span(start + 3, self.previous_end());
                self.diagnostics.push(
                    Diagnostic::error(
                        "`run.builtin` was removed; use the corresponding `run` form",
                    )
                    .with_code(DiagnosticCode::ParseCompatibilityVocabulary)
                    .with_label(Label::primary(alias_span, "redundant run qualifier"))
                    .with_fix_hint(FixHint::replacement(
                        alias_span,
                        "remove the qualifier",
                        "",
                    )),
                );
                if self.consume(TokenKindMatch::Dot).is_some() {
                    let name =
                        self.expect_member_name("expected run builtin form after `run.builtin.`")?;
                    kind = self.parse_run_kind_after_dot(&name.as_str())?;
                }
            } else {
                kind = self.parse_run_kind_after_dot(&name.as_str())?;
            }
        }
        let options = self.parse_run_options_arena_only(arena);
        let env_range = self.parse_env_assignments_arena_only(arena);
        let grouped = self.at(TokenKindMatch::LParen)
            && self
                .peek_tag(1)
                .is_some_and(|tag| matches!(tag, TokenTag::Newline | TokenTag::Comment));
        if grouped {
            self.bump();
            self.skip_newlines();
        }
        let target = self.parse_command_arg_arena_only(arena)?;
        let mut tail = Vec::new();
        if grouped {
            self.parse_grouped_run_tail_arena_only(arena, &mut tail);
            self.expect(
                TokenKindMatch::RParen,
                "expected `)` after grouped run invocation",
            );
        } else {
            let mut attempted = 0usize;
            while !self.at_run_segment_end() {
                if attempted != 0 && attempted & 255 == 0
                    && let Some(checkpoint) = self.nested_preparation_checkpoint
                {
                    checkpoint();
                }
                attempted += 1;
                if let Some(redirection) = self.parse_run_redirection_arena_only(arena) {
                    tail.push(ArenaRunTailOperandInput::Redirection(redirection));
                } else if let Some(arg) = self.parse_command_arg_arena_only(arena) {
                    tail.push(ArenaRunTailOperandInput::Argument(arg));
                } else {
                    break;
                }
            }
        }
        let span = self.span(start, self.previous_end());
        arena.push_run_segment_parts(
            kind,
            options,
            env_range,
            grouped,
            target,
            tail,
            span,
        );
        Some(span)
    }

    /// The run form `run.name`, with its capture mode word when the grammar's
    /// run-form table gives it one.
    fn parse_run_kind_after_dot(&mut self, name: &str) -> Option<RunKind> {
        if !grammar::run_form_takes_mode(name) {
            return Some(grammar::run_form(name, None).map_or_else(
                || {
                    self.diagnostic_previous(
                        "unknown run form",
                        DiagnosticCode::ParseUnknownRunForm,
                    );
                    RunKind::Plain
                },
                |form| form.kind,
            ));
        }
        let reported = self.diagnostics.len();
        let Some(mode) = self.parse_command_word_text() else {
            if let Some(diagnostic) = self.diagnostics.get_mut(reported) {
                diagnostic.notes.push(run_mode_note(name));
            }
            return None;
        };
        let form = mode
            .strip_prefix("--")
            .and_then(|mode| grammar::run_form(name, Some(mode)));
        Some(form.map_or_else(
            || {
                let (message, code) = if name == "stream" {
                    (
                        "expected `--text` or `--bytes` stream mode",
                        DiagnosticCode::ParseStreamMode,
                    )
                } else {
                    (
                        "expected `--text` or `--bytes` capture mode",
                        DiagnosticCode::ParseCaptureMode,
                    )
                };
                self.diagnostics.push(
                    Diagnostic::error(message)
                        .with_code(code)
                        .with_label(Label::primary(self.previous_span(), message))
                        .with_note(run_mode_note(name)),
                );
                grammar::run_form(name, Some("text"))
                    .expect("every mode-taking run form has a text mode")
                    .kind
            },
            |form| form.kind,
        ))
    }

    fn parse_grouped_run_tail_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        tail: &mut Vec<ArenaRunTailOperandInput>,
    ) {
        loop {
            self.skip_newlines();
            self.skip_comments();
            if self.at(TokenKindMatch::RParen) || self.at(TokenKindMatch::Eof) {
                break;
            }
            if let Some(redirection) = self.parse_run_redirection_arena_only(arena) {
                tail.push(ArenaRunTailOperandInput::Redirection(redirection));
            } else if let Some(arg) = self.parse_command_arg_arena_only(arena) {
                tail.push(ArenaRunTailOperandInput::Argument(arg));
            } else {
                break;
            }
        }
    }

    fn parse_run_options_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Vec<ArenaRunOption> {
        let mut options = Vec::new();
        let mut timeout_seen = false;
        let mut cpu_max_seen = false;
        let mut accept_seen = false;
        loop {
            self.accept_line_continuations();
            let save = self.index;
            if !(self.at(TokenKindMatch::Minus)
                && self.peek_tag(1) == Some(TokenTag::Minus)
                && self.peek_start(1) == Some(self.current_end()))
            {
                break;
            }
            self.bump();
            self.bump();
            let Some(name) = self.expect_ident("expected run option name after `--`") else {
                self.index = save;
                break;
            };
            let Some(option) = grammar::RunOption::named(&name.as_str()) else {
                self.index = save;
                break;
            };
            self.expect(
                TokenKindMatch::Equals,
                &format!("expected `=` after `--{}`", option.name()),
            );
            let seen = match option {
                grammar::RunOption::Timeout => &mut timeout_seen,
                grammar::RunOption::CpuMax => &mut cpu_max_seen,
                grammar::RunOption::Accept => &mut accept_seen,
            };
            if *seen {
                self.diagnostic_previous(
                    &format!("duplicate `--{}` option", option.name()),
                    DiagnosticCode::ParseRunOption,
                );
            }
            *seen = true;
            if let Some(id) = self.parse_run_option_expr_arena_only(arena) {
                options.push(ArenaRunOption {
                    kind: option,
                    value: id,
                });
            }
        }
        options
    }

    fn parse_run_option_expr_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ExprId> {
        let span = self.current_span();
        match self.current_tag() {
            TokenTag::Int => {
                self.bump();
                let value = IntLiteral::from_text(self.span_text(span));
                Some(arena.push_int_expr(&value, span))
            }
            TokenTag::Duration => {
                self.bump();
                let value = DurationLiteral::from_text(self.span_text(span));
                Some(arena.push_duration_expr(&value, span))
            }
            TokenTag::Ident if !self.run_option_ident_continues_expr(span.end()) => {
                let value = self
                    .current_name()
                    .expect("identifier token has name payload");
                self.bump();
                Some(arena.push_ident_expr(value, span))
            }
            _ => {
                let previous = self.run_option_value_expr;
                self.run_option_value_expr = true;
                let expression = self.with_command_arg_expr(|parser| parser.parse_expr_id_arena_only(arena));
                self.run_option_value_expr = previous;
                expression
            }
        }
    }

    fn run_option_ident_continues_expr(&self, end: usize) -> bool {
        self.peek_start(1) == Some(end)
            && matches!(
                self.peek_tag(1),
                Some(TokenTag::Dot | TokenTag::LParen | TokenTag::LBracket)
            )
    }

    pub(super) fn parse_env_assignments_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> ArenaRange {
        arena.begin_env_assignments();
        while self.parse_env_assignment_arena_only(arena).is_some() {}
        arena.finish_env_assignments()
    }

    pub(super) fn parse_env_assignment_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<()> {
        self.accept_line_continuations();
        if self.current_tag() != TokenTag::Ident {
            return None;
        }
        let name = self
            .current_name()
            .expect("identifier token has name payload");
        if self.peek_tag(1) != Some(TokenTag::Equals) {
            return None;
        }
        let start = self.current_start();
        self.bump();
        self.bump();
        let value = self.parse_command_arg_arena_only(arena)?;
        let span = self.span(start, self.previous_end());
        arena.push_env_assignment_input(name, ArenaEnvAssignmentValue::CommandArg(value), span);
        Some(())
    }

    pub(super) fn parse_legacy_env_scope_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ExprId> {
        let start = self.current_start();
        let introducer = self.current_span();
        self.bump();
        let opening = self.expect(TokenKindMatch::LBrace, "expected environment assignments")?;
        let mut diagnostic =
            Diagnostic::error("expression environment assignments require an explicit overlay")
                .with_code(DiagnosticCode::ParseEnvScopeMigration)
                .with_label(Label::primary(
                    introducer,
                    "use `env ({NAME: value}) { body }`",
                ))
                .with_fix_hint(FixHint::replacement(
                    introducer,
                    "open explicit overlay",
                    "env (",
                ));
        self.skip_separators();
        let mut fields = Vec::new();
        while !self.at(TokenKindMatch::RBrace) && !self.at(TokenKindMatch::Eof) {
            let field_start = self.current_start();
            let name = self.expect_ident("expected environment name")?;
            let equals = self.expect(TokenKindMatch::Equals, "expected `=` in env assignment")?;
            let value = self.parse_expr_id_arena_only(arena)?;
            let value_end = self.previous_end();
            diagnostic =
                diagnostic.with_fix_hint(FixHint::replacement(equals, "use a record field", ":"));
            if self.current_tag() == TokenTag::Semicolon {
                diagnostic = diagnostic.with_fix_hint(FixHint::replacement(
                    self.current_span(),
                    "separate overlay fields",
                    ",",
                ));
            } else {
                diagnostic = diagnostic.with_fix_hint(FixHint::replacement(
                    self.span(value_end, value_end),
                    "separate overlay fields",
                    ",",
                ));
            }
            fields.push(crate::syntax::arena::ArenaRecordFieldInput::Named {
                name,
                value,
                span: self.span(field_start, value_end),
            });
            self.expect_terminator();
            self.skip_separators();
        }
        let closing = self.expect(TokenKindMatch::RBrace, "expected `}` after env assignments")?;
        diagnostic = diagnostic.with_fix_hint(FixHint::replacement(
            closing,
            "close explicit overlay",
            "})",
        ));
        self.diagnostics.push(diagnostic);
        arena.begin_record_fields();
        for field in fields {
            arena.push_record_field_input(field);
        }
        let fields = arena.finish_record_fields();
        let input = arena.push_record_expr(fields, self.span(opening.start(), closing.end()));
        self.skip_separators();
        let block = self.parse_block_arena_only(arena)?;
        Some(arena.push_context_scope_expr(
            crate::syntax::arena::ContextScopeKind::Env,
            input,
            block,
            false,
            self.span(start, self.previous_end()),
        ))
    }

    fn parse_run_redirection_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaRedirection> {
        let (kind, target, span) = self.parse_redirection_parts_arena_only(arena)?;
        Some(arena.lower_redirection(kind, target, span))
    }

    fn parse_redirection_parts_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<(RedirectionKind, ArenaRedirectionTarget, Span)> {
        let start = self.current_start();
        let kind = if self.consume_legacy_error_redirection(true) {
            RedirectionKind::StderrAppend
        } else if self.consume_legacy_error_redirection(false) {
            RedirectionKind::StderrWrite
        } else if self.consume_stderr_redirection(true) {
            RedirectionKind::StderrAppend
        } else if self.consume_stderr_redirection(false) {
            RedirectionKind::StderrWrite
        } else if self.consume(TokenKindMatch::GtGt).is_some() {
            RedirectionKind::StdoutAppend
        } else if self.at(TokenKindMatch::Gt) && self.peek_tag(1) == Some(TokenTag::Amp) {
            self.bump();
            self.bump();
            RedirectionKind::StdoutDup
        } else if self.consume(TokenKindMatch::Gt).is_some() {
            RedirectionKind::StdoutWrite
        } else if self.at(TokenKindMatch::Lt) && self.peek_tag(1) == Some(TokenTag::Amp) {
            self.bump();
            self.bump();
            RedirectionKind::StdinDup
        } else if self.consume(TokenKindMatch::Lt).is_some() {
            RedirectionKind::StdinRead
        } else {
            return None;
        };

        let target_arg = if self.current_tag() == TokenTag::Bytes {
            let start = self.current_start();
            let expr =
                self.with_command_arg_expr(|parser| parser.parse_expr_id_arena_only(arena))?;
            arena.typed_command_arg(expr, self.span(start, self.previous_end()))
        } else {
            self.parse_command_arg_arena_only(arena)?
        };
        let arena_target = match kind {
            RedirectionKind::StdoutDup | RedirectionKind::StdinDup => {
                ArenaRedirectionTarget::Fd(target_arg)
            }
            RedirectionKind::StdoutWrite
            | RedirectionKind::StdoutAppend
            | RedirectionKind::StdinRead
            | RedirectionKind::StderrWrite
            | RedirectionKind::StderrAppend => ArenaRedirectionTarget::Path(target_arg),
        };
        let span = self.span(start, self.previous_end());
        Some((kind, arena_target, span))
    }

    pub(super) fn consume_legacy_error_redirection(&mut self, append: bool) -> bool {
        let matched = if append {
            self.consume(TokenKindMatch::ErrorGtGt).is_some()
        } else {
            self.consume(TokenKindMatch::ErrorGt).is_some()
        };
        if matched {
            let replacement = if append { "2>>" } else { "2>" };
            self.diagnostic_previous(
                &format!("stderr redirection uses `{replacement}`"),
                DiagnosticCode::ParseLegacyStderrRedirection,
            );
        }
        matched
    }

    pub(super) fn consume_stderr_redirection(&mut self, append: bool) -> bool {
        if self.current_tag() != TokenTag::Int {
            return false;
        }
        let span = self.current_span();
        if self.span_text(span) != "2" {
            return false;
        }
        if self.peek_start(1) != Some(span.end()) {
            return false;
        }
        let matches_op = if append {
            self.peek_tag(1) == Some(TokenTag::GtGt)
        } else {
            self.peek_tag(1) == Some(TokenTag::Gt)
        };
        if !matches_op {
            return false;
        }
        self.bump();
        self.bump();
        true
    }

    pub(super) fn parse_command_args_arena_only(
        &mut self,
        stop_before_block: bool,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> ArenaRange {
        self.parse_command_args_arena_only_limit(stop_before_block, usize::MAX, arena)
            .0
    }

    fn parse_command_args_arena_only_limit(
        &mut self,
        stop_before_block: bool,
        direct_limit: usize,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> (ArenaRange, usize) {
        let mut count = 0usize;
        arena.begin_command_args();
        while !self.at_command_end(stop_before_block) {
            if count < direct_limit {
                if let Some(arg) = self.parse_command_arg_arena_only(arena) {
                    arena.push_command_arg_input(arg);
                    count += 1;
                } else {
                    break;
                }
            } else if self.parse_command_arg_arena_only(arena).is_some() {
                count += 1;
            } else {
                break;
            }
        }
        (arena.finish_command_args(), count)
    }

    /// True when the current token starts an expression chain ending in
    /// `()` (call) or `[]` (index). These are unambiguous in command-arg
    /// position — unlike bare field access (`a.b`) which could be a filename.
    fn at_call_or_index_chain(&self) -> bool {
        grammar::argument_starts_chain(|offset| self.grammar_token(offset), false)
    }

    pub(super) fn parse_command_arg_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<ArenaCommandArg> {
        if self.at_call_or_index_chain() {
            let start = self.current_start();
            let expr_id =
                self.with_command_arg_expr(|parser| parser.parse_expr_id_arena_only(arena))?;
            let span = self.span(start, self.previous_end());
            return Some(arena.typed_command_arg(expr_id, span));
        }

        if self.consume(TokenKindMatch::At).is_some() {
            let start = self.previous_start();
            if self.current_tag() == TokenTag::Ident {
                let name = self.current_name().expect("splice name token has payload");
                let end = self.current_end();
                self.bump();
                return Some(arena.splice_name_command_arg(name, self.span(start, end)));
            }
            if self.current_tag() == TokenTag::GlobString {
                let span = self.current_span();
                let value: Arc<str> = self.decoded_quoted_text(span, false);
                let expr_id = arena.push_glob_str_expr(&value, span);
                self.bump();
                return Some(arena.splice_expr_command_arg(expr_id, self.span(start, span.end())));
            }
            self.expect(TokenKindMatch::LParen, "expected splice name or expression");
            let expr_id = self.in_nested_group(|parser| parser.parse_expr_id_arena_only(arena))?;
            self.expect(
                TokenKindMatch::RParen,
                "expected `)` after splice expression",
            );
            let end = self.previous_end();
            return Some(arena.splice_expr_command_arg(expr_id, self.span(start, end)));
        }

        if self.consume(TokenKindMatch::LParen).is_some() {
            let start = self.previous_start();
            let expr_id = self.in_nested_group(|parser| parser.parse_expr_id_arena_only(arena))?;
            self.expect(
                TokenKindMatch::RParen,
                "expected `)` after typed command argument",
            );
            let end = self.previous_end();
            return Some(arena.typed_command_arg(expr_id, self.span(start, end)));
        }

        if matches!(
            self.current_tag(),
            TokenTag::PathString
                | TokenTag::GlobString
                | TokenTag::EnvString
                | TokenTag::PathFmtString
                | TokenTag::FmtString
        ) {
            let start = self.current_start();
            let expr_id =
                self.with_command_arg_expr(|parser| parser.parse_expr_id_arena_only(arena))?;
            return Some(arena.typed_command_arg(expr_id, self.span(start, self.previous_end())));
        }

        let start = self.current_start();
        let mut end = start;
        let mut first = true;
        let mut bare_text = String::new();
        arena.begin_word_parts();
        while self.is_word_part_start() {
            if !first && self.current_start() != end {
                break;
            }
            first = false;
            match self.current_tag() {
                TokenTag::String => {
                    let flags = self
                        .token_table
                        .string_flags_at(self.index)
                        .expect("command string has flags payload");
                    let span = self.current_span();
                    self.bump();
                    let mut search_from = span.start();
                    self.command_string_parts_arena_only(
                        arena,
                        span,
                        flags.raw_literal,
                        &mut search_from,
                    );
                    end = span.end();
                }
                TokenTag::DollarIdent => {
                    let name = self
                        .current_name()
                        .expect("dollar ident token has name payload");
                    let span = self.current_span();
                    self.bump();
                    let expr_id =
                        self.parse_dollar_command_interpolation_arena_only(name, span, arena);
                    end = self.previous_end();
                    arena.push_shorthand_word_part_expr(expr_id);
                }
                TokenTag::DollarLBrace => {
                    self.bump();
                    let expr_id =
                        self.in_nested_group(|parser| parser.parse_expr_id_arena_only(arena))?;
                    self.expect(TokenKindMatch::RBrace, "expected `}` after interpolation");
                    end = self.previous_end();
                    arena.push_interpolation_word_part_expr(expr_id);
                }
                _ => {
                    let span = self.current_span();
                    if self.current_tag() == TokenTag::Int
                        && crate::syntax::lexer::invalid_octal_spelling(self.span_text(span))
                    {
                        self.octal_word_parts.push(span);
                    }
                    bare_text.push_str(self.span_text(span));
                    arena.push_bare_word_part_source_span(span);
                    end = span.end();
                    self.bump();
                }
            }
        }

        if first {
            arena.discard_word_parts();
            self.diagnostic_here(
                "expected command argument",
                DiagnosticCode::ParseExpectedCommandArg,
            );
            return None;
        }

        if self.current_tag() == TokenTag::LParen && self.current_start() == end {
            let message = if bare_text.contains('.') {
                format!(
                    "command args cannot contain call expressions; try `${bare_text}()` or bind to a let first"
                )
            } else {
                format!(
                    "command args cannot contain call expressions; try `${bare_text}()` or wrap in `({bare_text} ...)`"
                )
            };
            let diag_span = self.span(start, end);
            let paren_start = self.current_start();
            self.bump();
            let mut depth = 1u32;
            while depth > 0 {
                match self.current_tag() {
                    TokenTag::LParen => depth += 1,
                    TokenTag::RParen => depth -= 1,
                    TokenTag::Eof => break,
                    _ => {}
                }
                self.bump();
            }
            let fix_span = self.span(start, self.previous_end());
            let call_text = self
                .source
                .get(paren_start..self.previous_end())
                .unwrap_or("()");
            let fix = format!("${bare_text}{call_text}");
            self.diagnostics.push(
                Diagnostic::new(Severity::Error, &message)
                    .with_code(DiagnosticCode::ParseCommandCallExpr)
                    .with_label(Label::primary(diag_span, &message))
                    .with_fix_hint(FixHint::replacement(fix_span, "use `$` shorthand", fix)),
            );
        }

        let span = self.span(start, end);
        let parts = arena.finish_word_parts();
        Some(arena.word_command_arg(parts, span))
    }

    pub(super) fn parse_dollar_command_interpolation_arena_only(
        &mut self,
        name: Name,
        span: Span,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> ExprId {
        let start = span.start();
        let mut expr_id = arena.push_ident_expr(name, span);
        let mut end = span.end();
        loop {
            if self.current_start() == end {
                if self.current_tag() == TokenTag::Dot {
                    if self.peek_start(1) != Some(self.current_end()) {
                        break;
                    }
                    let Some(name) = self.peek_label_name(1) else {
                        break;
                    };
                    self.bump();
                    self.bump();
                    end = self.previous_end();
                    let next_span = self.span(start, end);
                    expr_id = arena.push_field_expr(expr_id, name, next_span);
                    continue;
                }
                if self.current_tag() == TokenTag::LParen {
                    self.bump();
                    let args = self.parse_call_args_arena_only(arena);
                    self.expect(TokenKindMatch::RParen, "expected `)` after call arguments");
                    end = self.previous_end();
                    let next_span = self.span(start, end);
                    expr_id = arena.push_call_expr(expr_id, args, next_span);
                    continue;
                }
            }
            break;
        }
        expr_id
    }

    pub(super) fn parse_command_word_text(&mut self) -> Option<String> {
        let span = self.current_span();
        let text = match self.current_tag() {
            TokenTag::Minus
                if self.peek_tag(1) == Some(TokenTag::Minus)
                    && matches!(
                        self.peek_tag(2),
                        Some(TokenTag::Ident | TokenTag::ProcIdent)
                    ) =>
            {
                self.bump();
                self.bump();
                let name = self
                    .current_name()
                    .expect("capture mode option token has payload");
                self.bump();
                return Some(format!("--{name}"));
            }
            TokenTag::Ident | TokenTag::ProcIdent => self.span_text(span).to_string(),
            TokenTag::String => {
                let raw = self.quoted_content(span).to_string();
                if raw.contains('$') {
                    self.diagnostics.push(
                        Diagnostic::error("capture mode cannot be interpolated")
                            .with_code(DiagnosticCode::ParseCaptureModeInterpolation)
                            .with_label(Label::primary(span, "expected literal capture mode")),
                    );
                }
                self.decoded_quoted_text(span, false).to_string()
            }
            _ => {
                self.diagnostics.push(
                    Diagnostic::error("expected literal command word")
                        .with_code(DiagnosticCode::ParseExpectedWord)
                        .with_label(Label::primary(span, "expected word")),
                );
                return None;
            }
        };
        self.bump();
        Some(text)
    }

    /// Pushes this command-word string token's parts directly into the
    /// caller's already-open `begin_word_parts()` scope (a bare command word
    /// is built from a sequence of tokens — string, `$ident`, `${...}`,
    /// bare-text — all flattened into one word-parts list, not one list per
    /// token), so this does not manage its own begin/finish. `search_from`
    /// is threaded by the caller across that whole token sequence.
    pub(super) fn command_string_parts_arena_only(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        span: Span,
        raw_literal: bool,
        search_from: &mut usize,
    ) {
        let (chunks, mut diagnostics) = self.quoted_text_chunks(span, !raw_literal);
        let mut any_part = false;
        for chunk in chunks {
            match chunk {
                super::InterpolationChunk::Text { source, offset } => {
                    let text = if raw_literal {
                        Arc::from(source)
                    } else {
                        let (text, decode_diagnostics) =
                            decode_interpolation_text_for(self.source_id, source, span, offset);
                        diagnostics.extend(decode_diagnostics);
                        Arc::from(text)
                    };
                    any_part = true;
                    arena.push_quoted_word_part_text(&text, span, search_from, span.end());
                }
                super::InterpolationChunk::Expr { source, offset } => {
                    let (expr_id, parse_diagnostics) = parse_interpolation_expr_arena_only_for(
                        self.source_id,
                        source,
                        offset,
                        arena,
                    );
                    diagnostics.extend(parse_diagnostics);
                    if let Some(expr_id) = expr_id {
                        any_part = true;
                        if self.source[..offset].ends_with("${") {
                            arena.push_interpolation_word_part_expr(expr_id);
                        } else {
                            arena.push_shorthand_word_part_expr(expr_id);
                        }
                    }
                }
            }
        }
        self.diagnostics.extend(diagnostics);
        if !any_part {
            arena.push_quoted_word_part_text(&Arc::from(""), span, search_from, span.end());
        }
    }
}


/// The expression that a removed `cd WORD { }` command meant by its word, or
/// `None` when the word needs a hand rewrite (globs, tildes, backslashes,
/// splices, call chains).
fn scope_command_path_input(raw: &str) -> Option<String> {
    if raw.starts_with('(') {
        return Some(raw.to_string());
    }
    if starts_typed_literal(raw) {
        return Some(raw.to_string());
    }
    match scope_command_word(raw)? {
        ScopeWord::Text(_) if crate::syntax::node::parse_command_word_reference(raw).is_some() => {
            Some(raw.to_string())
        }
        ScopeWord::Text(text) => Some(format!("p\"{text}\"")),
        ScopeWord::Value(value) => Some(value),
        ScopeWord::Display(text) => Some(format!("fp\"{text}\"")),
    }
}

/// The record field value that a removed `env NAME=VALUE { }` assignment
/// meant by its value.
fn scope_command_env_value(raw: &str) -> Option<String> {
    if let Some(inner) = raw.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) {
        return Some(inner.to_string());
    }
    if starts_typed_literal(raw) {
        return Some(raw.to_string());
    }
    match scope_command_word(raw)? {
        ScopeWord::Text(text) => Some(format!("\"{text}\"")),
        ScopeWord::Value(value) => Some(value),
        ScopeWord::Display(text) => Some(format!("f\"{text}\"")),
    }
}

fn starts_typed_literal(raw: &str) -> bool {
    ["p\"", "fp\"", "f\""].iter().any(|prefix| raw.starts_with(prefix))
}

enum ScopeWord {
    Text(String),
    Value(String),
    Display(String),
}

fn scope_command_word(raw: &str) -> Option<ScopeWord> {
    let chars = raw.char_indices().collect::<Vec<_>>();
    let mut text = String::new();
    let mut display = String::new();
    let mut values = Vec::new();
    let mut quoted = false;
    let mut index = 0;
    while index < chars.len() {
        let (position, c) = chars[index];
        index += 1;
        match c {
            '"' => {
                quoted = !quoted;
                continue;
            }
            '\\' if quoted => {
                let (_, escaped) = *chars.get(index)?;
                index += 1;
                for piece in ['\\', escaped] {
                    text.push(piece);
                    display.push(piece);
                }
                continue;
            }
            '$' => {
                let rest = &raw[position + 1..];
                let (value, consumed) = if let Some(inner) = rest.strip_prefix('{') {
                    let close = inner.find('}')?;
                    (inner[..close].to_string(), close + 2)
                } else {
                    let mut end = 0;
                    let bytes = rest.as_bytes();
                    while end < bytes.len() {
                        let byte = bytes[end];
                        let continues = byte.is_ascii_alphanumeric()
                            || byte == b'_'
                            || (byte == b'.'
                                && end > 0
                                && bytes.get(end + 1).is_some_and(|next| next.is_ascii_alphabetic() || *next == b'_'));
                        if !continues {
                            break;
                        }
                        end += 1;
                    }
                    if end == 0 || rest.as_bytes()[0].is_ascii_digit() {
                        return None;
                    }
                    (rest[..end].to_string(), end)
                };
                while chars.get(index).is_some_and(|(at, _)| *at < position + 1 + consumed) {
                    index += 1;
                }
                display.push('{');
                display.push_str(&value);
                display.push('}');
                values.push(value);
                continue;
            }
            '{' | '}' => {
                text.push(c);
                display.push(c);
                display.push(c);
                continue;
            }
            _ if quoted => {}
            '*' | '?' | '[' | ']' | '~' | '\'' | '\\' | '(' | ')' | '<' | '>' | '|' | '&' | ';' | '`' => {
                return None;
            }
            _ => {}
        }
        text.push(c);
        display.push(c);
    }
    if quoted {
        return None;
    }
    if values.is_empty() {
        return Some(ScopeWord::Text(text));
    }
    if values.len() == 1 && display == format!("{{{}}}", values[0]) {
        return Some(ScopeWord::Value(values.remove(0)));
    }
    Some(ScopeWord::Display(display))
}
