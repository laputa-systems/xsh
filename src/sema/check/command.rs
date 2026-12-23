#![allow(clippy::single_call_fn)]

use super::{
    Checker, CoreCommand, Diagnostic, Effect, FixHint, Label, ModuleFnSig,
    Name, RunKind, Span, Type, UnaryOp, api_spec,
};
use crate::diagnostic::DiagnosticCode;
use crate::sema::schemes::ValueConversion;
use crate::syntax::arena::{
    ArenaCommand, ArenaCommandArg, ArenaCommandArgKind, ArenaEnvAssignment,
    ArenaEnvAssignmentValue, ArenaExprKind, ArenaProgram, ArenaRange, ArenaRedirection,
    ArenaRedirectionTarget, ArenaRunOption, ArenaRunSegment, ArenaRunTailOperand, ArenaWordPart,
    CommandStmtId, ExprId, RunFormId,
};
use crate::syntax::node::{CommandWordRefSegment, parse_command_word_reference};

pub(super) const PURE_COMMAND_NOTE: &str = "declare the function with `proc` to run commands in it, or return the failure as a `Result` and print it in the caller";

pub(super) fn command_ty_auto_propagates(ty: &Type) -> bool {
    ty.is_result_unit()
}

pub(super) fn run_capture_result_type_arena(arena: &ArenaProgram, run: RunFormId) -> Option<Type> {
    let run = arena.arena.run_form(run);
    let segment = arena.arena.run_segments(run.segments).first()?;
    Type::run_capture_result(segment.kind)
}

pub(super) fn standard_module_command_name(name: &str) -> Option<(&str, &str)> {
    let (module, api) = name.split_once('.')?;
    api_spec()
        .is_standard_module(module)
        .then_some((module, api))
}

fn is_bare_ident(text: &str) -> bool {
    if matches!(text, "true" | "false" | "null") {
        return false;
    }
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

pub(super) fn can_be_env_value(ty: &Type) -> bool {
    ty.can_be_env_value()
}

pub(super) fn valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

impl Checker {
    pub(super) fn require_value_conversion(&mut self, ty: &Type, conversion: ValueConversion, span: Span) -> bool {
        if matches!(ty, Type::Unknown | Type::Invalid) { return true; }
        if conversion == ValueConversion::Display && matches!(ty, Type::Tag(name) if self.wire_enums.mappings.contains_key(name)) { return true; }
        match self.type_constraints.require_conversion(ty, conversion, span) {
            Ok(()) => true,
            Err(crate::sema::constraints::ConversionConstraintError::Invalid { .. }) => false,
            Err(error) => {
                let (message, code) = match error {
                    crate::sema::constraints::ConversionConstraintError::Resolution(crate::sema::constraints::ConstraintResolutionError::ForeignVariable) => ("conversion operand belongs to another inference problem", DiagnosticCode::CheckLocalInference),
                    crate::sema::constraints::ConversionConstraintError::Resolution(crate::sema::constraints::ConstraintResolutionError::TypeDepth) => ("conversion operand exceeds the supported nesting depth", DiagnosticCode::CheckLocalInference),
                    crate::sema::constraints::ConversionConstraintError::Resolution(crate::sema::constraints::ConstraintResolutionError::TypeSize) => ("conversion operand exceeds the supported size", DiagnosticCode::CheckTypeSize),
                    crate::sema::constraints::ConversionConstraintError::Incompatible => ("value conversion requirements have no common input type", DiagnosticCode::CheckLocalInference),
                    crate::sema::constraints::ConversionConstraintError::Invalid { .. } => unreachable!(),
                };
                self.error(span, message, code);
                true
            }
        }
    }
    fn record_command_binding_site(&mut self, name: Name, span: Span) {
        let id = self.lookup(name).and_then(|binding| binding.id);
        if let Some(id) = id {
            self.resolved_command_sites.entry((span, name)).or_insert(id);
        }
    }

    pub(super) fn check_command_word_reference(&mut self, text: &str, span: Span) -> Option<Type> {
        let (root, segments) = parse_command_word_reference(text)?;
        let name = Name::intern(root);
        self.record_command_binding_site(name, span);
        let mut ty = match self.lookup_value_binding_at(name, span) {
            super::ValueBindingLookup::Found(binding) => binding.ty.clone(),
            super::ValueBindingLookup::Missing => {
                return Some(self.report_missing_identifier(name, span));
            }
            super::ValueBindingLookup::NoSite => return None,
        };
        for segment in segments {
            ty = match segment {
                CommandWordRefSegment::Field(name) => {
                    self.field_type_for_value(ty, &name.as_str(), span)
                }
                CommandWordRefSegment::Index(_) => self.index_type_for_value(ty, span),
            };
        }
        Some(ty)
    }

    pub(super) fn field_type_for_value(&mut self, base_ty: Type, name: &str, span: Span) -> Type {
        if matches!(base_ty, Type::Union(_)) && self.reject_unnarrowed_union(&base_ty, &format!("reading `.{name}`"), span) {
            return Type::Unknown;
        }
        match base_ty {
            Type::Record(fields) => fields
                .get(&Name::intern(name))
                .cloned()
                .unwrap_or(Type::Unknown),
            Type::Status => match name {
                "ok" | "success" => Type::Bool,
                "kind" => Type::Str,
                "code" | "exit_code" => Type::Int,
                "signal" => Type::Optional(Box::new(Type::Str)),
                "message" => Type::Str,
                _ => {
                    self.error(
                        span,
                        "unknown Status field",
                        DiagnosticCode::CheckUnknownField,
                    );
                    Type::Unknown
                }
            },
            Type::Any => {
                self.reject_dynamic_use("a field receiver", None, span);
                Type::Unknown
            }
            Type::Unknown => Type::Unknown,
            Type::Optional(inner) => self.optional_field_error(&inner, name, span),
            receiver @ Type::Result(_, _) => {
                self.report_field_access_on_result(&receiver, None, None, None, span);
                Type::Unknown
            }
            _ => {
                self.error(
                    span,
                    "field access requires a record-like value",
                    DiagnosticCode::CheckFieldAccess,
                );
                Type::Unknown
            }
        }
    }

    pub(super) fn index_type_for_value(&mut self, base_ty: Type, span: Span) -> Type {
        if self.reject_unnarrowed_union(&base_ty, "indexing", span) {
            return Type::Unknown;
        }
        match base_ty.into_unvalidated() {
            Type::List(item) => *item,
            Type::Any => {
                self.reject_dynamic_use("an index receiver", None, span);
                Type::Unknown
            }
            Type::Record(_) | Type::Unknown => Type::Unknown,
            Type::Optional(inner) => self.optional_index_error(&inner, span),
            other => self.unsupported_index_error(&other, span),
        }
    }

    pub(super) fn expect_command_value_conversion(
        &mut self,
        expected: &Type,
        actual: &Type,
        span: Span,
    ) {
        if actual.matches_expected(expected) {
            return;
        }
        if matches!(actual, Type::Str)
            && matches!(expected, Type::Path | Type::Int | Type::Bool | Type::Str)
        {
            return;
        }
        self.expect_type(expected, actual, span);
    }

    /// Command words, argv items, and printed values convert only known
    /// scalars; an `Any` must be validated first. Reports and returns `true`
    /// for an `Any`.
    pub(super) fn reject_dynamic_word(&mut self, ty: &Type, span: Span) -> bool {
        let ty = ty.unvalidated();
        let dynamic = *ty == Type::Any || matches!(ty, Type::List(item) if **item == Type::Any);
        if dynamic {
            self.reject_dynamic_use("a command word or printed value", None, span);
        }
        dynamic
    }

    pub(super) fn check_external_splice_type(&mut self, ty: &Type, span: Span, field_path: Option<(Span, &str)>) {
        if self.reject_dynamic_word(ty, span) {
            return;
        }
        if self.require_value_conversion(ty, ValueConversion::ArgvList, span) { return; }
        match (ty.unvalidated(), field_path) {
            (Type::List(_), _) => self.error(span, "splice item cannot convert to argv", DiagnosticCode::CheckArgvConversion),
            (Type::Record(_) | Type::ErasedRecord, Some((path_span, path))) => {
                let field = path.rsplit('.').next().unwrap_or(path);
                let message = "`@` splices a bound name, not a field path";
                self.diagnostics.push(
                    Diagnostic::error(message)
                        .with_code(DiagnosticCode::CheckSpliceTarget)
                        .with_label(Label::primary(path_span, message))
                        .with_fix_hint(FixHint::new(format!("bind it first: `let {field} = {path}`, then `@{field}`"))),
                );
            }
            _ => self.error(span, "`@` splices require List values", DiagnosticCode::CheckSpliceTarget),
        }
    }
}

/// The `.field` chain written directly after an `@name` splice in the same
/// word, as the span and text of the whole `name.field` path.
fn splice_field_path<'a>(source: &'a str, splice: Span) -> Option<(Span, &'a str)> {
    let range = splice.range();
    let rest = source.get(range.end..)?;
    let mut len = 0;
    while let Some(tail) = rest[len..].strip_prefix('.') {
        let ident = tail
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(tail.len());
        if ident == 0 || tail.starts_with(|c: char| c.is_ascii_digit()) {
            break;
        }
        len += 1 + ident;
    }
    if len == 0 {
        return None;
    }
    let path = source.get(range.start + 1..range.end + len)?;
    Some((Span::new(splice.source_id, range.start, range.end + len), path))
}

/// Arena-native mirror of every function above, operating on the arena's
/// command representation (`ArenaCommand`/`ArenaCommandArg`/`ArenaRunForm`)
/// instead of the old recursive AST's. `field_type_for_value`/
/// `index_type_for_value`/`expect_command_value_conversion` are pure
/// `Type`-level and reused unchanged; `command_ty_auto_propagates`/
/// `module_sig_is_command_callable`/`standard_module_command_name`/
/// `is_bare_ident`/`valid_env_name` are pure `Type`/`str`-level and reused
/// unchanged too.
impl Checker {
    pub(super) fn check_command_stmt_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        id: CommandStmtId,
    ) {
        let stmt = arena.arena.command_stmt(id);
        let span = arena.arena.span(stmt.span);
        if let ArenaCommand::Proc { name, args } = stmt.command
            && args.is_empty()
            && !self.procs.contains_key(&name)
            && !self
                .options
                .interactive_commands
                .is_some_and(|is_command| is_command(name.as_str().as_str()))
        {
            self.record_command_binding_site(name, span);
            if matches!(
                self.lookup_value_binding_at(name, span),
                super::ValueBindingLookup::Found(binding) if binding.ty == Type::Bool
            ) {
                self.reject_bool_statement(source, &Type::Bool, span);
                return;
            }
        }
        if self.boundary.in_pure {
            self.error_with_note(
                span,
                "commands are not allowed in pure functions",
                DiagnosticCode::CheckPureCommand,
                PURE_COMMAND_NOTE,
            );
        }
        let ty = self.check_command_arena(arena, source, &stmt.command, span);
        let propagates = stmt.propagate
            || command_ty_auto_propagates(&ty)
            || command_stmt_asserts_success_arena(arena, &stmt.command);
        if propagates {
            self.propagating_statements.insert(span);
        } else {
            self.propagating_statements.remove(&span);
        }
        if command_stmt_asserts_success_arena(arena, &stmt.command) {
            self.record_statement_error(
                &Type::Result(Box::new(Type::Unit), Box::new(Type::ProcessError)),
                span,
            );
            return;
        }
        let value_ty = if stmt.propagate || command_ty_auto_propagates(&ty) {
            self.check_propagation(&ty, span)
        } else {
            ty
        };
        // `run.status` discards its status in statement position. Only a run
        // form is also valid as a `let` initializer, so only it gets the
        // mechanical discard.
        if value_ty != Type::Status {
            self.reject_discarded_value(
                &value_ty,
                span,
                span,
                matches!(stmt.command, ArenaCommand::Run(_)),
                None,
            );
        }
    }

    pub(super) fn check_command_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        command: &ArenaCommand,
        span: Span,
    ) -> Type {
        match command {
            ArenaCommand::Proc { name, args } => {
                self.check_proc_command_arena(arena, source, &name.as_str(), *args, span)
            }
            ArenaCommand::Core { name, args } => {
                self.check_core_command_arena(arena, source, *name, *args)
            }
            ArenaCommand::Run(run_id) => {
                self.record_required_effect(Effect::Process, span);
                let run_span = arena.arena.span(arena.arena.run_form(*run_id).span);
                self.check_required_effect_clause(
                    Effect::Process,
                    run_span,
                    "`run` requires the `process` effect",
                    "`run`",
                );
                self.check_effect_not_excluded(
                    &Effect::Process,
                    run_span,
                    "`run`",
                );
                self.check_run_arena(arena, source, *run_id)
            }
        }
    }

    pub(super) fn check_tail_bare_ident_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        name: Name,
        statement: crate::syntax::arena::StmtId,
        span: Span,
    ) -> Type {
        if name == "_" {
            self.error(
                span,
                "`_` is only a whole argument placeholder in an immediate value pipeline call",
                DiagnosticCode::CheckPipelineHole,
            );
            return Type::Invalid;
        }

        if let Some(expr) = self
            .resolved_bindings
            .tails
            .get(&statement)
            .copied()
            .and_then(|binding| self.prepared_constants.binding_values.get(&binding))
            && let Some(ty) = self.prepared_constants.types.get(expr)
        {
            let ty = ty.clone();
            self.record_expr_type(span, ty.clone());
            return ty;
        }
        let binding = match self.lookup_value_binding_for_tail(name, statement) {
            super::ValueBindingLookup::Found(binding) => Some(binding),
            super::ValueBindingLookup::Missing => {
                return self.report_missing_identifier(name, span);
            }
            super::ValueBindingLookup::NoSite => None,
        };
        if let Some(binding) = binding {
            let id = binding.id;
            let ty = binding.ty.clone();
            let guard = self.scopes.iter().rev().find_map(|scope| scope.get(&name)
                .filter(|binding| binding.id == id).map(|_| scope.guard)).flatten();
            if let Some(guard) = guard
                && let Err(error) = self.type_constraints.note_guard_view_read(guard, &ty)
            {
                self.error(span, &format!("guarded view read is invalid: {error:?}"), DiagnosticCode::CheckLocalInference);
                return Type::Invalid;
            }
            return ty;
        }
        if self.procs.contains_key(&name) {
            if self.boundary.in_pure {
                self.error_with_note(
                    span,
                    "commands are not allowed in pure functions",
                    DiagnosticCode::CheckPureCommand,
                    PURE_COMMAND_NOTE,
                );
            }
            return self.check_proc_command_arena(
                arena,
                source,
                &name.as_str(),
                ArenaRange::default(),
                span,
            );
        }
        if self
            .tag_variants
            .get(&name)
            .is_some_and(|info| info.field_count == 0)
        {
            return self.lookup_expr_ident(name, span);
        }
        self.check_proc_command_arena(arena, source, &name.as_str(), ArenaRange::default(), span)
    }

    pub(super) fn check_proc_command_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        name: &str,
        args: ArenaRange,
        span: Span,
    ) -> Type {
        // Like command-word references, a command prefix is resolved in the
        // current lexical scope. The two intrinsic error calls stay reserved.
        if let Some((module, api)) = standard_module_command_name(name)
            && (matches!((module, api), ("error", "fail" | "failure"))
                || self.lookup(Name::intern(module)).is_none())
        {
            return self.reject_module_command_syntax(arena, source, module, api, args, span);
        }
        if self
            .options
            .interactive_commands
            .is_some_and(|is_command| is_command(name))
        {
            for arg in arena.arena.command_args(args) {
                self.check_command_arg_arena(arena, source, arg, None);
            }
            return Type::Int;
        }
        let interned = Name::intern(name);
        if self.pures.contains_key(&interned) {
            self.error(
                span,
                "pure functions cannot be called with command syntax",
                DiagnosticCode::CheckCommandPure,
            );
            return Type::Unknown;
        }
        if self.procs.contains_key(&interned) {
            self.error(
                span,
                "procs must be called with expression-call syntax",
                DiagnosticCode::CheckProcCommandSyntax,
            );
            return Type::Unknown;
        }
        self.report_unresolved_proc_command(name, span);
        Type::Unknown
    }

    /// A command statement names a core command, a standard API, or `run`.
    /// Shell builtins are the usual unresolved names, so they get the XSH
    /// spelling; anything else is most likely an external program. The
    /// `print` fix is not auto-applied, since `echo` flags differ.
    fn report_unresolved_proc_command(&mut self, name: &str, span: Span) {
        let name_span = Span::new(
            span.source_id,
            span.start(),
            (span.start() + name.len()).min(span.end()),
        );
        let mut diagnostic = Diagnostic::error(format!("unresolved proc command `{name}`"))
            .with_code(DiagnosticCode::CheckUnresolvedProcCommand)
            .with_label(Label::primary(span, "unresolved proc command"));
        diagnostic = match name {
            "echo" | "printf" => diagnostic
                .with_note(format!("print text with `print`, or run the external program with `run {name} ...`"))
                .with_fix_hint(FixHint::replacement(name_span, "use `print`", "print").dangerous()),
            "source" | "." => diagnostic
                .with_note("XSH does not source shell scripts; import an XSH module with `use`, or run a shell script with `run sh FILE`"),
            "set" | "unset" | "declare" | "typeset" | "readonly" | "local" => diagnostic
                .with_note("declare variables with `let` or `var`; set a child's environment with `env ({NAME: value}) { ... }`"),
            "env" => diagnostic
                .with_note("an `env` scope needs an overlay and a block: `env ({NAME: value}) { ... }`; for one command write `run NAME=value COMMAND`"),
            _ => diagnostic.with_note(format!("XSH never looks up commands on PATH implicitly; run an external program with `run {name} ...`")),
        };
        self.diagnostics.push(diagnostic);
    }

    /// Conversion errors name the type that cannot convert. A Unit value is
    /// almost always a statement-like call interpolated by mistake.
    pub(super) fn report_conversion(
        &mut self,
        span: Span,
        ty: &Type,
        failure: &str,
        code: DiagnosticCode,
    ) {
        // A union converts only when every member does, and then it never
        // reaches here; otherwise the member decides, so it is narrowed first.
        if self.reject_unnarrowed_union(ty, "this conversion", span) {
            return;
        }
        let mut diagnostic = Diagnostic::error(format!("value of type `{ty}` {failure}"))
            .with_code(code)
            .with_label(Label::primary(span, format!("this value is `{ty}`")));
        let note = match ty {
            Type::Unit => Some("this expression produces no value; run it as its own statement"),
            Type::Digest => Some("write the digest as text with `.hex()` or `.base64()`"),
            Type::Status => Some("show `.ok`, or the code a shell reports with `.shell_code()?`"),
            _ => None,
        };
        if let Some(note) = note {
            diagnostic = diagnostic.with_note(note);
        }
        self.diagnostics.push(diagnostic);
    }

    fn reject_module_command_syntax(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        module: &str,
        name: &str,
        args: ArenaRange,
        span: Span,
    ) -> Type {
        let Some(module_sig) = api_spec().module(module) else {
            self.error(span, "unknown module", DiagnosticCode::CheckUnknownModule);
            return Type::Unknown;
        };
        let Some(overloads) = module_sig.function_overloads(name) else {
            if module == "fs" && super::removed_fs::is_removed_fs_function(name) {
                self.report_removed_fs_command(name, span);
                return Type::Unknown;
            }
            self.report_unknown_module_api(module, name, span);
            return Type::Unknown;
        };
        let rewrite = module_call_rewrite(arena, source, module, name, arena.arena.command_args(args), overloads);
        self.diagnostics.push(
            Diagnostic::error(format!("`{module}.{name}` is an expression call, not a command"))
                .with_code(DiagnosticCode::CheckModuleCommandSyntax)
                .with_label(Label::primary(span, "standard APIs are not called in command style"))
                .with_note(format!("write `{rewrite}`")),
        );
        Type::Unknown
    }

    pub(super) fn check_core_command_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        name: CoreCommand,
        args: ArenaRange,
    ) -> Type {
        match name {
            CoreCommand::Print | CoreCommand::Eprint => {
                for arg in arena.arena.command_args(args) {
                    if let ArenaCommandArgKind::Word(parts) = &arg.kind {
                        let word_list: Vec<ArenaWordPart> =
                            arena.arena.word_parts(*parts).collect();
                        if word_list
                            .iter()
                            .any(|p| !matches!(p, ArenaWordPart::Bare(_)))
                        {
                            self.check_command_arg_arena_print_tail(arena, source, arg);
                            continue;
                        }
                        let arg_span = arena.arena.span(arg.span);
                        let word_text =
                            word_parts_text_arena(arena, arg_span.source_id, source, &word_list);
                        if word_text.is_empty() {
                            self.check_command_arg_arena_print_tail(arena, source, arg);
                            continue;
                        }
                        let name_resolves = is_bare_ident(&word_text)
                            && self.lookup(Name::intern(&word_text)).is_some();
                        let is_hyphenated = word_text.contains('-')
                            && word_text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                            && word_text
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                        let mut skip = !is_bare_ident(&word_text)
                            && !word_text.contains('.')
                            && !word_text.contains('[')
                            && !is_hyphenated;
                        if matches!(word_text.as_str(), "true" | "false" | "null") {
                            skip = true;
                        }
                        if !skip {
                            if name_resolves {
                                self.diagnostics.push(
                                    Diagnostic::error(
                                        "bare identifiers in print are ambiguous; use `$ident` to dereference or `\"text\"` for a literal",
                                    )
                                    .with_code(DiagnosticCode::CheckBarePrintIdent)
                                    .with_label(Label::primary(
                                        arg_span,
                                        "bare identifiers in print are ambiguous; use `$ident` to dereference or `\"text\"` for a literal",
                                    ))
                                    .with_fix_hint(FixHint::replacement(
                                        arg_span,
                                        "use `$` shorthand",
                                        format!("${word_text}"),
                                    )),
                                );
                            } else if is_hyphenated {
                                self.diagnostics.push(
                                    Diagnostic::error(
                                        "bare words in print should be quoted string literals",
                                    )
                                    .with_code(DiagnosticCode::CheckBarePrintIdent)
                                    .with_label(Label::primary(
                                        arg_span,
                                        "hyphenated bare words in print are ambiguous; use `\"text\"` for a literal",
                                    ))
                                    .with_fix_hint(FixHint::replacement(
                                        arg_span,
                                        "quote as string literal",
                                        format!("\"{word_text}\""),
                                    )),
                                );
                            } else if word_text.contains('.') || word_text.contains('[') {
                                let fix = if word_text.contains('[') {
                                    format!("${{{word_text}}}")
                                } else {
                                    format!("${word_text}")
                                };
                                self.diagnostics.push(
                                    Diagnostic::error(
                                        "field access and indexing in print require `$`; use `$ident.field` or `${expr}`",
                                    )
                                    .with_code(DiagnosticCode::CheckBarePrintIdent)
                                    .with_label(Label::primary(
                                        arg_span,
                                        "field access and indexing in print require `$`; use `$ident.field` or `${expr}`",
                                    ))
                                    .with_fix_hint(FixHint::replacement(
                                        arg_span,
                                        "use `$` shorthand",
                                        fix,
                                    )),
                                );
                            }
                        }
                        self.check_command_arg_arena_print_tail(arena, source, arg);
                        continue;
                    }
                    self.check_command_arg_arena_print_tail(arena, source, arg);
                }
                Type::core_command_result(name)
            }
        }
    }

    /// Runs the plain "check the arg, flag non-displayable types" tail
    /// shared by every branch of the `Print`/`Eprint` arm above.
    fn check_command_arg_arena_print_tail(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        arg: &ArenaCommandArg,
    ) {
        let ty = self.check_command_arg_arena(arena, source, arg, None);
        if self.reject_dynamic_word(&ty, arena.arena.span(arg.span)) {
        } else if !self.require_value_conversion(&ty, ValueConversion::Display, arena.arena.span(arg.span)) {
            let arg_span = arena.arena.span(arg.span);
            self.report_conversion(
                arg_span,
                &ty,
                "cannot be displayed by print",
                DiagnosticCode::CheckDisplayConversion,
            );
        }
    }

    pub(super) fn check_run_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        run_id: RunFormId,
    ) -> Type {
        let run = arena.arena.run_form(run_id);
        let run_span = arena.arena.span(run.span);
        let segments = arena.arena.run_segments(run.segments);
        if segments.is_empty() {
            return Type::Unknown;
        }
        for segment in segments {
            self.check_run_segment_arena(arena, source, segment);
        }
        let is_pipeline = segments.len() > 1;
        if segments.iter().skip(1).any(|segment| {
            arena.arena.run_tail_operands(segment.tail).iter().any(|operand| {
                matches!(operand, ArenaRunTailOperand::Redirection(id) if matches!(
                    arena.arena.redirection(*id).kind,
                    crate::syntax::node::RedirectionKind::StdinRead
                        | crate::syntax::node::RedirectionKind::StdinDup
                ))
            })
        }) {
            self.error(
                run_span,
                "stdin redirection is only valid on the first byte pipeline segment",
                DiagnosticCode::CheckPipelineStdin,
            );
        }
        if is_pipeline {
            // The head segment chooses the form for the whole pipeline: a
            // capture head captures the last segment's stdout, so every later
            // segment is plain `run`.
            let head = segments[0].kind;
            let message = if matches!(head, RunKind::StreamText | RunKind::StreamBytes) {
                Some("byte pipelines cannot use `run.stream`")
            } else if matches!(head, RunKind::Plain | RunKind::Status) {
                segments
                    .iter()
                    .skip(1)
                    .any(|segment| !matches!(segment.kind, RunKind::Plain | RunKind::Status))
                    .then_some("only the first byte pipeline segment may choose a capture form")
            } else {
                segments
                    .iter()
                    .skip(1)
                    .any(|segment| segment.kind != RunKind::Plain)
                    .then_some("segments after a capturing pipeline head must be plain `run`")
            };
            if let Some(message) = message {
                self.error(run_span, message, DiagnosticCode::CheckPipelineCapture);
            }
        }
        if is_pipeline
            && segments
                .iter()
                .skip(1)
                .any(|segment| {
                    arena.arena.run_options(segment.options).iter().any(|option| {
                        option.kind == crate::syntax::grammar::RunOption::CpuMax
                    })
                })
        {
            self.error(
                run_span,
                "`--cpumax` is only valid on the first byte pipeline segment",
                DiagnosticCode::CheckPipelineCpumax,
            );
        }
        let options = || segments.iter().flat_map(|segment| arena.arena.run_options(segment.options));
        let status_head = matches!(segments[0].kind, RunKind::Plain | RunKind::Status);
        let redirections = || {
            segments.iter().flat_map(|segment| arena.arena.run_tail_operands(segment.tail)).filter_map(|operand| match operand {
                ArenaRunTailOperand::Redirection(id) => Some(arena.arena.redirection(*id)),
                ArenaRunTailOperand::Argument(_) => None,
            })
        };
        if status_head && !run.captured {
            // A status form fails with its `RunError` when its timeout
            // expires or a redirection cannot open its file or descriptor.
            let timeouts = options()
                .filter(|option| option.kind == crate::syntax::grammar::RunOption::Timeout)
                .map(|option| (arena.arena.expr_span(option.value), "a status form's process timeout"));
            let redirects = redirections().map(|redirection| (arena.arena.span(redirection.span), "a status form's redirection"));
            for (span, reason) in timeouts.chain(redirects) {
                self.record_run_completion_error(span, reason);
            }
        }
        match segments[0].kind {
            RunKind::Plain | RunKind::Status => {
                if run.propagate {
                    self.check_propagation(
                        &Type::run_statement_result(),
                        run_span,
                    )
                } else if run.captured && (options().any(|option| matches!(option.kind,
                    crate::syntax::grammar::RunOption::Accept | crate::syntax::grammar::RunOption::Timeout))
                    || redirections().next().is_some())
                {
                    Type::run_statement_result()
                } else {
                    Type::Status
                }
            }
            RunKind::CaptureText
            | RunKind::CaptureBytes
            | RunKind::CaptureTextRecord
            | RunKind::CaptureBytesRecord
            | RunKind::StreamText
            | RunKind::StreamBytes => {
                let result =
                    run_capture_result_type_arena(arena, run_id).expect("capture run kind");
                if run.propagate {
                    let reported = self.diagnostics.len();
                    let deferred = self.deferred_effect_checks.len();
                    let value = self.check_propagation(&result, run_span);
                    // The propagation is the form's own, with no `?` to
                    // point at, so its diagnostics say where it comes from.
                    if !run.propagation_written {
                        let note = "a capturing run form propagates a failed command as `?` does; write `try run...` to keep the failure as a value";
                        if self.defer_effect_diagnostics {
                            self.add_deferred_required_effect_note(
                                deferred,
                                run_span,
                                note.into(),
                            );
                        } else {
                            for diagnostic in &mut self.diagnostics[reported..] {
                                diagnostic.notes.push(note.into());
                            }
                        }
                    }
                    value
                } else {
                    result
                }
            }
        }
    }

    pub(super) fn check_run_segment_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        segment: &ArenaRunSegment,
    ) {
        for option in arena.arena.run_options(segment.options) {
            self.check_run_option_arena(arena, source, option);
        }
        for assignment in arena.arena.env_assignments(segment.env) {
            self.check_env_assignment_arena(arena, source, assignment);
        }
        if let ArenaCommandArgKind::SpliceExpr(list) = segment.target.kind
            && let ArenaExprKind::List(items) = arena.arena.expr_kind(list)
            && items.is_empty()
        {
            self.error(
                arena.arena.span(segment.target.span),
                "spliced command is empty: its first element names the program to run",
                DiagnosticCode::CheckRunTarget,
            );
        } else {
            self.check_external_arg_arena(arena, source, &segment.target);
            let vector = match segment.target.kind {
                ArenaCommandArgKind::SpliceExpr(list) => {
                    self.expr_types.get_expr(arena, list).cloned()
                }
                ArenaCommandArgKind::SpliceName(name) => self
                    .lookup_value_binding_at(name, arena.arena.span(segment.target.span))
                    .binding()
                    .and_then(|binding| self.type_constraints.resolve(&binding.ty).ok()),
                ArenaCommandArgKind::Word(_) | ArenaCommandArgKind::Typed(_) => None,
            };
            if let Some(vector @ Type::List(_)) = vector {
                self.unvalidated_command_vectors
                    .insert(arena.arena.span(segment.target.span), vector);
            }
        }
        let tail = arena.arena.run_tail_operands(segment.tail);
        let stdin_sources = tail.iter().filter(|operand| {
            matches!(operand, ArenaRunTailOperand::Redirection(id) if matches!(
                arena.arena.redirection(*id).kind,
                crate::syntax::node::RedirectionKind::StdinRead
                    | crate::syntax::node::RedirectionKind::StdinDup
            ))
        }).count();
        let mut bytes_input = false;
        for operand in tail {
            match operand {
                ArenaRunTailOperand::Argument(id) => {
                    let arg = arena.arena.command_arg(*id);
                    self.check_external_arg_arena(arena, source, arg);
                }
                ArenaRunTailOperand::Redirection(id) => {
                    let redirection = arena.arena.redirection(*id);
                    bytes_input |= self.check_redirection_arena(arena, source, redirection);
                }
            }
        }
        if bytes_input && stdin_sources > 1 {
            self.error(
                arena.arena.span(segment.span),
                "Bytes input cannot compete with another stdin source",
                DiagnosticCode::CheckStdinSource,
            );
        }
    }

    fn check_run_option_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        option: &ArenaRunOption,
    ) {
        use crate::syntax::grammar::RunOption;
        let expression = option.value;
        match option.kind {
            RunOption::Timeout => {
                let ty = self.check_expr_arena(arena, source, expression, Some(&Type::Duration));
                let span = arena.arena.expr_span(expression);
                self.expect_type(&Type::Duration, &ty, span);
            }
            RunOption::CpuMax => {
                let ty = self.check_expr_arena(arena, source, expression, Some(&Type::Int));
                let span = arena.arena.expr_span(expression);
                self.expect_type(&Type::Int, &ty, span);
                self.check_static_positive_int_arena(
                    arena,
                    expression,
                    "`--cpumax` must be positive",
                    DiagnosticCode::CheckCpumax,
                );
            }
            RunOption::Accept => {
                let expected = Type::List(Box::new(Type::Int));
                let actual = self.check_expr_arena(arena, source, expression, Some(&expected));
                let span = arena.arena.expr_span(expression);
                self.expect_type(&expected, &actual, span);
                self.record_run_completion_error(span, "explicit process completion validation");
                self.check_static_accepted_exit_codes(arena, expression);
            }
        }
    }

    /// Validates bounded literal policies. Dynamic values use the earlier
    /// run-option conversion boundary before a child starts.
    pub(super) fn check_static_accepted_exit_codes(&mut self, arena: &ArenaProgram, expr: ExprId) {
        let Some(crate::sema::constants::LiteralConstant::List(items)) =
            crate::sema::constants::LiteralConstant::analyze(
                &arena.arena,
                expr,
                &rustc_hash::FxHashMap::default(),
            )
        else {
            return;
        };
        let codes = items
            .iter()
            .map(|item| match item {
                crate::sema::constants::LiteralConstant::Int(value) => Some(*value),
                _ => None,
            })
            .collect::<Option<Vec<_>>>();
        if let Some(codes) = codes
            && let Err(error) = crate::runtime::process::AcceptedExitCodes::new(&codes)
        {
            self.error(
                arena.arena.expr_span(expr),
                &error.message,
                DiagnosticCode::CheckAcceptPolicy,
            );
        }
    }

    fn check_static_positive_int_arena(
        &mut self,
        arena: &ArenaProgram,
        expr_id: ExprId,
        message: &str,
        code: DiagnosticCode,
    ) {
        let expr = arena.arena.expr(expr_id);
        match &expr.kind {
            ArenaExprKind::Int(value_id)
                if arena
                    .arena
                    .int_literal(*value_id)
                    .value()
                    .is_some_and(|value| value <= 0) =>
            {
                self.error(expr.span, message, code);
            }
            ArenaExprKind::Unary {
                op: UnaryOp::Neg,
                expr: inner,
            } if matches!(arena.arena.expr_kind(*inner), ArenaExprKind::Int(_)) => {
                self.error(expr.span, message, code);
            }
            _ => {}
        }
    }

    pub(super) fn check_env_assignment_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        assignment: &ArenaEnvAssignment,
    ) {
        let assignment_span = arena.arena.span(assignment.span);
        if !valid_env_name(&assignment.name.as_str()) {
            self.error(
                assignment_span,
                "environment names must be identifiers",
                DiagnosticCode::CheckEnvName,
            );
        }
        match &assignment.value {
            ArenaEnvAssignmentValue::CommandArg(arg) => {
                if matches!(
                    arg.kind,
                    ArenaCommandArgKind::SpliceName(_) | ArenaCommandArgKind::SpliceExpr(_)
                ) {
                    let arg_span = arena.arena.span(arg.span);
                    self.error(
                        arg_span,
                        "environment values must be one value",
                        DiagnosticCode::CheckEnvValue,
                    );
                    return;
                }
                // `NAME=(expr)` is one value, so a path list is a search
                // path here; every other type keeps the argument rule and
                // its diagnostic.
                if let ArenaCommandArgKind::Typed(expr_id) = arg.kind {
                    let ty = self.check_expr_arena(arena, source, expr_id, None);
                    let expr_span = arena.arena.expr_span(expr_id);
                    if !self.reject_dynamic_word(&ty, expr_span)
                        && !can_be_env_value(&ty)
                        && !matches!(ty, Type::Unknown)
                    {
                        self.report_conversion(
                            expr_span,
                            &ty,
                            "cannot be a command argument",
                            DiagnosticCode::CheckArgvConversion,
                        );
                    }
                    return;
                }
                self.check_external_arg_arena(arena, source, arg);
            }
            ArenaEnvAssignmentValue::Expr(expr_id) => {
                let ty = self.check_expr_arena(arena, source, *expr_id, None);
                if self.reject_dynamic_word(&ty, arena.arena.expr_span(*expr_id)) {
                } else if !can_be_env_value(&ty) && !matches!(ty, Type::Unknown) {
                    let expr_span = arena.arena.expr_span(*expr_id);
                    self.error(
                        expr_span,
                        "environment value cannot convert to one value",
                        DiagnosticCode::CheckEnvValue,
                    );
                }
            }
        }
    }

    pub(super) fn check_redirection_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        redirection: &ArenaRedirection,
    ) -> bool {
        match &redirection.target {
            ArenaRedirectionTarget::Path(arg) => {
                let ty = self.check_command_arg_arena(arena, source, arg, None);
                let arg_span = arena.arena.span(arg.span);
                if redirection.kind != crate::syntax::node::RedirectionKind::StdinRead
                    || ty != Type::Bytes
                {
                    self.expect_command_value_conversion(&Type::Path, &ty, arg_span);
                }
                ty == Type::Bytes
                    && redirection.kind == crate::syntax::node::RedirectionKind::StdinRead
            }
            ArenaRedirectionTarget::Fd(arg) => {
                let ty = self.check_command_arg_arena(arena, source, arg, None);
                let arg_span = arena.arena.span(arg.span);
                self.expect_command_value_conversion(&Type::Int, &ty, arg_span);
                false
            }
        }
    }

    pub(super) fn check_command_arg_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        arg: &ArenaCommandArg,
        expected: Option<&Type>,
    ) -> Type {
        let arg_span = arena.arena.span(arg.span);
        match &arg.kind {
            ArenaCommandArgKind::Word(parts) => {
                let word_list: Vec<ArenaWordPart> = arena.arena.word_parts(*parts).collect();
                if let Some(text) =
                    bare_command_word_parts_arena(arena, arg_span.source_id, source, &word_list)
                    && let Some((root, _)) = parse_command_word_reference(&text)
                {
                    self.record_command_binding_site(Name::intern(root), arg_span);
                }
                if let Some(expected) = expected
                    && let Some(text) = bare_command_word_parts_arena(
                        arena,
                        arg_span.source_id,
                        source,
                        &word_list,
                    )
                    && let Some(ty) = self.check_command_word_reference(&text, arg_span)
                {
                    self.expect_command_value_conversion(expected, &ty, arg_span);
                    return expected.clone();
                }
                if let [ArenaWordPart::Interpolation(expr_id) | ArenaWordPart::Shorthand(expr_id)] =
                    word_list.as_slice()
                {
                    let ty = self.check_expr_arena(arena, source, *expr_id, expected);
                    let expr_span = arena.arena.expr_span(*expr_id);
                    // A `$name.field` word takes no `.require(T)?` suffix.
                    if matches!(word_list.as_slice(), [ArenaWordPart::Shorthand(_)]) {
                        self.dynamic_require_receivers.remove(&expr_span);
                    }
                    if let Some(expected) = expected {
                        self.expect_command_value_conversion(expected, &ty, expr_span);
                        return expected.clone();
                    }
                    return ty;
                }
                for part in &word_list {
                    if let ArenaWordPart::Interpolation(expr_id)
                    | ArenaWordPart::Shorthand(expr_id) = part
                    {
                        let ty = self.check_expr_arena(arena, source, *expr_id, None);
                        if self.reject_dynamic_word(&ty, arena.arena.expr_span(*expr_id)) {
                        } else if !self.require_value_conversion(&ty, ValueConversion::Display, arena.arena.expr_span(*expr_id))
                        {
                            let expr_span = arena.arena.expr_span(*expr_id);
                            self.report_conversion(
                                expr_span,
                                &ty,
                                "cannot convert to one command word",
                                DiagnosticCode::CheckArgvConversion,
                            );
                        }
                    }
                }
                if let Some(expected) = expected {
                    if !expected.can_word_convert_to() {
                        self.error(
                            arg_span,
                            "command word cannot convert to declared parameter type",
                            DiagnosticCode::CheckCommandWordConversion,
                        );
                    }
                    expected.clone()
                } else {
                    Type::Str
                }
            }
            ArenaCommandArgKind::Typed(expr_id) => {
                let ty = self.check_expr_arena(arena, source, *expr_id, expected);
                if let Some(expected) = expected {
                    let expr_span = arena.arena.expr_span(*expr_id);
                    self.expect_type(expected, &ty, expr_span);
                }
                ty
            }
            // An unresolved splice name used to type as Unknown and fail
            // preparation; resolve it like any other name.
            ArenaCommandArgKind::SpliceName(name) => {
                let span = arena.arena.span(arg.span);
                self.record_command_binding_site(*name, span);
                self.lookup_expr_ident(*name, span)
            }
            ArenaCommandArgKind::SpliceExpr(expr_id) => {
                self.check_expr_arena(arena, source, *expr_id, None)
            }
        }
    }

    pub(super) fn check_external_arg_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        arg: &ArenaCommandArg,
    ) {
        match &arg.kind {
            ArenaCommandArgKind::Word(parts) => {
                let word_list: Vec<ArenaWordPart> = arena.arena.word_parts(*parts).collect();
                let standalone_interpolation = matches!(
                    word_list.as_slice(),
                    [ArenaWordPart::Interpolation(_) | ArenaWordPart::Shorthand(_)]
                );
                for part in &word_list {
                    if let ArenaWordPart::Interpolation(expr_id)
                    | ArenaWordPart::Shorthand(expr_id) = part
                    {
                        let ty = self.check_expr_arena(arena, source, *expr_id, None);
                        if self.reject_dynamic_word(&ty, arena.arena.expr_span(*expr_id)) {
                            continue;
                        }
                        let conversion = if standalone_interpolation { ValueConversion::ArgvOrList } else { ValueConversion::Display };
                        let valid = self.require_value_conversion(&ty, conversion, arena.arena.expr_span(*expr_id));
                        if !valid && !matches!(ty, Type::Unknown) {
                            let expr_span = arena.arena.expr_span(*expr_id);
                            self.report_conversion(
                                expr_span,
                                &ty,
                                "cannot be a command argument",
                                DiagnosticCode::CheckArgvConversion,
                            );
                        }
                    }
                }
            }
            ArenaCommandArgKind::Typed(expr_id) => {
                let ty = self.check_expr_arena(arena, source, *expr_id, None);
                if self.reject_dynamic_word(&ty, arena.arena.expr_span(*expr_id)) {
                } else if !self.require_value_conversion(&ty, ValueConversion::Argv, arena.arena.expr_span(*expr_id)) {
                    let expr_span = arena.arena.expr_span(*expr_id);
                    self.report_conversion(
                        expr_span,
                        &ty,
                        "cannot be a command argument",
                        DiagnosticCode::CheckArgvConversion,
                    );
                }
            }
            ArenaCommandArgKind::SpliceName(name) => {
                let arg_span = arena.arena.span(arg.span);
                self.record_command_binding_site(*name, arg_span);
                let ty = self.lookup_expr_ident(*name, arg_span);
                self.check_external_splice_type(&ty, arg_span, splice_field_path(source, arg_span));
            }
            ArenaCommandArgKind::SpliceExpr(expr_id) => {
                let ty = self.check_expr_arena(arena, source, *expr_id, None);
                let arg_span = arena.arena.span(arg.span);
                self.check_external_splice_type(&ty, arg_span, None);
            }
        }
    }
}

#[allow(dead_code)]
pub(super) fn command_stmt_asserts_success_arena(
    arena: &ArenaProgram,
    command: &ArenaCommand,
) -> bool {
    let ArenaCommand::Run(run_id) = command else {
        return false;
    };
    let run = arena.arena.run_form(*run_id);
    run.propagate || run_statement_asserts_success_by_default_arena(arena, *run_id)
}

#[allow(dead_code)]
pub(super) fn run_statement_asserts_success_by_default_arena(
    arena: &ArenaProgram,
    run_id: RunFormId,
) -> bool {
    let run = arena.arena.run_form(run_id);
    let segments = arena.arena.run_segments(run.segments);
    matches!(segments[0].kind, RunKind::Plain)
}

fn module_call_rewrite(
    arena: &ArenaProgram,
    source: &str,
    module: &str,
    name: &str,
    args: &[ArenaCommandArg],
    overloads: &[ModuleFnSig],
) -> String {
    let positionals = args
        .iter()
        .filter(|arg| command_bool_flag_name_arena(arena, source, arg).is_none())
        .count();
    let Some(sig) = overloads
        .iter()
        .find(|sig| {
            let required = sig.params.iter().filter(|param| !param.defaulted).count();
            (required..=sig.params.len()).contains(&positionals)
        })
        .or(overloads.first())
    else {
        return format!("{module}.{name}(...)?");
    };
    let rendered = render_module_call_arguments(arena, source, args, sig)
        .unwrap_or_else(|| sig.params.iter().map(|param| param.name).collect::<Vec<_>>().join(", "));
    format!("{module}.{name}({rendered})?")
}

fn render_module_call_arguments(
    arena: &ArenaProgram,
    source: &str,
    args: &[ArenaCommandArg],
    sig: &ModuleFnSig,
) -> Option<String> {
    let mut flags = Vec::new();
    for arg in args {
        if let Some(flag) = command_bool_flag_name_arena(arena, source, arg) {
            flags.push(flag);
        }
    }
    let mut rendered = Vec::new();
    let mut params = sig.params.iter().filter(|param| !flags.iter().any(|flag| flag == param.name));
    for arg in args {
        if command_bool_flag_name_arena(arena, source, arg).is_some() {
            continue;
        }
        rendered.push(render_module_call_argument(arena, source, arg, &params.next()?.ty)?);
    }
    rendered.extend(flags.iter().map(|flag| format!("{flag}: true")));
    Some(rendered.join(", "))
}

fn render_module_call_argument(
    arena: &ArenaProgram,
    source: &str,
    arg: &ArenaCommandArg,
    ty: &Type,
) -> Option<String> {
    let expression_text = |expr: ExprId| -> Option<String> {
        let span = arena.arena.expr_span(expr);
        let text = source.get(span.start()..span.end())?.trim_start_matches('$');
        Some(text.to_string())
    };
    match &arg.kind {
        ArenaCommandArgKind::Typed(expr) => {
            let text = expression_text(*expr)?;
            let inner = text.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')).unwrap_or(&text);
            Some(inner.to_string())
        }
        ArenaCommandArgKind::Word(parts) => {
            let parts: Vec<ArenaWordPart> = arena.arena.word_parts(*parts).collect();
            if let [ArenaWordPart::Interpolation(expr) | ArenaWordPart::Shorthand(expr)] = parts.as_slice() {
                return expression_text(*expr);
            }
            let text = literal_command_word_parts_arena(arena, arena.arena.span(arg.span).source_id, source, &parts)?;
            if text.contains(['"', '\\']) {
                return None;
            }
            Some(match ty.unvalidated() {
                Type::Path => format!("p\"{text}\""),
                Type::Str | Type::Unknown => format!("\"{text}\""),
                _ => text,
            })
        }
        ArenaCommandArgKind::SpliceName(_) | ArenaCommandArgKind::SpliceExpr(_) => None,
    }
}

#[allow(dead_code)]
pub(super) fn command_bool_flag_name_arena(
    arena: &ArenaProgram,
    source: &str,
    arg: &ArenaCommandArg,
) -> Option<String> {
    let text = literal_command_word_text_arena(arena, source, arg)?;
    let flag = text.strip_prefix("--")?;
    if flag.is_empty() || flag.contains('=') {
        return None;
    }
    Some(flag.replace('-', "_"))
}

#[allow(dead_code)]
pub(super) fn literal_command_word_text_arena(
    arena: &ArenaProgram,
    source: &str,
    arg: &ArenaCommandArg,
) -> Option<String> {
    let ArenaCommandArgKind::Word(parts) = &arg.kind else {
        return None;
    };
    let word_list: Vec<ArenaWordPart> = arena.arena.word_parts(*parts).collect();
    literal_command_word_parts_arena(
        arena,
        arena.arena.span(arg.span).source_id,
        source,
        &word_list,
    )
}

#[allow(dead_code)]
pub(super) fn literal_command_word_parts_arena(
    arena: &ArenaProgram,
    source_id: crate::source::SourceId,
    source: &str,
    parts: &[ArenaWordPart],
) -> Option<String> {
    let mut text = String::new();
    for part in parts {
        match part {
            ArenaWordPart::Bare(value) | ArenaWordPart::Quoted(value) => {
                text.push_str(arena.arena.text_value_for_source(value, source_id, source)?);
            }
            ArenaWordPart::Interpolation(_) | ArenaWordPart::Shorthand(_) => return None,
        }
    }
    Some(text)
}

#[allow(dead_code)]
pub(super) fn bare_command_word_parts_arena(
    arena: &ArenaProgram,
    source_id: crate::source::SourceId,
    source: &str,
    parts: &[ArenaWordPart],
) -> Option<String> {
    let [ArenaWordPart::Bare(value)] = parts else {
        return None;
    };
    Some(arena.arena.text_value_for_source(value, source_id, source)?.to_string())
}

#[allow(dead_code)]
fn word_parts_text_arena(
    arena: &ArenaProgram,
    source_id: crate::source::SourceId,
    source: &str,
    parts: &[ArenaWordPart],
) -> String {
    let mut text = String::new();
    for part in parts {
        if let ArenaWordPart::Bare(value) = part
            && let Some(resolved) = arena.arena.text_value_for_source(value, source_id, source)
        {
            text.push_str(resolved);
        }
    }
    text
}

#[cfg(test)]
mod binding_identity_tests {
    use super::*;
    use crate::sema::check::{CheckOptions, ResolvedBindings};
    use crate::source::SourceId;
    use crate::syntax::arena::ArenaStmtKind;
    use crate::syntax::parser::Parser;
    use std::sync::Arc;

    #[test]
    fn generic_conversion_bodies_retain_requirements_and_check_once() {
        for command in ["print (payload)", "print f\"item:{payload}\"", "run echo (payload)", "run echo $payload"] {
            let source = format!("proc sample(payload) {{ {command}; return payload }}\nproc relay(payload) {{ sample(payload) }}\nlet integer = relay(7)\nlet text = relay(\"word\")\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{command}: {:?}", parsed.diagnostics);
            parsed.arena.symbol_owner().with_current(|| {
                let (work, checked) = crate::sema::inference_work::collect(|| Checker::check_arena_with_options(&parsed.arena, &source, CheckOptions::for_execution()));
                assert!(checked.diagnostics.is_empty(), "{command}: {:?}", checked.diagnostics);
                assert_eq!(checked.function_body_check_entries, 2, "{command}");
                assert_eq!(work.function_body_check_entries, 2, "{command}");
                assert!(checked.checked_declarations.functions.values().all(|declaration| declaration.scheme.as_ref().is_some_and(|scheme| !scheme.callable().requirements().conversion_parameters.is_empty())), "{command}");
            });
        }
    }

    #[test]
    fn generic_conversion_calls_reject_unsupported_and_empty_domains() {
        for source in [
            "pure show(value) { f\"{value}\" }\nlet bad = show([1])\n",
            "proc send(value) { run echo (value) }\nlet bad = send(1.5)\n",
            "proc send(value) { run echo @value }\nlet bad = send(7)\n",
            "proc send(value) { run echo @value }\nlet bad = send([1.5])\n",
            "proc send(value: Any) { run echo @value }\n",
            "proc send(value) [] { run echo @value }\n",
            "proc impossible(value) { print (value); run echo @value }\n",
        ] {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{source}: {:?}", parsed.diagnostics);
            let checked = Checker::check_arena_with_options(&parsed.arena, source, CheckOptions::for_execution());
            assert!(!checked.diagnostics.is_empty(), "{source}");
        }
    }

    #[test]
    fn command_binding_capture_keeps_the_first_selected_identity() {
        let source = "let flag = true\nlet decoy = false\nrun echo flag\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let statements = program.arena.stmt_ids(program.statements).collect::<Vec<_>>();

        program.symbol_owner().with_current(|| {
            let mut checker = Checker::new(CheckOptions::default());
            checker.resolved_bindings = Arc::new(ResolvedBindings::collect(program));
            checker.check_stmt_arena(program, source, statements[0]);
            checker.check_stmt_arena(program, source, statements[1]);
            let ArenaStmtKind::Command(command_stmt) = program.arena.stmt_kind(statements[2]) else {
                panic!("expected command statement");
            };
            let ArenaCommand::Run(run) = program.arena.command_stmt(command_stmt).command else {
                panic!("expected run command");
            };
            let segment = &program.arena.run_segments(program.arena.run_form(run).segments)[0];
            let ArenaRunTailOperand::Argument(arg_id) =
                &program.arena.run_tail_operands(segment.tail)[0]
            else {
                panic!("expected run argument");
            };
            let arg = program.arena.command_arg(*arg_id);
            let flag = Name::intern("flag");
            let span = program.arena.span(arg.span);
            checker.record_command_binding_site(flag, span);
            let selected = checker.resolved_command_sites[&(span, flag)];
            let decoy = checker.current_scope()[&Name::intern("decoy")].clone();
            checker.push_scope();
            checker.current_scope_mut().insert(flag, decoy);

            checker.record_command_binding_site(flag, span);

            assert_eq!(checker.resolved_command_sites[&(span, flag)], selected);
            assert_eq!(
                checker.lookup_value_binding(flag, span).and_then(|binding| binding.id),
                Some(selected)
            );
            checker.scopes[0].remove(&flag);
            checker.scopes[1].remove(&flag);

            let ty = checker.check_command_arg_arena(program, source, arg, Some(&Type::Str));

            assert_eq!(ty, Type::Str);
            assert!(checker.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == Some(DiagnosticCode::CheckUnresolvedName)
            }));
        });
    }
}
