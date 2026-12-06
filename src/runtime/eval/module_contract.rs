//! Checking a loaded module against a module contract.
//!
//! The check collects every violation instead of stopping at the first, so one
//! failed `.require(Contract)` tells the author everything to fix. Each
//! violation category has its own error facet; a failure implements the facet
//! of every category it contains.

use super::{Evaluator, LoweredValue, ModuleExportSignature, Name, RuntimeError, Span, ValueView};
use crate::sema::types::{CallableEffects, CallableType, ModuleExportType, ModuleType, Type};
use smallvec::smallvec;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;
use xsh_registry::errors::ErrorFacet;

/// One way a module fails its contract. A category is a variant here, with
/// its facet in [`ContractViolation::facet`] and its wording in
/// [`ContractViolation::describe`].
#[derive(Clone, Debug, Eq, PartialEq)]
enum ContractViolation {
    /// A required export is absent.
    Missing { expected: String },
    /// An export is present with another kind or signature.
    Mismatched {
        expected: String,
        found: String,
        reason: String,
    },
    /// An export the exact contract does not list.
    Unexpected { found: String },
}

impl ContractViolation {
    fn facet(&self) -> ErrorFacet {
        match self {
            Self::Missing { .. } => ErrorFacet::MissingExport,
            Self::Mismatched { .. } => ErrorFacet::MismatchedExport,
            Self::Unexpected { .. } => ErrorFacet::UnexpectedExport,
        }
    }

    fn describe(&self, name: Name) -> String {
        match self {
            Self::Missing { expected } => {
                format!("missing export `{name}`: expected `{expected}`")
            }
            Self::Mismatched {
                expected,
                found,
                reason,
            } => format!(
                "mismatched export `{name}`: expected `{expected}`, found `{found}` ({reason})"
            ),
            Self::Unexpected { found } => {
                format!("unexpected export `{name}`: `{found}` is not in the exact contract")
            }
        }
    }
}

/// Every violation of `contract` by `module`: the contract's entries in name
/// order, then, for an exact contract, the module's exports outside it in
/// name order. Empty means the module satisfies the contract.
fn contract_violations(
    evaluator: &Evaluator,
    module: &BTreeMap<Arc<str>, LoweredValue>,
    contract: &ModuleType,
    contracts: &std::collections::BTreeMap<Vec<crate::sema::constants::SchemaComponent>, crate::sema::check::CheckedCallableContract>,
    span: Span,
) -> Result<Vec<(Name, ContractViolation)>, RuntimeError> {
    let mut violations = Vec::new();
    for (name, expected) in contract.iter() {
        let Some(value) = module.get::<str>(name.as_str().as_str()) else {
            if !expected.optional() {
                violations.push((
                    *name,
                    ContractViolation::Missing {
                        expected: render_contract_entry(*name, expected),
                    },
                ));
            }
            continue;
        };
        if let Some(reason) = export_mismatch(evaluator, value, expected, *name, contracts, span)? {
            violations.push((
                *name,
                ContractViolation::Mismatched {
                    expected: render_contract_entry(*name, expected),
                    found: render_found_export(evaluator, *name, value),
                    reason,
                },
            ));
        }
    }
    if contract.exact {
        for (exported, value) in module {
            let name = Name::intern(exported.as_ref());
            if !contract.contains_key(&name) {
                violations.push((
                    name,
                    ContractViolation::Unexpected {
                        found: render_found_export(evaluator, name, value),
                    },
                ));
            }
        }
    }
    Ok(violations)
}

fn export_mismatch(
    evaluator: &Evaluator,
    value: &LoweredValue,
    expected: &ModuleExportType,
    name: Name,
    contracts: &std::collections::BTreeMap<Vec<crate::sema::constants::SchemaComponent>, crate::sema::check::CheckedCallableContract>,
    span: Span,
) -> Result<Option<String>, RuntimeError> {
    Ok(match (expected, value) {
        (ModuleExportType::Value { .. }, value) if evaluator.holds_foreign_stream(value) => {
            Some("it holds a stream, and a stream cannot leave the evaluator that runs the module".to_string())
        }
        (ModuleExportType::Value { ty, .. }, value) => {
            let component = crate::sema::constants::SchemaComponent::Field(name);
            let has_schema_contract = contracts.keys().any(|path| path.first() == Some(&component));
            match (ty, value) {
                (Type::Callable(expected), LoweredValue::Callable(_)) => {
                    let requirement = evaluator.value_callable_schema_requirement(evaluator.indexed_program.as_deref(), ValueView::Lowered(value), contracts.get([component].as_slice()), span)?;
                    callable_entry_mismatch(evaluator, value, expected.kind, &expected.sig, requirement, name, contracts, span)?
                }
                _ if has_schema_contract && evaluator.module_value_matches_with_contracts(ValueView::Lowered(value), ty, contracts, &mut smallvec![component], span)? => None,
                _ if !has_schema_contract && evaluator.module_value_matches(ValueView::Lowered(value), ty, span)? => None,
                _ if matches!(value, LoweredValue::Callable(_)) => {
                    Some("the contract declares a value, the module exports a callable".to_string())
                }
                _ => Some("the value type differs".to_string()),
            }
        }
        (ModuleExportType::Callable { kind, sig, .. }, LoweredValue::Callable(_)) => {
            let component = crate::sema::constants::SchemaComponent::Field(name);
            let requirement = evaluator.value_callable_schema_requirement(evaluator.indexed_program.as_deref(), ValueView::Lowered(value), contracts.get([component].as_slice()), span)?;
            callable_entry_mismatch(evaluator, value, *kind, sig, requirement, name, contracts, span)?
        }
        (ModuleExportType::Callable { .. }, _) => {
            Some("the contract declares a callable, the module exports a value".to_string())
        }
        (ModuleExportType::GenericCallable { kind, .. }, _) => {
            if evaluator.retained_generic_callable_matches(evaluator.indexed_program.as_deref(), ValueView::Lowered(value), *kind, span)? {
                None
            } else {
                Some("the contract declares a generic callable, the module exports a different value kind".to_string())
            }
        }
    })
}

/// A callable entry, exported as a function or as a value, is held to the
/// contract's schema declarations when the caller found a schema requirement
/// the export must keep, and otherwise to [`callable_export_mismatch`].
#[allow(clippy::too_many_arguments)]
fn callable_entry_mismatch(
    evaluator: &Evaluator,
    value: &LoweredValue,
    kind: crate::sema::types::CallableKind,
    sig: &CallableType,
    requirement: Option<&crate::sema::check::CheckedCallableContract>,
    name: Name,
    contracts: &std::collections::BTreeMap<Vec<crate::sema::constants::SchemaComponent>, crate::sema::check::CheckedCallableContract>,
    span: Span,
) -> Result<Option<String>, RuntimeError> {
    let component = crate::sema::constants::SchemaComponent::Field(name);
    if requirement.is_none() {
        return callable_export_mismatch(evaluator, value, kind, sig, span);
    }
    let ty = Type::Callable(crate::sema::types::Composite::new(crate::sema::types::TypedCallable { kind, sig: sig.clone() }));
    Ok((!evaluator.module_value_matches_with_contracts(ValueView::Lowered(value), &ty, contracts, &mut smallvec![component], span)?)
        .then(|| "the export does not satisfy the contract's schema declarations".to_string()))
}

fn callable_export_mismatch(
    evaluator: &Evaluator,
    value: &LoweredValue,
    kind: crate::sema::types::CallableKind,
    sig: &CallableType,
    span: Span,
) -> Result<Option<String>, RuntimeError> {
    let LoweredValue::Callable(function) = value else {
        return Ok(Some("the contract declares a callable, the module exports a value".to_string()));
    };
    let found = function.kind();
    if kind != found {
        return Ok(Some(crate::sema::types::callable_kind_mismatch(kind, found)));
    }
    if function.instance().is_none()
        && let Some(captured) = evaluator.lookup_module_export_signature(function.identity())
    {
        if captured.kind != kind {
            return Err(RuntimeError::new("indexed-ir", "captured callable kind disagrees with its value").with_span(span));
        }
        return Ok(callable_signature_mismatch(&captured.sig, sig, kind));
    }
    if evaluator.retained_callable_lacks_instance(evaluator.indexed_program.as_deref(), ValueView::Lowered(value), span)? {
        return Ok(Some("the export is generalized and has no instance for the contract's signature".to_string()));
    }
    let actual = evaluator.retained_callable_type(evaluator.indexed_program.as_deref(), ValueView::Lowered(value), span)?
        .ok_or_else(|| RuntimeError::new("indexed-ir", "callable export has no retained signature").with_span(span))?;
    Ok(callable_signature_mismatch(&actual.sig, sig, kind))
}

fn callable_signature_mismatch(
    found: &CallableType,
    expected: &CallableType,
    kind: crate::sema::types::CallableKind,
) -> Option<String> {
    if kind == crate::sema::types::CallableKind::Pure
        && !matches!(found.effects.concrete(), Ok(Some(_)))
    {
        let mut normalized = found.clone();
        normalized.effects = CallableEffects::finite([]);
        return crate::sema::types::contract_signature_mismatch(&normalized, expected);
    }
    crate::sema::types::contract_signature_mismatch(found, expected)
}

fn render_callable(keyword: &str, name: Name, sig: &CallableType) -> String {
    let mut text = format!("export {keyword} {name}(");
    for (index, param) in sig.params.iter().enumerate() {
        if index > 0 {
            text.push_str(", ");
        }
        if param.rest {
            text.push_str("...");
        }
        let _ = write!(text, "{}: {}", param.name, param.ty);
        if param.defaulted {
            text.push_str(" = ...");
        }
    }
    text.push(')');
    if let Some(effects) = crate::sema::types::render_effects(sig) {
        let _ = write!(text, " {effects}");
    }
    let _ = write!(text, " -> {}", sig.return_ty);
    text
}

fn render_contract_entry(name: Name, entry: &ModuleExportType) -> String {
    match entry {
        ModuleExportType::Value { ty, .. } => format!("export let {name}: {ty}"),
        ModuleExportType::Callable { kind, sig, .. } => render_callable(callable_keyword(*kind), name, sig),
        ModuleExportType::GenericCallable { kind, .. } => format!("export {} {name}(...)", match kind {
            crate::sema::types::CallableKind::Pure => "pure",
            crate::sema::types::CallableKind::Proc => "proc",
            crate::sema::types::CallableKind::Stream => "stream",
        }),
    }
}

fn callable_keyword(kind: crate::sema::types::CallableKind) -> &'static str {
    match kind { crate::sema::types::CallableKind::Pure => "pure", crate::sema::types::CallableKind::Proc => "proc", crate::sema::types::CallableKind::Stream => "stream" }
}

fn render_found_export(evaluator: &Evaluator, name: Name, value: &LoweredValue) -> String {
    let (value_keyword, function) = match value {
        LoweredValue::Callable(function) => (callable_keyword(function.kind()), function),
        value => return format!("export let {name}: {}", value.type_name()),
    };
    match evaluator.lookup_module_export_signature(function.identity()) {
        Some(ModuleExportSignature { kind, sig }) => {
            render_callable(callable_keyword(*kind), name, sig)
        }
        None => format!("export {value_keyword} {name}"),
    }
}

/// Checks `module` against `contract`. The failure is a `schema` error at
/// `path` whose message lists every violation and whose facets are those of
/// the violation categories present.
pub(super) fn require_module_contract(
    evaluator: &Evaluator,
    module: &BTreeMap<Arc<str>, LoweredValue>,
    contract: &ModuleType,
    path: &str,
    span: Span,
) -> Result<(), RuntimeError> {
    require_module_contract_with_schemas(evaluator, module, contract, &BTreeMap::new(), path, span)
}

pub(super) fn require_module_contract_with_schemas(
    evaluator: &Evaluator,
    module: &BTreeMap<Arc<str>, LoweredValue>,
    contract: &ModuleType,
    contracts: &BTreeMap<Vec<crate::sema::constants::SchemaComponent>, crate::sema::check::CheckedCallableContract>,
    path: &str,
    span: Span,
) -> Result<(), RuntimeError> {
    let violations = contract_violations(evaluator, module, contract, contracts, span)?;
    if violations.is_empty() {
        return Ok(());
    }
    let mut facets: Vec<String> = Vec::new();
    for (_, violation) in &violations {
        let facet = violation.facet().name();
        if !facets.iter().any(|known| known == facet) {
            facets.push(facet.to_string());
        }
    }
    let details = violations
        .iter()
        .map(|(name, violation)| violation.describe(*name))
        .collect::<Vec<_>>()
        .join("; ");
    let mut error = RuntimeError::new(
        "schema",
        format!("schema check failed at {path}: module does not satisfy its contract: {details}"),
    )
    .with_span(span);
    error.facets = facets;
    Err(error)
}
