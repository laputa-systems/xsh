use super::{Checker, Diagnostic, Label, Name, QualifiedName, Span, Type};
use crate::diagnostic::{DiagnosticCode, FixHint};
use crate::sema::constants::LiteralConstant;
use crate::syntax::arena::{
    ArenaCallArg, ArenaCallArgKind, ArenaExprKind, ArenaProgram, ArenaTypeDefBody,
    ArenaTypeExprTag, ExprId,
};
use crate::syntax::grouping;
use std::collections::BTreeMap;

/// The checker's decision that a removed `record.require(value, {...})` call
/// validates exactly what the named schema `schema` validates, so
/// `value.require(schema)` replaces it unchanged.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordRequireMigration {
    /// The validated value's expression.
    pub receiver: Span,
    pub schema: Name,
    /// Whether the value needs parentheses to take `.require(`.
    pub grouped: bool,
}

impl RecordRequireMigration {
    /// The edit that replaces the call at `call`, built from `text`, the text
    /// of the file that holds the call. A call with a comment inside has no
    /// edit, because the replacement would drop the comment.
    pub fn fix(&self, call: Span, text: &str) -> Option<FixHint> {
        let written = text.get(call.range())?;
        // The wrong file's text does not hold the call at these offsets.
        if !written.starts_with("record") || written.contains('#') {
            return None;
        }
        let receiver = text.get(self.receiver.range())?;
        let schema = self.schema;
        Some(FixHint::replacement(
            call,
            "validate the existing named schema",
            if self.grouped {
                format!("({receiver}).require({schema})")
            } else {
                format!("{receiver}.require({schema})")
            },
        ))
    }
}

impl Checker {
    pub(super) fn check_removed_record_require_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        callee: ExprId,
        args: &[ArenaCallArg],
        span: Span,
    ) -> bool {
        let ArenaExprKind::Field { base, name } = arena.arena.expr_kind(callee) else {
            return false;
        };
        let ArenaExprKind::Ident(module) = arena.arena.expr_kind(base) else {
            return false;
        };
        if module != "record"
            || name != "require"
            || !matches!(
                self.lookup_value_binding_for_expr(arena, base),
                super::ValueBindingLookup::NoSite
            )
            || self.user_modules.contains_key("record")
            || self
                .qualified_procs
                .contains_key(&QualifiedName::new(module, name))
            || self
                .qualified_pures
                .contains_key(&QualifiedName::new(module, name))
            || self
                .qualified_streams
                .contains_key(&QualifiedName::new(module, name))
        {
            return false;
        }
        let types = args
            .iter()
            .map(|arg| self.check_call_arg_arena(arena, source, &arg.kind, None))
            .collect::<Vec<_>>();
        let mut diagnostic = Diagnostic::error(
            "`record.require` was removed; declare a named schema and use `.require(Schema)`; optional keys, callable contracts, and dynamic policies need explicit application validation",
        ).with_code(DiagnosticCode::CheckRemovedRecordRequire)
            .with_label(Label::primary(span, "removed string contract API"));
        if let Some(migration) = self.record_require_identity_migration(arena, source, args, &types)
        {
            // `source` is the root file's text, and a call in an imported
            // module lies at offsets of another file. Its edit is built by
            // whoever holds that file, from the decision published here.
            if self.module_depth == 0 {
                if let Some(fix) = migration.fix(span, source) {
                    diagnostic = diagnostic.with_fix_hint(fix);
                }
            } else {
                self.record_require_migrations.insert(span, migration);
            }
        }
        self.diagnostics.push(diagnostic);
        true
    }

    // A safe automatic edit cannot change a possible legacy failure or an opaque
    // record accessor. Restrict it to plain values whose required fields are
    // already proved, and whose selected schema performs identity checks.
    fn record_require_identity_migration(
        &self,
        arena: &ArenaProgram,
        source: &str,
        args: &[ArenaCallArg],
        types: &[Type],
    ) -> Option<RecordRequireMigration> {
        let [receiver_arg, required_arg] = args else {
            return None;
        };
        let ArenaCallArgKind::Positional(receiver) = receiver_arg.kind else {
            return None;
        };
        let required = match required_arg.kind {
            ArenaCallArgKind::Positional(value) => value,
            ArenaCallArgKind::Named { name, value, .. } if name == "required" => value,
            _ => return None,
        };
        let is_plain = matches!(arena.arena.expr_kind(receiver), ArenaExprKind::Record(_))
            || self
                .prepared_constants
                .analyze_expression(&arena.arena, receiver)
                .is_some_and(|value| matches!(value, LiteralConstant::Record(_)))
            || matches!(arena.arena.expr_kind(receiver), ArenaExprKind::Call { callee, .. }
                if self.record_constructors.resolve_call(&arena.arena, callee, self.current_namespace).is_some());
        if !is_plain {
            return None;
        }
        let Type::Record(actual) = types.first()? else {
            return None;
        };
        let LiteralConstant::Record(required) = self
            .prepared_constants
            .analyze_expression(&arena.arena, required)?
        else {
            return None;
        };
        if required.is_empty() {
            return None;
        }
        let mut fields = BTreeMap::new();
        for (name, value) in required.iter() {
            let LiteralConstant::Str(value) = value else {
                return None;
            };
            // This finite migration table is not an executable type grammar.
            let ty = match value.as_ref() {
                "Str" => Type::Str,
                "Int" => Type::Int,
                "Float" => Type::Float,
                "Bool" => Type::Bool,
                "Duration" => Type::Duration,
                "Bytes" => Type::Bytes,
                "Digest" => Type::Digest,
                "FsTree" => Type::FsTree,
                "Regex" => Type::Regex,
                _ => return None,
            };
            if actual.get(name) != Some(&ty) {
                return None;
            }
            fields.insert(*name, ty);
        }
        let expected = Type::Record(fields.into());
        let mut names = self.type_defs.keys().copied().collect::<Vec<Name>>();
        names.sort_by_key(|name| name.as_str());
        let schema = names.into_iter().find(|name| {
            let Some(definition) = self.record_constructors.definition(self.current_namespace, *name) else { return false; };
            if self.record_constructors.schema_type(&arena.arena, definition) != expected { return false; }
            let ArenaTypeDefBody::RecordSchema(fields) = arena.arena.type_def(definition).body else { return false; };
            arena.arena.schema_fields(fields).iter().all(|field| {
                if arena.arena.type_expr_tags[field.ty.index()] != ArenaTypeExprTag::Named { return false; }
                let spelling = Name::from_symbol(crate::symbol::Symbol::from_raw(arena.arena.type_expr_data[field.ty.index()].lhs));
                matches!(required.get(&field.name), Some(LiteralConstant::Str(value)) if spelling.as_str().as_str() == value.as_ref())
            })
        })?;
        let receiver_context = grouping::Context {
            slot: grouping::Slot::Postfix { dotted: false },
            ..grouping::Context::open(grouping::Follow::adjacent(grouping::FollowToken::Require))
        };
        Some(RecordRequireMigration {
            receiver: arena.arena.expr_span(receiver),
            schema,
            // Grouping reads the text only of a command form, which a plain
            // receiver never is, so the root's text is not consulted for a
            // call in another file.
            grouped: grouping::needs_parens(&arena.arena, source, receiver, receiver_context),
        })
    }
}
