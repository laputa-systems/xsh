#![allow(clippy::single_call_fn)]

use super::{ArenaProgramBuilder, Name, Parser, Span, TokenKindMatch, TypeExprId};
use crate::syntax::arena::ArenaCallableTypeExpr;
use crate::syntax::token::{Keyword, TokenTag};

impl<'a> Parser<'a> {
    /// Closes a type argument list. In a declared type a `>` closes it as
    /// `]` does, and a `>>` closes it and the enclosing arguments: inside
    /// type arguments neither can be a comparison. Elsewhere a `>` in place
    /// of the `]` is reported once with its fix and read as the `]`, so the
    /// rest of the line still parses and reports nothing that follows only
    /// from the typo. The lexer reads `>>` and `>=` as one token: the second
    /// `>` closes the enclosing type arguments, and the `=` begins a
    /// binding's value.
    fn expect_type_arguments_close(&mut self, message: &str) {
        if self.take_split_type_close(super::SplitTypeClose::Bracket) || self.consume(TokenKindMatch::RBracket).is_some() {
            return;
        }
        if self.declared_type {
            match self.current_tag() {
                TokenTag::Gt => {
                    self.bump();
                    return;
                }
                TokenTag::GtGt => {
                    let close = self.current_span();
                    self.bump();
                    self.split_type_close = Some((close.end(), super::SplitTypeClose::Bracket));
                    return;
                }
                _ => {}
            }
        }
        let (replacement, rest) = match self.current_tag() {
            TokenTag::Gt => ("]", None),
            TokenTag::GtGt => ("]]", Some(super::SplitTypeClose::Bracket)),
            TokenTag::Ge => ("] =", Some(super::SplitTypeClose::Equals)),
            _ => {
                self.expect(TokenKindMatch::RBracket, message);
                return;
            }
        };
        let angle = self.current_span();
        let diagnostic = crate::diagnostic::Diagnostic::error("type arguments close with `]`, not `>`")
            .with_code(crate::diagnostic::DiagnosticCode::ParseExpectedToken)
            .with_label(crate::diagnostic::Label::primary(angle, "write `]` here"))
            .with_note("the rule: type arguments are written in square brackets, as in `List[Int]` and `Map[Str, Int]`")
            .with_edit(
                self.source,
                crate::diagnostic::FixHint::replacement(angle, "close the type arguments with `]`", replacement),
            );
        self.diagnostics.push(diagnostic);
        self.bump();
        self.split_type_close = rest.map(|rest| (angle.end(), rest));
    }

    /// Whether the rest of a split `>>` or `>=` stands for the next token:
    /// the arguments it closes take no further argument, `[` or `?`.
    fn at_split_type_close(&self) -> bool {
        self.index > 0 && self.split_type_close.is_some_and(|(end, _)| end == self.previous_end())
    }

    pub(super) fn parse_type_expr(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<TypeExprId> {
        self.nested(arena, Self::parse_type_expr_form)
    }

    /// A declared type: a binding's, a declared function's parameter or
    /// result, or a type alias. Its `[` arguments may close with `>`, or
    /// two at once with `>>`; a `>>` with no enclosing arguments left to
    /// close is an error.
    pub(super) fn parse_declared_type_expr(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<TypeExprId> {
        let outer = std::mem::replace(&mut self.declared_type, true);
        let ty = self.parse_type_expr(arena);
        self.declared_type = outer;
        if !outer && self.take_split_type_close(super::SplitTypeClose::Bracket) {
            let close = self.span(self.previous_end().saturating_sub(2), self.previous_end());
            self.diagnostics.push(
                crate::diagnostic::Diagnostic::error("`>>` closes two type argument lists, but only one is open")
                    .with_code(crate::diagnostic::DiagnosticCode::ParseExpectedToken)
                    .with_label(crate::diagnostic::Label::primary(close, "write `>` here")),
            );
        }
        ty
    }

    fn parse_type_expr_form(&mut self, arena: &mut ArenaProgramBuilder<'_>) -> Option<TypeExprId> {
        let start = self.current_start();
        if self.at_keyword(Keyword::Proc) || self.at_keyword(Keyword::Pure) {
            return self.parse_callable_type_expr(arena);
        }
        if self.at_inline_record_type() {
            return self.recover_inline_record_type(arena);
        }
        let name = self.expect_ident("expected type name")?;
        let mut ty = match name.as_str().as_str() {
            "List" => {
                self.expect(TokenKindMatch::LBracket, "expected `[` after `List`");
                let inner = self.parse_type_expr(arena)?;
                self.expect_type_arguments_close("expected `]` after list type");
                let end = self.previous_end();
                arena.push_list_type_expr(inner, self.span(start, end))
            }
            "Map" => {
                self.expect(TokenKindMatch::LBracket, "expected `[` after `Map`");
                let first = self.parse_type_expr(arena)?;
                let (key, inner) = if !self.at_split_type_close() && self.consume(TokenKindMatch::Comma).is_some() {
                    (Some(first), self.parse_type_expr(arena)?)
                } else {
                    (None, first)
                };
                self.expect_type_arguments_close("expected `]` after map type");
                let end = self.previous_end();
                arena.push_typed_map_type_expr(key, inner, self.span(start, end))
            }
            "Stream" => {
                self.expect(TokenKindMatch::LBracket, "expected `[` after `Stream`");
                let inner = self.parse_type_expr(arena)?;
                self.expect_type_arguments_close("expected `]` after stream type");
                let end = self.previous_end();
                arena.push_stream_type_expr(inner, self.span(start, end))
            }
            "Module" => {
                self.expect(TokenKindMatch::LBracket, "expected `[` after `Module`");
                let inner = self.parse_type_expr(arena)?;
                self.expect_type_arguments_close("expected `]` after module type");
                let end = self.previous_end();
                arena.push_module_type_expr(inner, self.span(start, end))
            }
            "Result" => {
                self.expect(TokenKindMatch::LBracket, "expected `[` after `Result`");
                let ok = self.parse_type_expr(arena)?;
                let err = if !self.at_split_type_close() && self.consume(TokenKindMatch::Comma).is_some() {
                    Some(self.parse_type_expr(arena)?)
                } else {
                    None
                };
                self.expect_type_arguments_close("expected `]` after result type");
                let end = self.previous_end();
                arena.push_result_type_expr(ok, err, self.span(start, end))
            }
            "Union" => {
                self.expect(TokenKindMatch::LBracket, "expected `[` after `Union`");
                let mut members = vec![self.parse_type_expr(arena)?];
                while !self.at_split_type_close() && self.consume(TokenKindMatch::Comma).is_some() {
                    members.push(self.parse_type_expr(arena)?);
                }
                self.expect_type_arguments_close("expected `]` after union members");
                let end = self.previous_end();
                arena.push_union_type_expr(&members, self.span(start, end))
            }
            "Set" => {
                self.expect(TokenKindMatch::LBracket, "expected `[` after `Set`");
                let inner = self.parse_type_expr(arena)?;
                self.expect_type_arguments_close("expected `]` after the element type of `Set`");
                let end = self.previous_end();
                arena.push_set_type_expr(inner, self.span(start, end))
            }
            "NonEmpty" => {
                self.expect(TokenKindMatch::LBracket, "expected `[` after `NonEmpty`");
                let inner = self.parse_type_expr(arena)?;
                self.expect_type_arguments_close("expected `]` after the element type of `NonEmpty`");
                let end = self.previous_end();
                arena.push_non_empty_type_expr(inner, self.span(start, end))
            }
            _ => {
                if self.at(TokenKindMatch::Dot) && self.peek_tag(1) == Some(TokenTag::Ident) {
                    self.bump();
                    let ty_name = self.expect_ident("expected type name after `.`")?;
                    let end = self.previous_end();
                    arena.push_qualified_type_expr(name, ty_name, self.span(start, end))
                } else {
                    let end = self.previous_end();
                    arena.push_named_type_expr(name, self.span(start, end))
                }
            }
        };
        // The rest of a split `>>` or `>=` stands for the next token.
        let split = self.at_split_type_close();
        if !split && self.consume(TokenKindMatch::LBracket).is_some() {
            let mut arguments = Vec::new();
            if !self.at(TokenKindMatch::RBracket) {
                arguments.push(self.parse_type_expr(arena)?);
                while !self.at_split_type_close() && self.consume(TokenKindMatch::Comma).is_some() {
                    arguments.push(self.parse_type_expr(arena)?);
                }
            }
            self.expect_type_arguments_close("expected `]` after type arguments");
            ty =
                arena.push_applied_type_expr(ty, &arguments, self.span(start, self.previous_end()));
        }
        // Arguments that closed with `>>` leave its second `>` to the
        // enclosing arguments, so a `?` after it is theirs.
        let split = split || self.at_split_type_close();
        if !split && self.consume(TokenKindMatch::Question).is_some() {
            let end = self.previous_end();
            ty = arena.push_optional_type_expr(ty, self.span(start, end));
        }
        Some(ty)
    }

    /// Whether a record shape stands where a type name belongs. A block can
    /// follow a missing type too, and no statement begins with `LABEL:`.
    fn at_inline_record_type(&self) -> bool {
        if !self.at(TokenKindMatch::LBrace) {
            return false;
        }
        let mut label = 1;
        while matches!(self.peek_tag(label), Some(TokenTag::Newline | TokenTag::Comment)) {
            label += 1;
        }
        self.peek_label_name(label).is_some() && self.peek_tag(label + 1) == Some(TokenTag::Colon)
    }

    /// Reads the shape so the rest of the line still parses.
    fn recover_inline_record_type(&mut self, arena: &mut ArenaProgramBuilder<'_>) -> Option<TypeExprId> {
        let start = self.current_start();
        self.parse_record_schema_arena_only(arena)?;
        let shape = self.span(start, self.previous_end());
        let written = &self.source[shape.range()];
        if !written.ends_with('}') {
            return None;
        }
        let shown = if written.contains('\n') || written[1..].contains('{') { "{...}" } else { written };
        self.diagnostics.push(
            crate::diagnostic::Diagnostic::error("a record type needs a name before it can be used here")
                .with_code(crate::diagnostic::DiagnosticCode::ParseExpectedIdent)
                .with_label(crate::diagnostic::Label::primary(shape, "expected type name"))
                .with_fix_hint(crate::diagnostic::FixHint::new(format!(
                    "declare the record on its own line, `type Row = {shown}`, then write `Row` here"
                ))),
        );
        self.consume(TokenKindMatch::Question);
        Some(arena.push_named_type_expr(Name::intern("Any"), shape))
    }

    /// `proc(PARAMS) [EFFECTS] -> T` or `pure(PARAMS) -> T`. The return type
    /// is always written, so a trailing `?` belongs to it; an optional
    /// callable is spelled through an alias.
    fn parse_callable_type_expr(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<TypeExprId> {
        // A callable type's parameters and result are not declared types.
        let declared = std::mem::replace(&mut self.declared_type, false);
        let callable = self.parse_callable_type_parts(arena);
        self.declared_type = declared;
        callable
    }

    fn parse_callable_type_parts(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<TypeExprId> {
        let start = self.current_start();
        let pure = self.at_keyword(Keyword::Pure);
        self.bump();
        self.expect(
            TokenKindMatch::LParen,
            "expected `(` after `proc` or `pure` in a callable type",
        );
        let params = self.parse_params_arena_only(
            arena,
            super::stmt::ParameterAnnotationContext::Required,
        );
        self.expect(TokenKindMatch::RParen, "expected `)` after parameters");
        let params = arena.push_params(&params);
        let effects = if pure {
            None
        } else {
            self.parse_effect_list()
                .map(|effects| arena.push_effects(&effects))
        };
        self.expect(
            TokenKindMatch::Arrow,
            "expected `->` and a return type in a callable type",
        );
        let return_ty = self.parse_type_expr(arena)?;
        let end = self.previous_end();
        Some(arena.push_callable_type_expr(
            ArenaCallableTypeExpr {
                pure,
                params,
                effects,
                return_ty,
            },
            self.span(start, end),
        ))
    }
}

pub(in crate::syntax::parser) fn result_unit_type_expr(
    arena: &mut ArenaProgramBuilder<'_>,
    span: Span,
) -> TypeExprId {
    let ok = arena.push_named_type_expr(Name::UNIT, span);
    arena.push_result_type_expr(ok, None, span)
}
