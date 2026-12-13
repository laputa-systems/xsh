#![allow(clippy::single_call_fn)]

use super::{ArenaProgramBuilder, Name, Parser, Span, TokenKindMatch, TypeExprId};
use crate::diagnostic::{Diagnostic, DiagnosticCode, FixHint, Label};
use crate::syntax::arena::ArenaCallableTypeExpr;
use crate::syntax::token::{Keyword, TokenTag};

impl<'a> Parser<'a> {
    pub(super) fn parse_type_expr(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<TypeExprId> {
        self.type_depth += 1;
        let ty = self.nested(arena, Self::parse_type_expr_form);
        self.type_depth -= 1;
        if self.type_depth == 0 && self.pending_type_close > 0 {
            // A `>>` closed one more type than was open.
            self.pending_type_close = 0;
            let span = self.span(self.previous_end() - 1, self.previous_end());
            self.diagnostics.push(
                Diagnostic::error("this `>` closes no type arguments")
                    .with_code(DiagnosticCode::ParseExpectedToken)
                    .with_label(Label::primary(span, "no `<` is open here")),
            );
        }
        ty
    }

    /// A declared type: a binding's, a declared function's parameter or
    /// result, or a type alias. Its `[` arguments may close with `>`.
    pub(super) fn parse_declared_type_expr(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
    ) -> Option<TypeExprId> {
        let outer = std::mem::replace(&mut self.declared_type, true);
        let ty = self.parse_type_expr(arena);
        self.declared_type = outer;
        ty
    }

    /// `[` or `<` opening the type arguments of `after`.
    fn open_type_arguments(&mut self, after: &str) -> Option<(TypeArguments, Span)> {
        let span = self.current_span();
        if self.consume(TokenKindMatch::LBracket).is_some() {
            return Some((TypeArguments::Square, span));
        }
        if self.consume(TokenKindMatch::Lt).is_some() {
            return Some((TypeArguments::Angle, span));
        }
        self.expect(
            TokenKindMatch::LBracket,
            &format!("expected `[` or `<` after `{after}`"),
        );
        None
    }

    /// Whether the type arguments being read go on: a `>>` that closed an
    /// argument also closed them.
    fn type_arguments_open(&self) -> bool {
        self.pending_type_close == 0
    }

    fn next_type_argument(&mut self) -> bool {
        self.type_arguments_open() && self.consume(TokenKindMatch::Comma).is_some()
    }

    /// The `]` or `>` closing type arguments opened at `open`. A `>>`
    /// closes these and the enclosing arguments together. In a declared type
    /// a `>` or `>>` also closes arguments opened with `[` (`List[Int>`):
    /// inside type arguments it cannot be a comparison. A close that does not
    /// match the opening bracket elsewhere is reported with the one to write.
    fn close_type_arguments(&mut self, arguments: TypeArguments, open: Span, what: &str) {
        if self.pending_type_close > 0 && (arguments == TypeArguments::Angle || self.declared_type) {
            self.pending_type_close -= 1;
            return;
        }
        let tag = self.current_tag();
        let angle_closes = arguments == TypeArguments::Angle || self.declared_type;
        let (expected, mismatched) = match arguments {
            TypeArguments::Angle => (">", tag == TokenTag::RBracket),
            TypeArguments::Square => (
                "]",
                self.pending_type_close == 0 && matches!(tag, TokenTag::Gt | TokenTag::GtGt),
            ),
        };
        match (arguments, tag) {
            (TypeArguments::Square, TokenTag::RBracket) => {
                self.bump();
            }
            (_, TokenTag::Gt) if angle_closes => {
                self.bump();
            }
            (_, TokenTag::GtGt) if angle_closes => {
                self.bump();
                self.pending_type_close += 1;
            }
            _ if mismatched => {
                let close = self.current_span();
                let written = if tag == TokenTag::RBracket { "]" } else { ">" };
                let opened = if arguments == TypeArguments::Angle { "<" } else { "[" };
                let replaced = if tag == TokenTag::GtGt {
                    Span::new(close.source_id, close.start(), close.start() + 1)
                } else {
                    close
                };
                self.diagnostics.push(
                    Diagnostic::error(format!(
                        "{what} opened with `{opened}` close with `{expected}`, not `{written}`"
                    ))
                    .with_code(DiagnosticCode::ParseExpectedToken)
                    .with_label(Label::primary(replaced, format!("write `{expected}` here")))
                    .with_label(Label::secondary(open, "opened here"))
                    .with_fix_hint(FixHint::replacement(
                        replaced,
                        format!("close with `{expected}`"),
                        expected,
                    )),
                );
                self.bump();
                if tag == TokenTag::GtGt {
                    self.pending_type_close += 1;
                }
            }
            _ => {
                let kind = if arguments == TypeArguments::Angle {
                    TokenKindMatch::Gt
                } else {
                    TokenKindMatch::RBracket
                };
                self.expect(kind, &format!("expected `{expected}` after {what}"));
            }
        }
    }

    fn parse_type_expr_form(&mut self, arena: &mut ArenaProgramBuilder<'_>) -> Option<TypeExprId> {
        let start = self.current_start();
        // Only this type, not the types nested in it, is a conversion tail.
        let conversion = std::mem::take(&mut self.conversion_type);
        if self.at_keyword(Keyword::Proc) || self.at_keyword(Keyword::Pure) {
            return self.parse_callable_type_expr(arena, conversion);
        }
        let name = self.expect_ident("expected type name")?;
        let mut arguments_written = None;
        let mut ty = match name.as_str().as_str() {
            "List" => {
                let (arguments, open) = self.open_type_arguments("List")?;
                let inner = self.parse_type_expr(arena)?;
                self.close_type_arguments(arguments, open, "list type arguments");
                arguments_written = Some(arguments);
                let end = self.previous_end();
                arena.push_list_type_expr(inner, self.span(start, end))
            }
            "Map" => {
                let (arguments, open) = self.open_type_arguments("Map")?;
                let first = self.parse_type_expr(arena)?;
                let (key, inner) = if self.next_type_argument() {
                    (Some(first), self.parse_type_expr(arena)?)
                } else {
                    (None, first)
                };
                self.close_type_arguments(arguments, open, "map type arguments");
                arguments_written = Some(arguments);
                let end = self.previous_end();
                arena.push_typed_map_type_expr(key, inner, self.span(start, end))
            }
            "Stream" => {
                let (arguments, open) = self.open_type_arguments("Stream")?;
                let inner = self.parse_type_expr(arena)?;
                self.close_type_arguments(arguments, open, "stream type arguments");
                arguments_written = Some(arguments);
                let end = self.previous_end();
                arena.push_stream_type_expr(inner, self.span(start, end))
            }
            "Module" => {
                let (arguments, open) = self.open_type_arguments("Module")?;
                let inner = self.parse_type_expr(arena)?;
                self.close_type_arguments(arguments, open, "module type arguments");
                arguments_written = Some(arguments);
                let end = self.previous_end();
                arena.push_module_type_expr(inner, self.span(start, end))
            }
            "Result" => {
                let (arguments, open) = self.open_type_arguments("Result")?;
                let ok = self.parse_type_expr(arena)?;
                let err = if self.next_type_argument() {
                    Some(self.parse_type_expr(arena)?)
                } else {
                    None
                };
                self.close_type_arguments(arguments, open, "result type arguments");
                arguments_written = Some(arguments);
                let end = self.previous_end();
                arena.push_result_type_expr(ok, err, self.span(start, end))
            }
            "Union" => {
                let (arguments, open) = self.open_type_arguments("Union")?;
                let mut members = vec![self.parse_type_expr(arena)?];
                while self.next_type_argument() {
                    members.push(self.parse_type_expr(arena)?);
                }
                self.close_type_arguments(arguments, open, "union members");
                arguments_written = Some(arguments);
                let end = self.previous_end();
                arena.push_union_type_expr(&members, self.span(start, end))
            }
            "Set" => {
                let (arguments, open) = self.open_type_arguments("Set")?;
                let inner = self.parse_type_expr(arena)?;
                self.close_type_arguments(arguments, open, "the element type of `Set`");
                arguments_written = Some(arguments);
                let end = self.previous_end();
                arena.push_set_type_expr(inner, self.span(start, end))
            }
            "NonEmpty" => {
                let (arguments, open) = self.open_type_arguments("NonEmpty")?;
                let inner = self.parse_type_expr(arena)?;
                self.close_type_arguments(arguments, open, "the element type of `NonEmpty`");
                arguments_written = Some(arguments);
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
        // A named type takes angle-bracket arguments except as a conversion
        // tail, where `<` is the comparison: `n as Int < limit`.
        let angle = arguments_written.is_none() && self.at(TokenKindMatch::Lt) && !conversion;
        if self.type_arguments_open() && arguments_written != Some(TypeArguments::Angle) && (angle || self.at(TokenKindMatch::LBracket)) {
            let (arguments_kind, open) = self.open_type_arguments("the type")?;
            let mut arguments = Vec::new();
            if !(arguments_kind == TypeArguments::Square && self.at(TokenKindMatch::RBracket)) {
                arguments.push(self.parse_type_expr(arena)?);
                while self.next_type_argument() {
                    arguments.push(self.parse_type_expr(arena)?);
                }
            }
            self.close_type_arguments(arguments_kind, open, "type arguments");
            ty =
                arena.push_applied_type_expr(ty, &arguments, self.span(start, self.previous_end()));
        }
        if self.type_arguments_open() && self.consume(TokenKindMatch::Question).is_some() {
            let end = self.previous_end();
            ty = arena.push_optional_type_expr(ty, self.span(start, end));
        }
        Some(ty)
    }

    /// `proc(PARAMS) [EFFECTS] -> T` or `pure(PARAMS) -> T`. The return type
    /// is always written, so a trailing `?` belongs to it; an optional
    /// callable is spelled through an alias.
    fn parse_callable_type_expr(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        conversion: bool,
    ) -> Option<TypeExprId> {
        let start = self.current_start();
        // A callable type's parameters and result are not declared types.
        let declared = std::mem::replace(&mut self.declared_type, false);
        let callable = self.parse_callable_type_parts(arena, conversion, start);
        self.declared_type = declared;
        callable
    }

    fn parse_callable_type_parts(
        &mut self,
        arena: &mut ArenaProgramBuilder<'_>,
        conversion: bool,
        start: usize,
    ) -> Option<TypeExprId> {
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
        // The return type ends the callable type, so it ends a conversion too.
        self.conversion_type = conversion;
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

/// The bracket that opened type arguments: `List[Int]` or `List<Int>`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::syntax::parser) enum TypeArguments {
    Square,
    Angle,
}

/// The built-in generic types, whose arguments may be written in angle
/// brackets wherever a type is read, a conversion and a pattern included.
pub(in crate::syntax::parser) const BUILTIN_GENERIC_TYPES: [&str; 8] =
    ["List", "Map", "Stream", "Module", "Result", "Union", "Set", "NonEmpty"];
