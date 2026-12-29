use super::{
    CallableType, Checker, FunctionParamSig, FunctionSig, ModuleExportType, Name, QualifiedName,
    Span, Type,
};
use crate::syntax::arena::{ArenaExprKind, ArenaProgram, ExprId};

/// Checked alias calls retain their signature while executing the original
/// callable value, including its captured environment and prepared defaults.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StaticCallableAlias {
    pub name: Name,
    pub method_call: bool,
    pub signature: CallableType,
    pub kind: crate::sema::types::CallableKind,
    pub definition: Option<Span>,
}

#[derive(Clone, Debug)]
pub(super) struct CallableAlias {
    pub name: Name,
    pub signature: FunctionSig,
    pub kind: crate::sema::types::CallableKind,
}

impl CallableAlias {
    fn checked(&self) -> Option<StaticCallableAlias> {
        Some(StaticCallableAlias {
            name: self.name,
            method_call: false,
            signature: super::decl::callable_type_from_function_signature(&self.signature)?,
            kind: self.kind,
            definition: self.signature.definition,
        })
    }
}

fn is_module_path(program: &ArenaProgram, expression: ExprId) -> bool {
    match program.arena.expr_kind(expression) {
        ArenaExprKind::Ident(_) => true,
        ArenaExprKind::Field { base, .. } => is_module_path(program, base),
        _ => false,
    }
}

impl Checker {
    /// Ground local pure declarations directly stored in an inferred record
    /// export. Spreads and shorthand use their existing storage rules.
    pub(super) fn inferred_export_record_callables(
        &self, program: &ArenaProgram, expression: ExprId,
    ) -> Vec<(Name, ExprId, CallableAlias)> {
        use crate::syntax::arena::ArenaRecordFieldKind;
        let ArenaExprKind::Record(range) = program.arena.expr_kind(expression) else {
            return Vec::new();
        };
        let mut result = Vec::new();
        for field in program.arena.record_fields(range) {
            let ArenaRecordFieldKind::Named { name, value, .. } = &field.kind else {
                return Vec::new();
            };
            if !matches!(program.arena.expr_kind(*value), ArenaExprKind::Ident(_)) { continue; }
            if let Some(alias) = self.resolve_callable_alias_target(program, *value)
                && alias.kind == crate::sema::types::CallableKind::Pure
                && alias.signature.definition().is_some()
                && alias.signature.scheme().explicit_return()
                && !alias.signature.scheme().callable().is_quantified()
            {
                result.push((*name, *value, alias));
            }
        }
        result
    }

    pub(super) fn check_generic_module_alias_initializer(
        &mut self,
        program: &ArenaProgram,
        source: &str,
        expression: ExprId,
    ) -> Option<CallableAlias> {
        let ArenaExprKind::Field { base, name } = program.arena.expr_kind(expression) else {
            return None;
        };
        if self.is_inferred_variant_expr(program, expression) {
            return None;
        }
        if let ArenaExprKind::Ident(namespace) = program.arena.expr_kind(base)
            && matches!(
                self.lookup_value_binding_for_expr(program, base),
                super::ValueBindingLookup::NoSite
            )
            && super::api_spec().module(&namespace.as_str()).is_some()
        {
            return None;
        }
        if !is_module_path(program, base)
            || self.enum_qualifier(program, base).is_some()
            || self.error_family_qualifier(program, base).is_some()
        {
            return None;
        }
        let Type::Module(exports) = self.check_expr_arena(program, source, base, None) else {
            return None;
        };
        let export = exports.get(&name)?;
        let alias = self.resolve_generic_module_callable_alias(program, base, name, export)?;
        self.record_selected_function_value(program.arena.expr_span(expression), &alias.signature);
        self.expr_types.insert(program.arena.expr_span(expression), Type::Function(alias.kind));
        Some(alias)
    }

    pub(super) fn resolve_callable_alias_target(
        &self,
        program: &ArenaProgram,
        expression: ExprId,
    ) -> Option<CallableAlias> {
        let span = program.arena.expr_span(expression);
        if matches!(self.expr_types.get(&span), Some(Type::Function(_))) {
            let projected = match program.arena.expr_kind(expression) {
                ArenaExprKind::Try(inner) => self.projections.get(&program.arena.expr_span(inner)),
                _ => self.projections.get(&span),
            };
            if let Some(projection) = projected
                && let Some(target) = self.resolve_module_callable_alias(
                    program,
                    projection.receiver,
                    projection.field,
                    projection.callable.as_ref()?,
                )
            {
                return Some(target);
            }
            if let ArenaExprKind::Field { base, name } = program.arena.expr_kind(expression)
                && let Some(Type::Module(exports)) =
                    self.expr_types.get_expr(program, base)
                && let Some(export) = exports.get(&name)
                && let Some(target) =
                    self.resolve_module_callable_alias(program, base, name, export)
            {
                return Some(target);
            }
        }
        let (name, signature, kind) = match program.arena.expr_kind(expression) {
            ArenaExprKind::Ident(name) => {
                match self.lookup_value_binding_for_expr(program, expression) {
                    super::ValueBindingLookup::Found(binding) => {
                        return binding.callable_alias.clone();
                    }
                    super::ValueBindingLookup::Missing => return None,
                    super::ValueBindingLookup::NoSite => {}
                }
                if let Some(signature) = self.pures.get(&name) {
                    (name, self.local_function_signature(*signature)?, crate::sema::types::CallableKind::Pure)
                } else if let Some(signature) = self.procs.get(&name) {
                    (name, self.local_function_signature(*signature)?, crate::sema::types::CallableKind::Proc)
                } else {
                    (name, self.local_function_signature(*self.streams.get(&name)?)?, crate::sema::types::CallableKind::Stream)
                }
            }
            ArenaExprKind::Field { base, name } => {
                let ArenaExprKind::Ident(namespace) = program.arena.expr_kind(base) else {
                    return None;
                };
                match self.lookup_value_binding_for_expr(program, base) {
                    super::ValueBindingLookup::Found(binding) if binding.static_namespace => {}
                    super::ValueBindingLookup::NoSite => {}
                    super::ValueBindingLookup::Found(_) | super::ValueBindingLookup::Missing => {
                        return None;
                    }
                }
                let qualified = QualifiedName::new(namespace, name);
                if let Some(signature) = self.qualified_pures.get(&qualified).cloned() {
                    (name, signature, crate::sema::types::CallableKind::Pure)
                } else if let Some(signature) = self.qualified_procs.get(&qualified) {
                    (name, signature.clone(), crate::sema::types::CallableKind::Proc)
                } else {
                    (name, self.qualified_streams.get(&qualified)?.clone(), crate::sema::types::CallableKind::Stream)
                }
            }
            _ => return None,
        };
        Some(CallableAlias {
            name,
            signature,
            kind,
        })
    }

    pub(super) fn resolve_module_callable_alias(
        &self,
        program: &ArenaProgram,
        receiver: ExprId,
        name: Name,
        export: &ModuleExportType,
    ) -> Option<CallableAlias> {
        let static_namespace = match program.arena.expr_kind(receiver) {
            ArenaExprKind::Ident(_) => match self.lookup_value_binding_for_expr(program, receiver) {
                super::ValueBindingLookup::Found(binding) => binding.static_namespace,
                super::ValueBindingLookup::Missing => return None,
                super::ValueBindingLookup::NoSite => true,
            },
            _ => false,
        };
        if let ArenaExprKind::Ident(namespace) = program.arena.expr_kind(receiver)
            && static_namespace
        {
            let qualified = QualifiedName::new(namespace, name);
            if let Some(signature) = self.qualified_pures.get(&qualified) {
                return Some(CallableAlias {
                    name,
                    signature: signature.clone(),
                    kind: crate::sema::types::CallableKind::Pure,
                });
            }
            if let Some(signature) = self.qualified_procs.get(&qualified) {
                return Some(CallableAlias {
                    name,
                    signature: signature.clone(),
                    kind: crate::sema::types::CallableKind::Proc,
                });
            }
            if let Some(signature) = self.qualified_streams.get(&qualified) {
                return Some(CallableAlias { name, signature: signature.clone(), kind: crate::sema::types::CallableKind::Stream });
            }
        }
        let ModuleExportType::Callable { kind, sig, optional: false } = export else { return None };
        if self.collecting_effects && *kind != crate::sema::types::CallableKind::Pure {
            self.provisional_effects_read.set(true);
        }
        Some(CallableAlias {
            name,
            kind: *kind,
            signature: FunctionSig::ground(
                *kind,
                None,
                false,
                None,
                None,
                sig
                    .params
                    .iter()
                    .map(|param| FunctionParamSig {
                        schema_expectation: None,
                        name: param.name,
                        ty: param.ty.clone(),
                        defaulted: param.defaulted,
                        rest: param.rest,
                    })
                    .collect(),
                (*sig.return_ty).clone(),
                None,
                sig.effects.concrete().ok()?,
                false,
                true,
            )?,
        })
    }

    pub(super) fn resolve_generic_module_callable_alias(
        &self,
        program: &ArenaProgram,
        receiver: ExprId,
        name: Name,
        export: &ModuleExportType,
    ) -> Option<CallableAlias> {
        let ModuleExportType::GenericCallable {
            kind,
            optional: false,
        } = export
        else {
            return None;
        };
        let alias = self.resolve_module_callable_alias(program, receiver, name, export)?;
        let scheme = alias.signature.scheme();
        (alias.kind == *kind && scheme.kind() == *kind && scheme.callable().is_quantified())
        .then_some(alias)
    }

    pub(super) fn resolve_callable_alias_call(
        &self,
        program: &ArenaProgram,
        expression: ExprId,
    ) -> Option<CallableAlias> {
        if let ArenaExprKind::Field { base, name } = program.arena.expr_kind(expression)
            && name == "call"
            && let Some(alias) = self.resolve_callable_alias_call(program, base)
        {
            return Some(alias);
        }
        if let ArenaExprKind::Ident(name) = program.arena.expr_kind(expression)
            && matches!(self.lookup_value_binding_for_expr(program, expression), super::ValueBindingLookup::NoSite)
            && let Some(declaration) = self.pures.get(&name).or_else(|| self.procs.get(&name)).or_else(|| self.streams.get(&name))
            && !self.local_function_is_alias(*declaration)?
        {
            return None;
        }
        let target = self.resolve_callable_alias_target(program, expression)?;
        target.signature.is_alias.then_some(target)
    }

    fn local_function_is_alias(&self, declaration: super::FunctionDeclarationId) -> Option<bool> {
        self.declaration_inference.checked(declaration).map(|signature| signature.is_alias)
            .or_else(|| self.declaration_inference.pending(declaration).map(|signature| signature.is_alias))
    }

    pub(super) fn record_callable_alias(&mut self, span: Span, alias: &CallableAlias) {
        self.record_selected_function_value(span, &alias.signature);
        if let Some(alias) = alias.checked() {
            self.static_callable_aliases.insert(span, alias);
        }
    }

    pub(super) fn attach_callable_alias(
        &mut self,
        name: Name,
        mut alias: CallableAlias,
        initializer: Span,
    ) {
        alias.name = name;
        alias.signature.is_alias = true;
        self.record_callable_alias(initializer, &alias);
        if let Some(binding) = self
            .scopes
            .last_mut()
            .and_then(|scope| scope.get_mut(&name))
        {
            binding.callable_alias = Some(alias);
        }
    }
}
