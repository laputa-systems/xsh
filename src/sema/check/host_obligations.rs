use super::{ArenaCallArg, ArenaProgram, Checker, DiagnosticCode, MethodSig, Span, Type, api_spec};
use crate::sema::arguments::ExpandedArgument;
use crate::sema::builtin_templates::BuiltinInstantiation;
use crate::sema::constraints::{ConstraintResolutionError, TypeConstraints};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::OnceLock;

fn method_candidates(name: &str) -> Vec<&'static MethodSig> {
    static INDEX: OnceLock<BTreeMap<&'static str, Vec<&'static MethodSig>>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut index = BTreeMap::<_, Vec<_>>::new();
        for (_, methods) in api_spec().method_entries() {
            for method in methods {
                index.entry(method.name).or_default().extend(method.overloads.iter().filter(|overload| overload.receiver_ty.is_some()));
            }
        }
        index
    }).get(name).cloned().unwrap_or_default()
}

#[derive(Clone, Default)]
pub(in super::super) struct HostObligations(Vec<HostObligation>);

#[derive(Clone)]
struct HostObligation {
    receiver: Type,
    result: Type,
    expected: Option<Type>,
    arguments: Vec<ExpandedArgument>,
    candidates: Vec<&'static MethodSig>,
    span: Span,
}

impl HostObligation {
    fn dependencies(&self, constraints: &TypeConstraints) -> Result<BTreeSet<Span>, ConstraintResolutionError> {
        std::iter::once(&self.receiver)
            .chain(std::iter::once(&self.result))
            .chain(self.expected.as_ref())
            .chain(self.arguments.iter().map(|argument| &argument.ty))
            .map(|ty| constraints.unresolved(ty))
            .collect::<Result<Vec<_>, _>>()
            .map(|dependencies| dependencies.into_iter().flatten().collect())
    }

    fn select(&mut self, constraints: &mut TypeConstraints) -> bool {
        let mut probes = self.candidates.iter().filter_map(|candidate| {
            let mut probe = constraints.clone();
            let instance = BuiltinInstantiation::new(
                &candidate.sig,
                candidate.receiver_ty.as_ref(),
                Some(&self.receiver),
                &mut probe,
                self.span,
            ).ok()?;
            let params = crate::sema::builtin_templates::callable_parameters(&instance.signature);
            let binding = crate::sema::arguments::bind_static_arguments(&params, &self.arguments).ok()?;
            for (argument, slot) in self.arguments.iter().zip(binding.argument_slots) {
                if probe.constrain_context(&params[slot].ty, &argument.ty, argument.span).is_err() {
                    return None;
                }
            }
            Some((*candidate, instance, probe))
        }).collect::<Vec<_>>();
        let competing_domains = probes.iter().filter_map(|(candidate, _, _)| {
            (probes.iter().filter(|(other, _, _)| other.receiver_ty == candidate.receiver_ty).count() > 1)
                .then_some(candidate.receiver_ty.as_ref())
                .flatten()
        }).cloned().collect::<Vec<_>>();
        probes.retain_mut(|(candidate, instance, probe)| {
            if candidate.receiver_ty.as_ref().is_some_and(|receiver| competing_domains.contains(receiver)) {
                return true;
            }
            if self.expected.as_ref().is_some_and(|expected| instance.constrain_result(expected, probe, self.span).is_err())
                || probe.constrain(&self.result, &instance.signature.return_ty, self.span).is_err()
            {
                return false;
            }
            true
        });
        self.candidates = probes.iter().map(|(candidate, _, _)| *candidate).collect();
        if probes.len() == 1 {
            *constraints = probes.pop().expect("one surviving candidate has a substitution").2;
            true
        } else {
            false
        }
    }
}

impl Checker {
    pub(in super::super) fn check_inferred_host_method(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        base: crate::syntax::arena::ExprId,
        receiver: Type,
        name: &str,
        args: &[ArenaCallArg],
        span: Span,
        expected: Option<&Type>,
    ) -> Type {
        let candidates = method_candidates(name);
        let registered = !candidates.is_empty();
        let signatures = candidates.iter().map(|method| (*method).clone()).collect::<Vec<_>>();
        for (index, argument) in args.iter().enumerate() {
            let expected = super::common_method_overload_expected_arena(args, &signatures, index);
            self.check_call_arg_arena(arena, source, &argument.kind, expected.as_ref());
        }
        let Ok(arguments) = crate::sema::arguments::expand_named_arguments(arena, args, |expression| {
            self.expr_types.get(&arena.arena.expr(expression).span).cloned()
        }) else {
            self.error(span, "method receiver needs an annotation", DiagnosticCode::CheckLocalInference);
            return Type::Invalid;
        };
        let result = self.type_constraints.fresh(span);
        let mut obligation = HostObligation { receiver: receiver.clone(), result: result.clone(), expected: expected.cloned(), arguments, candidates, span };
        if obligation.select(&mut self.type_constraints) {
            let receiver = self.type_constraints.resolve(&receiver).expect("selected host receiver belongs to its checker");
            return self.check_method_dispatch_arena(arena, source, base, receiver, name, args, span, expected);
        }
        if self.collecting_local_constraints() {
            self.local_inference.host_obligations.0.push(obligation);
            result
        } else {
            let (message, code) = if !registered {
                ("no registered method has this name", DiagnosticCode::CheckUnknownMethod)
            } else if obligation.candidates.is_empty() {
                ("no registered method matches this body contract", DiagnosticCode::CheckTypeMismatch)
            } else {
                ("method receiver has no unique registered operation", DiagnosticCode::CheckAmbiguousOverload)
            };
            self.error(span, message, code);
            Type::Invalid
        }
    }

    pub(in super::super) fn solve_host_obligations(&mut self) -> Result<(), ConstraintResolutionError> {
        let mut pending = std::mem::take(&mut self.local_inference.host_obligations.0)
            .into_iter().map(Some).collect::<Vec<_>>();
        let mut watchers = BTreeMap::<Span, BTreeSet<usize>>::new();
        let mut queue = (0..pending.len()).collect::<VecDeque<_>>();
        let mut queued = (0..pending.len()).collect::<BTreeSet<_>>();
        for (index, obligation) in pending.iter().enumerate() {
            for dependency in obligation.as_ref().expect("pending obligation").dependencies(&self.type_constraints)? {
                watchers.entry(dependency).or_default().insert(index);
            }
        }
        while let Some(index) = queue.pop_front() {
            queued.remove(&index);
            let Some(obligation) = &mut pending[index] else { continue };
            let dependencies = obligation.dependencies(&self.type_constraints)?;
            if obligation.select(&mut self.type_constraints) {
                pending[index] = None;
                for dependency in dependencies {
                    if let Some(dependents) = watchers.remove(&dependency) {
                        for dependent in dependents {
                            if pending[dependent].is_some() && queued.insert(dependent) {
                                queue.push_back(dependent);
                            }
                        }
                    }
                }
            } else {
                for dependency in dependencies {
                    watchers.entry(dependency).or_default().insert(index);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_dispatch_preserves_receiver_resolution_error_categories() {
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), "\"x\"\n");
        parsed.arena.symbol_owner().with_current(|| {
            let span = Span::at(crate::source::SourceId::new(0), 0);
            let base = crate::syntax::arena::ExprId::from_index(0);
            let mut checker = Checker::new(crate::sema::check::CheckOptions::default());
            let mut deep = checker.type_constraints.fresh(span);
            for _ in 0..300 {
                deep = Type::List(Box::new(deep));
            }
            checker.check_method_dispatch_arena(&parsed.arena, "\"x\"\n", base, deep, "trim", &[], span, None);
            assert!(checker.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckLocalInference)));
            let mut foreign = TypeConstraints::default();
            let receiver = foreign.fresh(span);
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                checker.check_method_dispatch_arena(&parsed.arena, "\"x\"\n", base, receiver, "trim", &[], span, None);
            })).is_err());
        });
    }

    #[test]
    fn host_result_context_does_not_choose_overloads_within_one_receiver_domain() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let span = Span::at(crate::source::SourceId::new(0), 0);
            let string = &api_spec().method_overloads(crate::modules::signature::MethodReceiver::Str, "trim").unwrap()[0];
            let mut bytes = string.clone();
            bytes.sig.return_ty = Type::Bytes;
            let bytes = Box::leak(Box::new(bytes));
            let mut constraints = TypeConstraints::default();
            let receiver = constraints.fresh(span);
            let mut obligation = HostObligation {
                receiver: receiver.clone(),
                result: Type::Str,
                expected: Some(Type::Str),
                arguments: Vec::new(),
                candidates: vec![string, bytes],
                span,
            };
            assert!(!obligation.select(&mut constraints));
            assert_eq!(obligation.candidates.len(), 2);
            assert_eq!(constraints.resolve(&receiver), Ok(receiver));
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), "");
            let overloads = [string.clone(), bytes.clone()];
            for context in [Type::Str, Type::Bytes] {
                let mut checker = Checker::new(crate::sema::check::CheckOptions::default());
                checker.boundary.current_return = Some(crate::sema::check::ReturnContext::Function(context));
                checker.choose_method_sig_arena(&parsed.arena, "", "trim", &[], &overloads, span);
                assert!(checker.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckAmbiguousOverload)));
            }
        });
    }

    #[test]
    fn host_obligation_dependencies_preserve_depth_and_foreign_variable_errors() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let span = Span::at(crate::source::SourceId::new(0), 0);
            let mut checker = Checker::new(crate::sema::check::CheckOptions::default());
            let mut deep = checker.type_constraints.fresh(span);
            for _ in 0..300 {
                deep = Type::List(Box::new(deep));
            }
            let mut foreign = TypeConstraints::default();
            for (receiver, expected) in [
                (deep, ConstraintResolutionError::TypeDepth),
                (foreign.fresh(span), ConstraintResolutionError::ForeignVariable),
            ] {
                checker.local_inference.host_obligations.0.push(HostObligation {
                    receiver,
                    result: Type::Unit,
                    expected: None,
                    arguments: Vec::new(),
                    candidates: Vec::new(),
                    span,
                });
                assert_eq!(checker.solve_host_obligations(), Err(expected));
            }
        });
    }
}
