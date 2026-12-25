use crate::sema::types::Composite;
use crate::sema::schemes::MethodRequirementKind;
use crate::sema::types::{ModuleExportType, Type};
use crate::symbol::Name;
use crate::syntax::node::Effect;
use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use xsh_registry::signature as registry;

pub use registry::{
    ApiArgCheck, ApiDocs, CodecSchemaIntrinsic, ImplBinding, LabelRule, MethodReceiver, ScriptImpl, SemanticRule,
};
pub use xsh_registry::RuntimeOp;

#[derive(Clone, Debug)]
pub struct ApiSpec {
    modules: Vec<ModuleEntry>,
    module_index: FxHashMap<&'static str, usize>,
    methods: Vec<MethodReceiverSig>,
    registered_method_locations: Vec<(usize, usize, usize)>,
    registered_function_locations: Vec<(usize, usize, usize)>,
    /// Reverse map from a `RuntimeOp` to its `module.function` spelling, for
    /// `module.call`/`module.result` trace event names.
    op_names: FxHashMap<RuntimeOp, String>,
}

impl ApiSpec {
    /// The embedded implementation bound to a script-backed method spelling.
    ///
    /// Lowering sees a method by name only — the receiver's runtime kind is not
    /// known when the call is encoded — so a spelling that two receivers bind
    /// to different implementations cannot be routed unambiguously. The
    /// registry test below rejects that case rather than letting lowering pick
    /// one arbitrarily.
    pub fn script_method_impl(&self, method: &str) -> Option<ScriptImpl> {
        static BY_METHOD: OnceLock<BTreeMap<&'static str, ScriptImpl>> = OnceLock::new();
        BY_METHOD
            .get_or_init(|| {
                let mut by_method = BTreeMap::new();
                for receiver in &self.methods {
                    for named in &receiver.methods {
                        for overload in &named.overloads {
                            if let Some(script) = overload.sig.script_impl() {
                                by_method.insert(named.name, script);
                            }
                        }
                    }
                }
                by_method
            })
            .get(method)
            .copied()
    }

    /// Every embedded implementation binding, as `(public owner, entry, impl)`.
    ///
    /// `owner` is a module name for module functions and a receiver name for
    /// methods. `entry` is the public spelling the binding serves.
    pub fn script_impls(&self) -> Vec<(&'static str, &'static str, ScriptImpl)> {
        let mut impls = Vec::new();
        for module in &self.modules {
            for function in &module.sig.functions {
                for overload in &function.overloads {
                    if let Some(script) = overload.script_impl() {
                        impls.push((module.name, function.name, script));
                    }
                }
            }
        }
        for receiver in &self.methods {
            for method in &receiver.methods {
                for overload in &method.overloads {
                    if let Some(script) = overload.sig.script_impl() {
                        impls.push((
                            registry::receiver_name(receiver.receiver),
                            method.name,
                            script,
                        ));
                    }
                }
            }
        }
        impls
    }

    fn from_canonical_registry() -> Self {
        let spec = registry::api_spec();
        let modules: Vec<_> = spec.modules.iter().map(convert_module_entry).collect();
        let methods: Vec<_> = spec.methods.iter().map(convert_method_receiver_sig).collect();
        let registered_method_locations = methods.iter().enumerate().flat_map(|(receiver, entry)| {
            entry.methods.iter().enumerate().flat_map(move |(method, named)| {
                (0..named.overloads.len()).map(move |overload| (receiver, method, overload))
            })
        }).collect();
        let registered_function_locations = modules.iter().enumerate().flat_map(|(module, entry)| {
            entry.sig.functions.iter().enumerate().flat_map(move |(function, named)| {
                (0..named.overloads.len()).map(move |overload| (module, function, overload))
            })
        }).collect();
        let module_index = modules
            .iter()
            .enumerate()
            .map(|(index, entry)| (entry.name, index))
            .collect();
        let mut op_names = FxHashMap::default();
        for entry in &modules {
            for function in &entry.sig.functions {
                for overload in &function.overloads {
                    op_names
                        .entry(overload.op)
                        .or_insert_with(|| format!("{}.{}", entry.name, function.name));
                }
            }
        }
        for receiver in &methods {
            let receiver_name = match receiver.receiver {
                MethodReceiver::FsRoot => "FsRoot",
                MethodReceiver::FsFile => "FsFile",
                MethodReceiver::SharedMap => "SharedMap",
                MethodReceiver::SqliteDb => "SqliteDb",
                MethodReceiver::TcpListener => "TcpListener",
                MethodReceiver::TcpConnection => "TcpConnection",
                MethodReceiver::UdpSocket => "UdpSocket",
                MethodReceiver::HttpStream => "HttpStream",
                MethodReceiver::Http2Connection => "Http2Connection",
                _ => continue,
            };
            for method in &receiver.methods {
                for overload in &method.overloads {
                    op_names
                        .entry(overload.sig.op)
                        .or_insert_with(|| format!("{receiver_name}.{}", method.name));
                }
            }
        }
        Self {
            modules,
            module_index,
            methods,
            registered_method_locations,
            registered_function_locations,
            op_names,
        }
    }

    /// The public callable spelling for a native operation. Root receiver
    /// methods retain operation IDs while publishing their receiver API identity.
    pub fn op_trace_name(&self, op: RuntimeOp) -> Option<&str> {
        self.op_names.get(&op).map(String::as_str)
    }

    pub fn docs(&self, id: &str) -> Option<&ApiDocs> {
        registry::api_spec().docs(id)
    }

    pub fn docs_entries(&self) -> impl Iterator<Item = (&str, &ApiDocs)> {
        registry::api_spec().docs_entries()
    }

    #[allow(dead_code)]
    pub fn module_entries(&self) -> impl Iterator<Item = (&'static str, &ModuleSig)> {
        self.modules.iter().map(|entry| (entry.name, &entry.sig))
    }

    pub fn module_names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.modules.iter().map(|entry| entry.name)
    }

    pub fn is_standard_module(&self, name: &str) -> bool {
        self.module_index.contains_key(name)
    }

    #[allow(dead_code)]
    pub fn method_entries(&self) -> impl Iterator<Item = (MethodReceiver, &[NamedMethodSigs])> {
        self.methods
            .iter()
            .map(|entry| (entry.receiver, entry.methods.as_slice()))
    }

    pub fn module(&self, name: &str) -> Option<&ModuleSig> {
        self.module_index
            .get(name)
            .and_then(|index| self.modules.get(*index))
            .map(|entry| &entry.sig)
    }

    pub fn module_overloads(&self, module: &str, name: &str) -> Option<&[ModuleFnSig]> {
        self.module(module)
            .and_then(|module| module.function_overloads(name))
    }

    pub fn module_op(&self, module: &str, name: &str) -> Option<RuntimeOp> {
        self.module_overloads(module, name)
            .and_then(|overloads| overloads.first())
            .map(|sig| sig.op)
    }

    pub(crate) fn uniform_module_effects(&self, module: &str, name: &str) -> Option<&'static [Effect]> {
        let (first, rest) = self.module_overloads(module, name)?.split_first()?;
        rest.iter().all(|overload| overload.effects == first.effects).then_some(first.effects)
    }

    pub fn method_overloads(&self, receiver: MethodReceiver, name: &str) -> Option<&[MethodSig]> {
        self.methods
            .iter()
            .find(|entry| entry.receiver == receiver)
            .and_then(|entry| entry.methods.iter().find(|method| method.name == name))
            .map(|method| method.overloads.as_slice())
    }

    pub(crate) fn method_family_id(
        &self,
        receiver: MethodReceiver,
        name: &str,
        signature: &MethodSig,
    ) -> Option<registry::MethodFamilyId> {
        let overload = self.method_overloads(receiver, name)?.iter()
            .position(|candidate| std::ptr::eq(candidate, signature))?;
        registry::api_spec().method_family_id(receiver, name, overload)
    }

    #[cfg(test)]
    pub(crate) fn registered_method_id(
        &self,
        receiver: MethodReceiver,
        name: &str,
        signature: &MethodSig,
    ) -> Option<registry::RegisteredMethodId> {
        let overload = self.method_overloads(receiver, name)?.iter()
            .position(|candidate| std::ptr::eq(candidate, signature))?;
        registry::api_spec().registered_method_id(receiver, name, overload)
    }

    pub(crate) fn registered_method(
        &self,
        id: registry::RegisteredMethodId,
    ) -> Option<(MethodReceiver, &'static str, &MethodSig)> {
        let (receiver, method, overload) = *self.registered_method_locations.get(id.raw() as usize)?;
        let receiver = self.methods.get(receiver)?;
        let method = receiver.methods.get(method)?;
        Some((receiver.receiver, method.name, method.overloads.get(overload)?))
    }

    pub(crate) fn named_method_id(&self, name: &str) -> Option<registry::NamedMethodId> {
        registry::api_spec().named_method_id(name)
    }

    pub(crate) fn named_method_name(&self, id: registry::NamedMethodId) -> Option<&'static str> {
        registry::api_spec().named_method_name(id)
    }

    pub(crate) fn registered_function(
        &self,
        id: registry::RegisteredFunctionId,
    ) -> Option<(&'static str, &'static str, &ModuleFnSig)> {
        let (module, function, overload) = *self.registered_function_locations.get(id.raw() as usize)?;
        let module = self.modules.get(module)?;
        let function = module.sig.functions.get(function)?;
        Some((module.name, function.name, function.overloads.get(overload)?))
    }

    pub(crate) fn overloaded_function_id(&self, module: &str, name: &str) -> Option<registry::OverloadedFunctionId> {
        registry::api_spec().overloaded_function_id(module, name)
    }

    pub(crate) fn overloaded_function_name(&self, id: registry::OverloadedFunctionId) -> Option<(&'static str, &'static str)> {
        registry::api_spec().overloaded_function_name(id)
    }

    pub(crate) fn function_requirement_members(
        &self,
        id: registry::OverloadedFunctionId,
    ) -> impl Iterator<Item = (registry::RegisteredFunctionId, &ModuleFnSig)> + '_ {
        registry::api_spec().overloaded_function_member_ids(id).iter().copied().filter_map(|member| {
            self.registered_function(member).map(|(_, _, signature)| (member, signature))
        })
    }

    pub(crate) fn function_requirement_contract(&self, id: registry::OverloadedFunctionId) -> Option<FunctionRequirementContract<'_>> {
        let mut members = self.function_requirement_members(id);
        let (_, first) = members.next()?;
        let coherent = first.binding == ImplBinding::Native
            && first.arg_check == ApiArgCheck::Standard
            && first.semantic_rule == SemanticRule::Standard
            && !first.command
            && !first.return_ty.contains_builtin_parameter()
            && first.params.iter().all(|parameter| !parameter.ty.contains_builtin_parameter());
        let uniform = members.all(|(_, member)| {
            member.op == first.op && member.return_ty == first.return_ty && member.pure == first.pure
                && member.effects == first.effects && member.command == first.command
                && member.arg_check == first.arg_check && member.semantic_rule == first.semantic_rule
                && member.binding == first.binding && member.discardable == first.discardable
                && member.params.len() == first.params.len()
                && member.params.iter().zip(&first.params).all(|(member, first)| {
                    member.name == first.name && member.defaulted == first.defaulted && member.label == first.label
                        && !member.ty.contains_builtin_parameter()
                })
        });
        (coherent && uniform).then_some(FunctionRequirementContract {
            op: first.op, return_ty: &first.return_ty, parameters: &first.params,
        })
    }

    pub(crate) fn select_function_requirement(
        &self,
        id: registry::OverloadedFunctionId,
        argument_slots: &[u32],
        arguments: &[Type],
    ) -> FunctionSelection {
        if argument_slots.len() != arguments.len()
            || arguments.iter().any(|argument| argument.contains_any() || argument.contains_recovery())
        {
            return FunctionSelection::Unsupported;
        }
        let mut selected = None;
        for (member, signature) in self.function_requirement_members(id) {
            let mut supplied = BTreeSet::new();
            let fits = arguments.iter().zip(argument_slots).all(|(argument, &slot)| {
                let slot = slot as usize;
                signature.params.get(slot).is_some_and(|parameter| supplied.insert(slot) && module_argument_fits_parameter(argument, &parameter.ty))
            });
            if !fits || signature.params.iter().enumerate().any(|(slot, parameter)| !parameter.defaulted && !supplied.contains(&slot)) {
                continue;
            }
            if selected.replace(member).is_some() { return FunctionSelection::Ambiguous; }
        }
        selected.map_or(FunctionSelection::Unsupported, FunctionSelection::Selected)
    }

    pub(crate) fn method_requirement_members<'a>(
        &'a self,
        kind: MethodRequirementKind,
    ) -> impl Iterator<Item = (registry::RegisteredMethodId, MethodReceiver, &'static str, &'a MethodSig)> + 'a {
        kind.members().iter().copied().filter_map(|id| {
            self.registered_method(id).map(|(receiver, name, signature)| (id, receiver, name, signature))
        })
    }

    pub(crate) fn method_requirement_member_count(&self, kind: MethodRequirementKind) -> usize {
        kind.members().len()
    }

    pub(crate) fn method_requirement_result(&self, kind: MethodRequirementKind) -> Option<MethodFamilyResult> {
        if let MethodRequirementKind::Function(function) = kind {
            return self.function_requirement_contract(function).map(|contract| MethodFamilyResult::UniformGround(contract.return_ty.clone()));
        }
        let mut members = self.method_requirement_members(kind);
        let (_, _, name, first) = members.next()?;
        let mut uniform = true;
        let mut selected = first.sig.params.is_empty() && first.sig.pure && first.sig.effects.is_empty()
            && first.receiver_ty.as_ref() == Some(&first.sig.return_ty);
        for (_, _, candidate_name, candidate) in members {
            if candidate_name != name || candidate.sig.pure != first.sig.pure || candidate.sig.effects != first.sig.effects { return None; }
            uniform &= candidate.sig.return_ty == first.sig.return_ty;
            selected &= candidate.sig.params.is_empty() && candidate.sig.op == first.sig.op
                && candidate.receiver_ty.as_ref() == Some(&candidate.sig.return_ty);
        }
        if uniform && !first.sig.return_ty.contains_builtin_parameter() { Some(MethodFamilyResult::UniformGround(first.sig.return_ty.clone())) }
        else if selected && matches!(kind, MethodRequirementKind::Family(_)) || matches!(kind, MethodRequirementKind::Named(_)) { Some(MethodFamilyResult::SelectedSignature) }
        else { None }
    }

    pub(crate) fn method_requirement_return_type(
        &self,
        kind: MethodRequirementKind,
        method: registry::RegisteredMethodId,
        receiver_type: &Type,
    ) -> Option<Type> {
        let (_, _, signature) = self.registered_method(method)?;
        match kind {
            MethodRequirementKind::Family(_) => Some(signature.sig.return_ty.clone()),
            MethodRequirementKind::Named(_) => {
                let (_, name, _) = self.registered_method(method)?;
                let (_, actual) = self.selection_receiver(name, receiver_type);
                crate::sema::builtin_templates::concrete_method_signature(signature, actual).map(|signature| signature.return_ty)
            }
            MethodRequirementKind::Function(_) => None,
        }
    }

    pub(crate) fn method_requirement_returns_paths(&self, kind: MethodRequirementKind) -> bool {
        matches!(self.method_requirement_result(kind), Some(MethodFamilyResult::SelectedSignature))
            && self.method_requirement_members(kind).all(|(_, _, _, member)| member.sig.return_ty == Type::Path || member.sig.return_ty == Type::rel_path())
    }

    fn selection_receiver<'t>(&self, name: &str, receiver_type: &'t Type) -> (Option<MethodReceiver>, &'t Type) {
        let mut actual = receiver_type;
        loop {
            match actual {
                Type::Validated(validated) => {
                    if let Some(receiver) = validated.validation().method_receiver()
                        && self.method_overloads(receiver, name).is_some()
                    { return (Some(receiver), actual); }
                    actual = validated.base();
                }
                _ => return (None, actual),
            }
        }
    }

    pub(crate) fn select_method_requirement(
        &self,
        kind: MethodRequirementKind,
        receiver_type: &Type,
        argument_slots: &[u32],
        arguments: &[Type],
    ) -> MethodFamilySelection {
        if matches!(kind, MethodRequirementKind::Function(_)) {
            return MethodFamilySelection::Unsupported;
        }
        if argument_slots.len() != arguments.len()
            || receiver_type.contains_any()
            || receiver_type.contains_recovery()
            || arguments.iter().any(|argument| argument.contains_any() || argument.contains_recovery())
        {
            return MethodFamilySelection::Unsupported;
        }
        let Some((_, _, name, _)) = self.method_requirement_members(kind).next() else { return MethodFamilySelection::Unsupported; };
        let (domain, actual) = self.selection_receiver(name, receiver_type);
        let mut selected = None;
        for (id, receiver, _, signature) in self.method_requirement_members(kind) {
            if domain.map_or_else(|| method_receiver_for_type(actual) != Some(receiver), |domain| receiver != domain) { continue; }
            let instantiated;
            let parameters = match kind {
                MethodRequirementKind::Family(_) => &signature.sig.params,
                MethodRequirementKind::Named(_) => {
                    let Some(concrete) = crate::sema::builtin_templates::concrete_method_signature(signature, actual) else { continue };
                    instantiated = concrete.params;
                    &instantiated
                }
                MethodRequirementKind::Function(_) => continue,
            };
            let mut supplied = BTreeSet::new();
            let mut fits = true;
            for (argument, &slot) in arguments.iter().zip(argument_slots) {
                let slot = slot as usize;
                let Some(parameter) = parameters.get(slot) else { fits = false; break; };
                let checked_map_key = matches!(crate::sema::builtin_templates::registered_argument_check(Some(actual), slot, &parameter.ty), Some(crate::sema::schemes::RegisteredArgumentCheck::UIntMapKey))
                    && argument.unvalidated() == &Type::Int;
                if !supplied.insert(slot) || argument.unvalidated() != parameter.ty.unvalidated() && !checked_map_key {
                    fits = false;
                    break;
                }
            }
            if !fits || parameters.iter().enumerate().any(|(slot, parameter)| !parameter.defaulted && !supplied.contains(&slot)) {
                continue;
            }
            if selected.replace(id).is_some() { return MethodFamilySelection::Ambiguous; }
        }
        selected.map_or(MethodFamilySelection::Unsupported, MethodFamilySelection::Selected)
    }

    pub fn method_names(
        &self,
        receiver: MethodReceiver,
    ) -> impl Iterator<Item = &'static str> + '_ {
        self.methods
            .iter()
            .find(|entry| entry.receiver == receiver)
            .into_iter()
            .flat_map(|entry| entry.methods.iter().map(|method| method.name))
    }

    pub fn method_op(&self, receiver: MethodReceiver, name: &str) -> Option<RuntimeOp> {
        self.method_overloads(receiver, name)
            .and_then(|overloads| overloads.first())
            .map(|method| method.sig.op)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MethodFamilySelection {
    Selected(registry::RegisteredMethodId),
    Unsupported,
    Ambiguous,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FunctionSelection {
    Selected(registry::RegisteredFunctionId),
    Unsupported,
    Ambiguous,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FunctionRequirementContract<'a> {
    pub(crate) op: RuntimeOp,
    pub(crate) return_ty: &'a Type,
    pub(crate) parameters: &'a [ParamSig],
}

pub(crate) fn is_path_like_type(ty: &Type) -> bool {
    matches!(ty.unvalidated(), Type::Path | Type::Unknown)
}

pub(crate) fn module_argument_fits_parameter(actual: &Type, expected: &Type) -> bool {
    actual.matches_expected(expected) || (expected == &Type::Path && is_path_like_type(actual))
}

#[derive(Clone, Debug)]
pub(crate) enum MethodFamilyResult {
    UniformGround(Type),
    SelectedSignature,
}

pub(crate) fn method_receiver_for_type(ty: &Type) -> Option<MethodReceiver> {
    Some(match ty {
        Type::Result(_, _) => MethodReceiver::Result,
        Type::EnvPathList => MethodReceiver::EnvPathList,
        Type::Path => MethodReceiver::Path,
        Type::Int | Type::UInt => MethodReceiver::Int,
        Type::Float => MethodReceiver::Float,
        Type::Stream(_) => MethodReceiver::Stream,
        Type::List(_) => MethodReceiver::List,
        Type::Set(_) => MethodReceiver::Set,
        Type::Map(_, _) => MethodReceiver::Map,
        Type::ErasedRecord | Type::Record(_) | Type::Module(_) => MethodReceiver::Record,
        Type::Str => MethodReceiver::Str,
        Type::Bytes => MethodReceiver::Bytes,
        Type::Status => MethodReceiver::Status,
        Type::ProcessHandle => MethodReceiver::ProcessHandle,
        Type::NetJob => MethodReceiver::NetJob,
        Type::FsRoot => MethodReceiver::FsRoot,
        Type::FsFile => MethodReceiver::FsFile,
        Type::SharedMap => MethodReceiver::SharedMap,
        Type::SqliteDb => MethodReceiver::SqliteDb,
        Type::TcpListener => MethodReceiver::TcpListener,
        Type::TcpConnection => MethodReceiver::TcpConnection,
        Type::UdpSocket => MethodReceiver::UdpSocket,
        Type::HttpStream => MethodReceiver::HttpStream,
        Type::Http2Connection => MethodReceiver::Http2Connection,
        Type::Digest => MethodReceiver::Digest,
        Type::FsTree => MethodReceiver::FsTree,
        Type::Regex => MethodReceiver::Regex,
        _ => return None,
    })
}

#[derive(Clone, Debug)]
pub struct ModuleEntry {
    pub name: &'static str,
    pub sig: ModuleSig,
}

#[derive(Clone, Debug)]
pub struct ModuleSig {
    pub functions: Vec<NamedModuleFns>,
}

impl ModuleSig {
    pub fn function_overloads(&self, name: &str) -> Option<&[ModuleFnSig]> {
        self.functions
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| entry.overloads.as_slice())
    }
}

#[derive(Clone, Debug)]
pub struct NamedModuleFns {
    pub name: &'static str,
    pub overloads: Vec<ModuleFnSig>,
}

#[derive(Clone, Debug)]
pub struct ModuleFnSig {
    pub params: Vec<ParamSig>,
    pub return_ty: Type,
    pub pure: bool,
    pub command: bool,
    pub arg_check: ApiArgCheck,
    pub semantic_rule: SemanticRule,
    pub op: RuntimeOp,
    /// Implementation routing adapted from the canonical signature. `Native`
    /// entries keep their `op` dispatch; `Script` entries resolve to the named
    /// embedded implementation function at preparation time.
    pub binding: ImplBinding,
    /// Host capabilities inferred while adapting the canonical module or method
    /// signature. The checker and `xsht api` consume the same value.
    pub effects: &'static [Effect],
    /// The call's value may be dropped in statement position once its
    /// failure is propagated. Copied from the canonical signature; the
    /// checker's ignored-value rule is its only consumer.
    pub discardable: bool,
}

impl ModuleFnSig {
    /// Whether the failure of a stream that this call pulls from the parameter
    /// at `position` can lie outside the error that the call declares.
    pub(crate) fn pull_fails_beyond_result(&self, position: usize) -> bool {
        self.params.get(position).is_some_and(|parameter| parameter.ty.admits_stream())
            && !matches!(self.return_ty.unvalidated(), Type::Result(_, error) if matches!(error.unvalidated(), Type::Error))
    }

    /// The embedded implementation this entry routes to, if any.
    pub fn script_impl(&self) -> Option<ScriptImpl> {
        match self.binding {
            ImplBinding::Native | ImplBinding::Schema(_) | ImplBinding::TypeConstant => None,
            ImplBinding::Script(script) => Some(script),
        }
    }
}

#[derive(Clone, Debug)]
pub struct MethodSig {
    pub sig: ModuleFnSig,
    pub receiver_ty: Option<Type>,
}

#[derive(Clone, Debug)]
pub struct ParamSig {
    pub name: &'static str,
    pub ty: Type,
    pub defaulted: bool,
    pub label: LabelRule,
}

#[derive(Clone, Debug)]
pub struct MethodReceiverSig {
    pub receiver: MethodReceiver,
    pub methods: Vec<NamedMethodSigs>,
}

#[derive(Clone, Debug)]
pub struct NamedMethodSigs {
    pub name: &'static str,
    pub overloads: Vec<MethodSig>,
}

enum NativeOperationContract {
    Direct(&'static ModuleFnSig),
    ReceiverMethod(ModuleFnSig),
    Internal(ModuleFnSig),
}

impl NativeOperationContract {
    fn signature(&self) -> &ModuleFnSig {
        match self { Self::Direct(signature) => signature, Self::ReceiverMethod(signature) | Self::Internal(signature) => signature }
    }
}

struct NativeOperationContracts {
    contracts: Vec<NativeOperationContract>,
    process_options: Vec<usize>,
}

fn same_process_command_options(left: &ModuleFnSig, right: &ModuleFnSig) -> bool {
    let ModuleFnSig { params, return_ty, pure, command, arg_check, semantic_rule, op, binding, effects, discardable } = left;
    let ModuleFnSig { params: right_params, return_ty: right_return_ty, pure: right_pure, command: right_command,
        arg_check: right_arg_check, semantic_rule: right_semantic_rule, op: right_op, binding: right_binding,
        effects: right_effects, discardable: right_discardable } = right;
    return_ty == right_return_ty && pure == right_pure && command == right_command && arg_check == right_arg_check
        && semantic_rule == right_semantic_rule && op == right_op && binding == right_binding
        && effects == right_effects && discardable == right_discardable && params.len() == right_params.len()
        && params.iter().zip(right_params).enumerate().all(|(position, (left, right))| {
            let ParamSig { name, ty, defaulted, label } = left;
            name == &right.name && defaulted == &right.defaulted && label == &right.label && (position == 1 || ty == &right.ty)
        })
}

fn process_command_option_representatives(contracts: &[NativeOperationContract]) -> Vec<usize> {
    let mut representatives: Vec<usize> = Vec::new();
    for (index, contract) in contracts.iter().enumerate() {
        if !representatives.iter().any(|&previous| same_process_command_options(contracts[previous].signature(), contract.signature())) {
            representatives.push(index);
        }
    }
    representatives
}

fn native_operation_index(op: RuntimeOp) -> Option<&'static NativeOperationContracts> {
    static SIGNATURES: std::sync::OnceLock<FxHashMap<RuntimeOp, NativeOperationContracts>> = std::sync::OnceLock::new();
    let signatures = SIGNATURES.get_or_init(|| {
        let mut signatures = FxHashMap::<RuntimeOp, Vec<NativeOperationContract>>::default();
        for (_, module) in api_spec().module_entries() {
            for function in &module.functions {
                for signature in &function.overloads {
                    if signature.binding == ImplBinding::Native {
                        signatures.entry(signature.op).or_default().push(NativeOperationContract::Direct(signature));
                    }
                }
            }
        }
        for (receiver, methods) in api_spec().method_entries() {
            if !matches!(receiver, MethodReceiver::PathConstructor | MethodReceiver::Path | MethodReceiver::FsRoot | MethodReceiver::FsFile | MethodReceiver::SharedMap | MethodReceiver::SqliteDb | MethodReceiver::EnvPathList
                | MethodReceiver::TcpListener | MethodReceiver::TcpConnection | MethodReceiver::UdpSocket | MethodReceiver::HttpStream| MethodReceiver::Http2Connection) { continue; }
            for method in methods {
                for overload in &method.overloads {
                    let signature = &overload.sig;
                    if signature.binding == ImplBinding::Native {
                        let signature = if receiver == MethodReceiver::EnvPathList {
                            NativeOperationContract::Internal(signature.clone())
                        } else if receiver != MethodReceiver::PathConstructor {
                            let mut signature = signature.clone();
                            let receiver_ty = overload.receiver_ty.clone().expect("native receiver method has a registered receiver type");
                            signature.params.insert(0, ParamSig { name: "self", ty: receiver_ty, defaulted: false, label: LabelRule::Free });
                            NativeOperationContract::ReceiverMethod(signature)
                        } else { NativeOperationContract::Direct(signature) };
                        signatures.entry(signature.signature().op).or_default().push(signature);
                    }
                }
            }
        }
        let assignment = registry::sig(
            vec![registry::param("name", xsh_registry::types::Type::Str), registry::param("value",
                xsh_registry::types::Type::BuiltinParameter(xsh_registry::types::BuiltinTypeParameter::Element))],
            xsh_registry::types::Type::Unit, false, RuntimeOp::EnvSet,
        );
        signatures.entry(RuntimeOp::EnvSet).or_default().push(NativeOperationContract::Internal(
            convert_module_fn_sig("env", "set", &assignment)));
        let path_snapshot = registry::sig(Vec::new(), xsh_registry::types::Type::EnvPathList, false, RuntimeOp::EnvPathList);
        signatures.entry(RuntimeOp::EnvPathList).or_default().push(NativeOperationContract::Internal(
            convert_module_fn_sig("env", "PATH", &path_snapshot)));
        for resource in xsh_registry::ManagedResource::ALL {
            let Some(release) = resource.release_op() else { continue };
            let resource_type = convert_type(&resource.resource_type());
            let consuming = resource.rule().consuming.iter().filter_map(|consumption| match consumption {
                xsh_registry::managed_resource::ResourceConsumption::Operation(op) => Some(*op),
                _ => None,
            });
            let inherited = consuming.flat_map(|op| signatures.get(&op).into_iter().flatten())
                .map(NativeOperationContract::signature)
                .filter(|signature| signature.params.len() == 1 && signature.params[0].ty == resource_type)
                .cloned().collect::<Vec<_>>();
            assert!(!inherited.is_empty(), "scoped resource release has no canonical consuming contract");
            for mut signature in inherited {
                signature.op = release;
                signatures.entry(release).or_default().push(NativeOperationContract::Internal(signature));
            }
        }
        signatures.into_iter().map(|(op, contracts)| {
            let process_options = if op == RuntimeOp::ProcessCommandArgv { process_command_option_representatives(&contracts) } else { Vec::new() };
            (op, NativeOperationContracts { contracts, process_options })
        }).collect()
    });
    signatures.get(&op)
}

fn native_operation_contracts(op: RuntimeOp) -> &'static [NativeOperationContract] {
    native_operation_index(op).map_or(&[], |index| index.contracts.as_slice())
}

pub(crate) fn native_process_command_option_signatures() -> impl Iterator<Item = &'static ModuleFnSig> {
    native_operation_index(RuntimeOp::ProcessCommandArgv).into_iter().flat_map(|index| {
        index.process_options.iter().map(|&representative| index.contracts[representative].signature())
    })
}

pub(crate) fn native_static_operation_signatures(op: RuntimeOp) -> impl Iterator<Item = &'static ModuleFnSig> {
    native_operation_contracts(op).iter().map(NativeOperationContract::signature)
}

pub(crate) fn native_static_operation_requires_producer_proof(op: RuntimeOp) -> bool {
    native_operation_contracts(op).iter().any(|contract| !matches!(contract, NativeOperationContract::Direct(_)))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum NativeEffectRule {
    Uniform { effects: &'static [Effect], pure: bool },
    OperandDependent,
}

fn native_effect_rule<'a>(mut signatures: impl Iterator<Item = &'a ModuleFnSig>) -> Option<NativeEffectRule> {
    let first = signatures.next()?;
    Some(if signatures.all(|signature| signature.effects == first.effects && signature.pure == first.pure) {
        NativeEffectRule::Uniform { effects: first.effects, pure: first.pure }
    } else { NativeEffectRule::OperandDependent })
}

pub(crate) fn native_static_operation_effect_rule(op: RuntimeOp) -> Option<NativeEffectRule> {
    if op == RuntimeOp::PathParseSource { return Some(NativeEffectRule::Uniform { effects: &[], pure: true }); }
    native_effect_rule(native_static_operation_signatures(op))
}

struct ScriptImplementationFacts {
    effects: NativeEffectRule,
    params: Option<&'static [ParamSig]>,
    return_ty: Option<&'static Type>,
}

fn script_implementation_facts() -> &'static FxHashMap<(&'static str, &'static str), ScriptImplementationFacts> {
    static FACTS: OnceLock<FxHashMap<(&'static str, &'static str), ScriptImplementationFacts>> = OnceLock::new();
    FACTS.get_or_init(|| {
        let spec = api_spec();
        let module_signatures = spec.module_entries().flat_map(|(_, module)| module.functions.iter())
            .flat_map(|function| function.overloads.iter());
        let method_signatures = spec.method_entries().flat_map(|(_, methods)| methods.iter())
            .flat_map(|method| method.overloads.iter().map(|overload| &overload.sig));
        let mut facts = FxHashMap::<(&'static str, &'static str), ScriptImplementationFacts>::default();
        for signature in module_signatures.chain(method_signatures) {
            let Some(implementation) = signature.script_impl() else { continue; };
            let effects = NativeEffectRule::Uniform { effects: signature.effects, pure: signature.pure };
            facts.entry((implementation.module, implementation.function))
                .and_modify(|facts| {
                    if facts.effects != effects { facts.effects = NativeEffectRule::OperandDependent; }
                    if facts.params.is_some_and(|first| !first.iter().map(|parameter| (&parameter.ty, parameter.defaulted)).eq(signature.params.iter().map(|parameter| (&parameter.ty, parameter.defaulted)))) { facts.params = None; }
                    if facts.return_ty.is_some_and(|first| *first != signature.return_ty) { facts.return_ty = None; }
                })
                .or_insert(ScriptImplementationFacts { effects, params: Some(&signature.params), return_ty: Some(&signature.return_ty) });
        }
        for facts in facts.values_mut() {
            facts.return_ty = facts.return_ty.filter(|ty| !ty.contains_builtin_parameter() && !ty.contains_inference());
        }
        facts
    })
}

pub(crate) fn script_implementation_effect_rule(module: &str, function: &str) -> Option<NativeEffectRule> {
    script_implementation_facts().get(&(module, function)).map(|facts| facts.effects)
}

/// The public parameters of the one signature an embedded function implements.
pub(crate) fn script_implementation_parameters(module: &str, function: &str) -> Option<&'static [ParamSig]> {
    script_implementation_facts().get(&(module, function))?.params
}

pub(crate) fn script_implementation_return_type(module: &str, function: &str) -> Option<Type> {
    script_implementation_facts().get(&(module, function))?.return_ty.cloned()
}

struct NativeMethodEffectRules {
    names: BTreeMap<&'static str, NativeEffectRule>,
    operand_dependent: BTreeSet<usize>,
    receiver_names: BTreeSet<&'static str>,
    receiver_proof_names: BTreeSet<&'static str>,
}

fn native_method_effect_rules() -> &'static NativeMethodEffectRules {
    static RULES: OnceLock<NativeMethodEffectRules> = OnceLock::new();
    RULES.get_or_init(|| {
        let mut signatures = BTreeMap::<&'static str, Vec<&'static ModuleFnSig>>::new();
        let mut receiver_names = BTreeSet::new();
        let mut receiver_proof_names = BTreeSet::new();
        for (receiver, methods) in api_spec().method_entries() {
            if receiver == MethodReceiver::PathConstructor { continue; }
            for method in methods {
                for overload in &method.overloads {
                    if overload.sig.binding == ImplBinding::Native {
                        signatures.entry(method.name).or_default().push(&overload.sig);
                        receiver_proof_names.insert(method.name);
                        if receiver == MethodReceiver::Path { receiver_names.insert(method.name); }
                    }
                }
            }
        }
        let mut rules = NativeMethodEffectRules { names: BTreeMap::new(), operand_dependent: BTreeSet::new(), receiver_names, receiver_proof_names };
        for (name, signatures) in signatures {
            if let Some(rule) = native_effect_rule(signatures.iter().copied()) {
                if rule == NativeEffectRule::OperandDependent || rules.receiver_names.contains(name) {
                    rules.operand_dependent.extend(signatures.iter().map(|signature| *signature as *const ModuleFnSig as usize));
                }
                rules.names.insert(name, rule);
            }
        }
        rules
    })
}

pub(crate) fn native_method_effect_rule(name: &str) -> Option<NativeEffectRule> {
    native_method_effect_rules().names.get(name).copied()
}

pub(crate) fn native_method_requires_receiver_proof(name: &str) -> bool {
    native_method_effect_rules().receiver_proof_names.contains(name)
}

pub(crate) fn native_call_requires_producer_proof(receiver: Option<MethodReceiver>, signature: &ModuleFnSig) -> bool {
    if signature.binding != ImplBinding::Native { return false; }
    if signature.op == RuntimeOp::ProcessCommandArgv { return true; }
    match receiver {
        None | Some(MethodReceiver::PathConstructor | MethodReceiver::EnvPathList) => native_static_operation_requires_producer_proof(signature.op)
            || native_static_operation_effect_rule(signature.op) == Some(NativeEffectRule::OperandDependent),
        Some(_) => native_method_effect_rules().operand_dependent.contains(&(signature as *const ModuleFnSig as usize)),
    }
}

pub fn api_spec() -> &'static ApiSpec {
    static SPEC: OnceLock<ApiSpec> = OnceLock::new();
    SPEC.get_or_init(ApiSpec::from_canonical_registry)
}

#[cfg(test)]
mod numeric_effect_tests {
    use super::*;

    #[test]
    fn numeric_system_contracts_do_not_read_the_environment() {
        for name in ["parse_long_double", "format_long_double", "long_double_precision"] {
            let operation = api_spec().module_overloads("system", name).unwrap().first().unwrap();
            assert!(operation.pure);
            assert!(operation.effects.is_empty());
        }
        let hostname = api_spec().module_overloads("system", "hostname").unwrap().first().unwrap();
        assert!(!hostname.pure);
        assert_eq!(hostname.effects, &[Effect::Env]);
    }
}

fn convert_module_entry(entry: &registry::ModuleEntry) -> ModuleEntry {
    ModuleEntry {
        name: entry.name,
        sig: convert_module_sig(entry.name, &entry.sig),
    }
}

fn convert_module_sig(module: &str, sig: &registry::ModuleSig) -> ModuleSig {
    ModuleSig {
        functions: sig
            .functions
            .iter()
            .map(|function| convert_named_module_fns(module, function))
            .collect(),
    }
}

fn convert_named_module_fns(module: &str, function: &registry::NamedModuleFns) -> NamedModuleFns {
    NamedModuleFns {
        name: function.name,
        overloads: function
            .overloads
            .iter()
            .map(|sig| convert_module_fn_sig(module, function.name, sig))
            .collect(),
    }
}

fn convert_module_fn_sig(module: &str, function: &str, sig: &registry::ModuleFnSig) -> ModuleFnSig {
    ModuleFnSig {
        params: sig.params.iter().map(convert_param_sig).collect(),
        return_ty: convert_type(&sig.return_ty),
        pure: sig.pure,
        command: sig.command,
        arg_check: sig.arg_check,
        semantic_rule: sig.semantic_rule,
        op: sig.op,
        binding: sig.binding,
        effects: module_required_effects(module, function, sig.pure),
        discardable: sig.discardable,
    }
}

fn convert_param_sig(param: &registry::ParamSig) -> ParamSig {
    ParamSig {
        name: param.name,
        ty: convert_type(&param.ty),
        defaulted: param.defaulted,
        label: param.label,
    }
}

fn convert_method_receiver_sig(entry: &registry::MethodReceiverSig) -> MethodReceiverSig {
    MethodReceiverSig {
        receiver: entry.receiver,
        methods: entry
            .methods
            .iter()
            .map(|method| convert_named_method_sigs(entry.receiver, method))
            .collect(),
    }
}

fn convert_named_method_sigs(
    receiver: MethodReceiver,
    method: &registry::NamedMethodSigs,
) -> NamedMethodSigs {
    NamedMethodSigs {
        name: method.name,
        overloads: method
            .overloads
            .iter()
            .map(|sig| convert_method_sig(receiver, sig))
            .collect(),
    }
}

fn convert_method_sig(receiver: MethodReceiver, sig: &registry::MethodSig) -> MethodSig {
    MethodSig {
        sig: ModuleFnSig {
            params: sig.sig.params.iter().map(convert_param_sig).collect(),
            return_ty: convert_type(&sig.sig.return_ty),
            pure: sig.sig.pure,
            command: sig.sig.command,
            arg_check: sig.sig.arg_check,
            semantic_rule: sig.sig.semantic_rule,
            op: sig.sig.op,
            binding: sig.sig.binding,
            effects: method_required_effects(receiver, sig.sig.pure),
            discardable: sig.sig.discardable,
        },
        receiver_ty: sig.receiver_ty.as_ref().map(convert_type),
    }
}

pub(crate) fn convert_type(ty: &xsh_registry::types::Type) -> Type {
    match ty {
        xsh_registry::types::Type::BuiltinParameter(parameter) => {
            Type::BuiltinParameter(*parameter)
        }
        xsh_registry::types::Type::Any => Type::Any,
        xsh_registry::types::Type::Unknown => Type::Unknown,
        xsh_registry::types::Type::Invalid => Type::Invalid,
        xsh_registry::types::Type::Null => Type::Null,
        xsh_registry::types::Type::Bool => Type::Bool,
        xsh_registry::types::Type::Int => Type::Int,
        xsh_registry::types::Type::UInt => Type::UInt,
        xsh_registry::types::Type::Float => Type::Float,
        xsh_registry::types::Type::Duration => Type::Duration,
        xsh_registry::types::Type::Str => Type::Str,
        xsh_registry::types::Type::Bytes => Type::Bytes,
        xsh_registry::types::Type::Digest => Type::Digest,
        xsh_registry::types::Type::FsTree => Type::FsTree,
        xsh_registry::types::Type::Regex => Type::Regex,
        xsh_registry::types::Type::Path => Type::Path,
        xsh_registry::types::Type::List(inner) => Type::List(Box::new(convert_type(inner))),
        xsh_registry::types::Type::Map(key, inner) => {
            Type::Map(Box::new(convert_type(key)), Box::new(convert_type(inner)))
        }
        xsh_registry::types::Type::Stream(inner) => Type::Stream(Box::new(convert_type(inner))),
        xsh_registry::types::Type::Record(fields) if fields.is_empty() => Type::ErasedRecord,
        xsh_registry::types::Type::Record(fields) => Type::Record(
            fields
                .iter()
                .map(|(name, ty)| (Name::intern(name), convert_type(ty)))
                .collect::<BTreeMap<_, _>>()
                .into(),
        ),
        xsh_registry::types::Type::Module(exports) if exports.is_empty() => Type::DynamicModule,
        xsh_registry::types::Type::Module(exports) => {
            Type::Module(Composite::new(crate::sema::types::ModuleType::open(
                exports
                    .iter()
                    .map(|(name, ty)| {
                        (
                            Name::intern(name),
                            ModuleExportType::Value {
                                ty: convert_type(ty),
                                optional: false,
                            },
                        )
                    })
                    .collect::<BTreeMap<_, _>>(),
            )))
        }
        xsh_registry::types::Type::Result(ok, err) => {
            Type::Result(Box::new(convert_type(ok)), Box::new(convert_type(err)))
        }
        xsh_registry::types::Type::Status => Type::Status,
        xsh_registry::types::Type::EnvPathList => Type::EnvPathList,
        xsh_registry::types::Type::Error => Type::Error,
        xsh_registry::types::Type::ProcessError => Type::ProcessError,
        xsh_registry::types::Type::ErrorFamily(name) => Type::ErrorFamily(Name::intern(name)),
        xsh_registry::types::Type::Enum(name) => Type::Tag(Name::intern(name)),
        xsh_registry::types::Type::Pure => Type::Function(crate::sema::types::CallableKind::Pure),
        xsh_registry::types::Type::Proc => Type::Function(crate::sema::types::CallableKind::Proc),
        xsh_registry::types::Type::Command => Type::Command,
        xsh_registry::types::Type::ProcessHandle => Type::ProcessHandle,
        xsh_registry::types::Type::NetJob => Type::NetJob,
        xsh_registry::types::Type::FsRoot => Type::FsRoot,
        xsh_registry::types::Type::FsLock => Type::FsLock,
        xsh_registry::types::Type::FsFile => Type::FsFile,
        xsh_registry::types::Type::SharedMap => Type::SharedMap,
        xsh_registry::types::Type::SshSession => Type::SshSession,
        xsh_registry::types::Type::SqliteDb => Type::SqliteDb,
        xsh_registry::types::Type::TcpListener => Type::TcpListener,
        xsh_registry::types::Type::TcpConnection => Type::TcpConnection,
        xsh_registry::types::Type::UdpSocket => Type::UdpSocket,
        xsh_registry::types::Type::HttpStream => Type::HttpStream,
        xsh_registry::types::Type::Http2Connection => Type::Http2Connection,
        xsh_registry::types::Type::Unit => Type::Unit,
        xsh_registry::types::Type::Optional(inner) => Type::Optional(Box::new(convert_type(inner))),
        xsh_registry::types::Type::Union(members) => {
            Type::Union(members.iter().map(convert_type).collect())
        }
        xsh_registry::types::Type::NonEmpty(item) => Type::non_empty(convert_type(item)),
        xsh_registry::types::Type::RelPath => Type::rel_path(),
        xsh_registry::types::Type::Set(item) => Type::Set(Box::new(convert_type(item))),
    }
}

/// The effect a method call requires of its caller, from the table defined in
/// `formal/Xsh/Effects/PrimitiveClassification.lean`. The effect of a `Path`
/// method follows the registry's purity flag, so a new filesystem method
/// cannot be registered without it.
fn module_required_effects(module: &str, function: &str, pure: bool) -> &'static [Effect] {
    if pure { return &[]; }
    Effect::from_module_call(module, function)
        .unwrap_or_else(|| panic!("nonpure registry overload {module}.{function} has no effect row"))
}

fn method_required_effects(receiver: MethodReceiver, pure: bool) -> &'static [Effect] {
    crate::syntax::effects::method_effects(receiver, pure)
        .unwrap_or_else(|| panic!("nonpure registry method on {receiver:?} has no effect row"))
}

#[cfg(test)]
mod tests {
    use super::{api_spec, convert_type};
    use xsh_registry::signature as registry;

    #[test]
    fn host_effect_rows_preserve_overload_sensitive_purity() {
        use crate::sema::types::Type;
        use crate::syntax::node::Effect;
        let spec = api_spec();
        let [cpu_count] = spec.module_overloads("cpu", "count").unwrap() else { panic!("one CPU count overload") };
        assert!(!cpu_count.pure);
        assert_eq!(cpu_count.effects, &[Effect::Env]);
        let [lexical_path] = spec.module_overloads("path", "absolute").unwrap() else { panic!("one absolute path overload") };
        assert_eq!(lexical_path.effects, &[Effect::Fs]);
        let digests = spec.module_overloads("hash", "sha256").unwrap();
        assert_eq!(digests.len(), 2);
        for digest in digests {
            match digest.params[0].ty {
                Type::Bytes => assert!(digest.pure && digest.effects.is_empty()),
                Type::Path => assert!(!digest.pure && digest.effects == [Effect::Fs]),
                ref other => panic!("unexpected digest overload for {other}"),
            }
        }
    }

    #[test]
    fn codec_schema_intrinsics_have_explicit_value_operands_and_no_native_dispatch() {
        use super::{CodecSchemaIntrinsic, ImplBinding};
        use crate::sema::types::Type;
        for kind in [CodecSchemaIntrinsic::Decode, CodecSchemaIntrinsic::Read] {
            let [signature] = super::api_spec().module_overloads("codec", kind.name()).unwrap() else { panic!("one schema intrinsic") };
            assert_eq!(signature.binding, ImplBinding::Schema(kind));
            assert_eq!(signature.params.len(), 2);
            assert_eq!(signature.params[0].ty, Type::Str);
            assert_eq!(signature.params[1].ty, super::convert_type(&kind.input_type()));
            assert!(super::native_operation_contracts(kind.op()).is_empty());
            assert_eq!(signature.effects.contains(&crate::syntax::node::Effect::Fs), !kind.pure());
        }
    }

    #[test]
    fn process_option_projection_preserves_every_other_contract() {
        use super::{ApiArgCheck, ImplBinding, LabelRule, NativeOperationContract, RuntimeOp, SemanticRule};
        use crate::sema::types::Type;
        let canonical = super::native_static_operation_signatures(RuntimeOp::ProcessCommandArgv).collect::<Vec<_>>();
        let projected = super::native_process_command_option_signatures().collect::<Vec<_>>();
        let bytes_stdin = canonical.iter().find(|signature| signature.params[4].ty == Type::Bytes).unwrap();
        let path_stdin = canonical.iter().find(|signature| signature.params[0].ty == bytes_stdin.params[0].ty && signature.params[4].ty == Type::Path).unwrap();
        assert!(!bytes_stdin.params[4].defaulted);
        assert!(!super::same_process_command_options(bytes_stdin, path_stdin));
        for signature in &canonical {
            assert_eq!(projected.iter().filter(|representative| super::same_process_command_options(signature, representative)).count(), 1);
        }
        let base = canonical[0].clone();
        let mut argv = base.clone();
        argv.params[1].ty = Type::List(Box::new(Type::Path));
        assert_eq!(super::process_command_option_representatives(&[
            NativeOperationContract::Internal(base.clone()), NativeOperationContract::Internal(argv),
        ]), vec![0]);
        let mutations: &[fn(&mut super::ModuleFnSig)] = &[
            |signature| { signature.params.pop(); },
            |signature| signature.params[0].ty = Type::Bool,
            |signature| signature.params[1].name = "words",
            |signature| signature.params[1].defaulted = !signature.params[1].defaulted,
            |signature| signature.params[1].label = LabelRule::Required,
            |signature| signature.return_ty = Type::Bool,
            |signature| signature.pure = !signature.pure,
            |signature| signature.command = !signature.command,
            |signature| signature.arg_check = ApiArgCheck::JsonCompatible,
            |signature| signature.semantic_rule = SemanticRule::SchemaValidation,
            |signature| signature.op = RuntimeOp::EnvSet,
            |signature| signature.binding = ImplBinding::Script(super::ScriptImpl { module: "test", function: "test" }),
            |signature| signature.effects = &[crate::syntax::node::Effect::Io],
            |signature| signature.discardable = !signature.discardable,
        ];
        for (index, mutate) in mutations.iter().enumerate() {
            let mut changed = base.clone();
            mutate(&mut changed);
            assert_eq!(super::process_command_option_representatives(&[
                NativeOperationContract::Internal(base.clone()), NativeOperationContract::Internal(changed),
            ]), vec![0, 1], "contract mutation {index} was hidden by argv projection");
        }
    }

    #[test]
    fn script_implementation_facts_match_a_scan_of_the_spec() {
        use super::{ModuleFnSig, native_effect_rule, script_implementation_effect_rule, script_implementation_return_type};
        let spec = api_spec();
        let signatures = || spec.module_entries().flat_map(|(_, module)| module.functions.iter())
            .flat_map(|function| function.overloads.iter())
            .chain(spec.method_entries().flat_map(|(_, methods)| methods.iter())
                .flat_map(|method| method.overloads.iter().map(|overload| &overload.sig)));
        let mut implementations = 0;
        for implementation in signatures().filter_map(ModuleFnSig::script_impl) {
            implementations += 1;
            let routed = || signatures().filter(|signature| signature.script_impl() == Some(implementation));
            assert_eq!(
                script_implementation_effect_rule(implementation.module, implementation.function),
                native_effect_rule(routed()),
                "{}.{}", implementation.module, implementation.function,
            );
            let first = &routed().next().unwrap().return_ty;
            let expected = (routed().all(|signature| signature.return_ty == *first)
                && !first.contains_builtin_parameter() && !first.contains_inference()).then(|| first.clone());
            assert_eq!(
                script_implementation_return_type(implementation.module, implementation.function),
                expected,
                "{}.{}", implementation.module, implementation.function,
            );
        }
        assert!(implementations > 0);
        assert_eq!(script_implementation_effect_rule("template", "no_such_function"), None);
        assert_eq!(script_implementation_return_type("template", "no_such_function"), None);
    }

    #[test]
    fn api_spec_adapter_exactly_mirrors_registry() {
        let main = api_spec();
        let registry = registry::api_spec();

        assert_eq!(
            main.docs_entries().collect::<Vec<_>>(),
            registry.docs_entries().collect::<Vec<_>>()
        );
        for (id, docs) in main.docs_entries() {
            assert!(std::ptr::eq(docs, registry.docs(id).unwrap()));
            assert!(std::ptr::eq(main.docs(id).unwrap(), docs));
        }

        assert_eq!(main.modules.len(), registry.modules.len());
        for (main_module, registry_module) in main.modules.iter().zip(&registry.modules) {
            assert_eq!(main_module.name, registry_module.name);
            assert_eq!(
                main_module.sig.functions.len(),
                registry_module.sig.functions.len()
            );
            for (main_function, registry_function) in main_module
                .sig
                .functions
                .iter()
                .zip(&registry_module.sig.functions)
            {
                assert_eq!(main_function.name, registry_function.name);
                assert_eq!(
                    main_function.overloads.len(),
                    registry_function.overloads.len()
                );
                for (main_overload, registry_overload) in main_function
                    .overloads
                    .iter()
                    .zip(&registry_function.overloads)
                {
                    assert_module_overload_matches_registry(main_overload, registry_overload);
                    assert_eq!(
                        main_overload.effects,
                        super::module_required_effects(main_module.name, main_function.name, registry_overload.pure)
                    );
                }
            }
        }

        assert_eq!(main.methods.len(), registry.methods.len());
        for (main_receiver, registry_receiver) in main.methods.iter().zip(&registry.methods) {
            assert_eq!(main_receiver.receiver, registry_receiver.receiver);
            assert_eq!(main_receiver.methods.len(), registry_receiver.methods.len());
            for (main_method, registry_method) in
                main_receiver.methods.iter().zip(&registry_receiver.methods)
            {
                assert_eq!(main_method.name, registry_method.name);
                assert_eq!(main_method.overloads.len(), registry_method.overloads.len());
                for (main_overload, registry_overload) in
                    main_method.overloads.iter().zip(&registry_method.overloads)
                {
                    assert_module_overload_matches_registry(
                        &main_overload.sig,
                        &registry_overload.sig,
                    );
                    assert_eq!(
                        main_overload.sig.effects,
                        super::method_required_effects(
                            main_receiver.receiver,
                            main_overload.sig.pure,
                        )
                    );
                    assert_eq!(
                        main_overload.receiver_ty,
                        registry_overload.receiver_ty.as_ref().map(convert_type)
                    );
                }
            }
        }
    }

    fn assert_module_overload_matches_registry(
        main: &super::ModuleFnSig,
        registry: &registry::ModuleFnSig,
    ) {
        assert_eq!(main.params.len(), registry.params.len());
        for (main_param, registry_param) in main.params.iter().zip(&registry.params) {
            assert_eq!(main_param.name, registry_param.name);
            assert_eq!(main_param.ty, convert_type(&registry_param.ty));
            assert_eq!(main_param.defaulted, registry_param.defaulted);
        }
        assert_eq!(main.return_ty, convert_type(&registry.return_ty));
        assert_eq!(main.pure, registry.pure);
        assert_eq!(main.command, registry.command);
        assert_eq!(main.arg_check, registry.arg_check);
        assert_eq!(main.op, registry.op);
        assert_eq!(main.binding, registry.binding);
    }

    /// The type as a script writes it. A record needs a name there, so its
    /// declaration is added to `declared`.
    fn spelled(ty: &super::Type, declared: &mut String) -> String {
        match ty {
            super::Type::List(element) => format!("List[{}]", spelled(element, declared)),
            super::Type::Record(fields) => {
                let fields: Vec<_> = fields.iter().map(|(name, ty)| format!("{name}: {}", spelled(ty, declared))).collect();
                let name = format!("Row{}", declared.lines().count());
                declared.push_str(&format!("type {name} = {{{}}}\n", fields.join(", ")));
                name
            }
            ty => ty.to_string(),
        }
    }

    // An effect the checker does not demand is not an effect: a proc that
    // declares every effect but the one a method needs must be rejected, and
    // the same call must check once the effect is declared. The probes come
    // from the registry, so a method added later is covered without a list.
    #[test]
    fn every_registry_method_effect_is_enforced_by_the_checker() {
        use crate::diagnostic::DiagnosticCode;
        use crate::sema::check::Checker;
        use crate::source::SourceId;
        use crate::syntax::node::Effect;
        use crate::syntax::parser::Parser;

        let check = |source: &str| {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            assert!(
                parsed.diagnostics.is_empty(),
                "{source}\n{:?}",
                parsed.diagnostics
            );
            Checker::check_arena(&parsed.arena, source).diagnostics
        };
        let mut undeclared = Vec::new();
        let mut unenforced = Vec::new();
        let mut probed = 0;
        for receiver in &api_spec().methods {
            for method in &receiver.methods {
                for overload in &method.overloads {
                    let label = format!("{:?}.{}", receiver.receiver, method.name);
                    if overload.sig.effects.is_empty() {
                        // An impure method with no effect could run anywhere
                        // a proc can, unseen by every effect clause.
                        if !overload.sig.pure {
                            undeclared.push(label);
                        }
                        continue;
                    }
                    let receiver_ty =
                        overload
                            .receiver_ty
                            .clone()
                            .unwrap_or(match receiver.receiver {
                                super::MethodReceiver::Path => super::Type::Path,
                                super::MethodReceiver::EnvPathList => super::Type::EnvPathList,
                                super::MethodReceiver::ProcessHandle => super::Type::ProcessHandle,
                                super::MethodReceiver::NetJob => super::Type::NetJob,
                                super::MethodReceiver::FsRoot => super::Type::FsRoot,
                                super::MethodReceiver::FsFile => super::Type::FsFile,
                                super::MethodReceiver::SharedMap => super::Type::SharedMap,
                                super::MethodReceiver::SqliteDb => super::Type::SqliteDb,
                                super::MethodReceiver::TcpListener => super::Type::TcpListener,
                                super::MethodReceiver::TcpConnection => super::Type::TcpConnection,
                                super::MethodReceiver::UdpSocket => super::Type::UdpSocket,
                                super::MethodReceiver::HttpStream => super::Type::HttpStream,
                                super::MethodReceiver::Http2Connection => super::Type::Http2Connection,
                                other => panic!("{label}: no probe receiver for {other:?}"),
                            });
                    let required = overload
                        .sig
                        .params
                        .iter()
                        .filter(|param| !param.defaulted)
                        .collect::<Vec<_>>();
                    let mut declared = String::new();
                    let params = required
                        .iter()
                        .enumerate()
                        .map(|(index, param)| {
                            let ty = match &param.ty {
                                super::Type::Union(members) => &members[0],
                                ty => ty,
                            };
                            format!(", a{index}: {}", spelled(ty, &mut declared))
                        })
                        .collect::<String>();
                    let args = required
                        .iter()
                        .enumerate()
                        .map(|(index, param)| match param.label {
                            super::LabelRule::Free => format!("a{index}"),
                            super::LabelRule::Required => format!("{}: a{index}", param.name),
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let probe = |effects: Vec<&str>| {
                        format!(
                            "{declared}proc probe(receiver: {receiver_ty}{params}) [{}] {{\n  let _ = receiver.{}({args})\n}}\n",
                            effects.join(", "),
                            method.name
                        )
                    };
                    let every = Effect::ALL.iter().map(Effect::as_str).collect::<Vec<_>>();
                    let allowed = check(&probe(every.clone()));
                    assert!(allowed.is_empty(), "{label}: {allowed:?}");
                    for effect in overload.sig.effects {
                        // Every effect that does not grant the required one;
                        // `io` grants several, so the rule is asked, not assumed.
                        let without = Effect::ALL
                            .iter()
                            .filter(|other| !Checker::effects_covers(&[(*other).clone()], effect))
                            .map(Effect::as_str)
                            .collect();
                        let denied = check(&probe(without));
                        let demanded = denied.iter().any(|diagnostic| {
                            diagnostic.code == Some(DiagnosticCode::CheckEffectViolation)
                                && diagnostic
                                    .labels
                                    .iter()
                                    .filter_map(|label| label.message.as_deref())
                                    .chain([diagnostic.message.as_str()])
                                    .any(|text| text.contains(&format!("`{}` effect", effect.as_str())))
                        });
                        if !demanded {
                            unenforced.push(label.clone());
                        }
                        probed += 1;
                    }
                }
            }
        }
        assert!(probed > 40, "only {probed} effectful methods were probed");
        assert!(
            unenforced.is_empty(),
            "effects not enforced: {unenforced:?}"
        );
        assert!(
            undeclared.is_empty(),
            "impure methods without an effect: {undeclared:?}"
        );
    }

    // Every required label must reach the checker path that enforces it. Probe
    // module calls and methods, then retain the concrete capability call check.
    #[test]
    fn a_required_label_is_declared_only_where_the_checker_enforces_it() {
        use super::{ApiArgCheck, LabelRule, MethodReceiver, ModuleFnSig};
        use crate::diagnostic::DiagnosticCode;
        use crate::sema::check::Checker;
        use crate::source::SourceId;
        use crate::syntax::node::Effect;
        use crate::syntax::parser::Parser;

        let check_source = |source: &str| {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            assert!(
                parsed.diagnostics.is_empty(),
                "{source}\n{:?}",
                parsed.diagnostics
            );
            Checker::check_arena(&parsed.arena, source).diagnostics
        };

        let requires = |sig: &ModuleFnSig| {
            sig.params
                .iter()
                .any(|param| param.label == LabelRule::Required)
        };
        let effects = Effect::ALL
            .iter()
            .map(Effect::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        let mut required_module_params = 0;
        for (module, sig) in api_spec().module_entries() {
            for function in &sig.functions {
                for overload in &function.overloads {
                    assert!(
                        !requires(overload) || overload.arg_check == ApiArgCheck::Standard,
                        "{module}.{} requires a label without standard argument binding",
                        function.name
                    );
                    let required = overload
                        .params
                        .iter()
                        .filter(|param| param.label == LabelRule::Required)
                        .collect::<Vec<_>>();
                    if required.is_empty() {
                        continue;
                    }
                    required_module_params += required.len();

                    let params = overload
                        .params
                        .iter()
                        .enumerate()
                        .map(|(index, param)| format!("a{index}: {}", param.ty))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let named_args = overload
                        .params
                        .iter()
                        .enumerate()
                        .map(|(index, param)| match param.label {
                            LabelRule::Free => format!("a{index}"),
                            LabelRule::Required => format!("{}: a{index}", param.name),
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let positional_args = (0..overload.params.len())
                        .map(|index| format!("a{index}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let probe = |args: &str| {
                        format!(
                            "proc probe({params}) [{effects}] {{\n  let _ = {module}.{}({args})\n}}\n",
                            function.name
                        )
                    };

                    let accepted = check_source(&probe(&named_args));
                    assert!(
                        accepted.is_empty(),
                        "{module}.{} named labels: {accepted:?}",
                        function.name
                    );
                    let rejected = check_source(&probe(&positional_args));
                    let label_errors = rejected
                        .iter()
                        .filter(|diagnostic| {
                            diagnostic.code == Some(DiagnosticCode::CheckNamedArg)
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(
                        label_errors.len(),
                        required.len(),
                        "{module}.{} positional labels: {rejected:?}",
                        function.name
                    );
                    for param in required {
                        assert!(
                            label_errors.iter().any(|diagnostic| {
                                diagnostic
                                    .message
                                    .contains(&format!("takes the label `{}`", param.name))
                            }),
                            "{module}.{} positional call did not require `{}`: {rejected:?}",
                            function.name,
                            param.name
                        );
                    }
                }
            }
        }
        assert!(
            required_module_params > 0,
            "no module function required labels were probed"
        );

        let mut required = 0;
        for (receiver, methods) in api_spec().method_entries() {
            for method in methods {
                if !method
                    .overloads
                    .iter()
                    .any(|overload| requires(&overload.sig))
                {
                    continue;
                }
                required += 1;
                assert!(
                    method.overloads.len() == 1
                        && method.overloads[0].sig.arg_check == ApiArgCheck::Standard
                        && receiver != MethodReceiver::PathConstructor,
                    "{receiver:?}.{} requires a label the checker does not enforce",
                    method.name
                );
            }
        }
        assert_eq!(required, 8);

        let check_capability_arguments = |arguments: &str| {
            let source = format!(
                "proc probe() [process] {{ let _ = linux.set_capabilities({arguments}) }}"
            );
            check_source(&source)
        };
        let positional = check_capability_arguments("[], [], []");
        assert!(
            positional.iter().any(|diagnostic| {
                diagnostic.code == Some(DiagnosticCode::CheckNamedArg)
            }),
            "required labels accepted positional arguments: {positional:?}"
        );
        let labeled = check_capability_arguments("effective: [], permitted: [], inheritable: []");
        assert!(labeled.is_empty(), "labeled arguments rejected: {labeled:?}");
    }
}
