#[cfg(test)]
use crate::sema::types::Composite;
#[cfg(test)]
use super::FullVerifier;
use super::{
    FullCodec, FullStore, stage_view_decoder, FullCursor, Name, LoweredFunctionKey, Span, Arc,
    NameText, PathValue, PreparedConstantValue, RegexValue, Type, LoweredType, LoweredValue,
    LoweredPipelineStage, BuildExprId, BuildStmtId, BuildIntId, BuildBoolId, BuildPatternId,
    RuntimeOp, AssignOp, BinaryOp, RunKind, RedirectionKind, FloatValue, DurationValue,
    LoweredStrPredicate, ReduceByOp, HashAlgorithm, CallableKind, QualifiedName, FunctionName,
    FormatSpec, LoweredModuleExport, LoweredValueCheck, LoweredTypeCheck, SmallVec, BTreeMap,
    FxHashMap, LoweredRecordUpdates, LoweredAssignPath, LoweredAssignStep, LoweredCompQualifiers,
    LoweredCompQualifier, FullValueTag, FullBlock, BTreeSet, BLOCK_LIST, IrData, IR_NONE, SourceId,
    FullTag, FullPatternTag, FullStageTag, FullDriverStep, FullDriverSlot, FullDriverWriter,
    FullDriverSync, FullDriverRegion, FullDriverProgram, FullBindingIdentity, FullFunction,
    FullCheckedExprType, FullCheckedCallTarget, CheckedPatternVariantKey, FullPatternVariantSchema,
    FullFunctionMetadata, schemes, FullSchemeTypeNode, scheme_values, value_materialization,
    SchemeTypeId, Effect, guard_schemes, FullParam, FullParamCold, FullCapture, FullValidation,
    IrRange, TypeId, IrLocation, FullLink, FullProgram, static_calls, DecodedRows, ScriptDriver,
    SourceMap, statement_matches, ExternalScopes, ProgramLinks, Symbol, size_of, SignatureId,
    IrFunctionId, FullSchemeId, ScriptTail, FullDriverTag, CheckedPatternVariantKind, schema,
    FullPatternFieldType, LoweredTagValue, FullCallableContract, FullCheckedExprPurpose,
    ExecutableOwner, ImmediateRows, IrVerifyError, LazyIdentities,
};
use crate::runtime::eval::indexed::semantic::{RawSemanticTables, TypeTag};
use crate::runtime::eval::PreparedConstantOrigin;
use crate::symbol::SymbolOwner;
use std::borrow::Cow;
use std::num::NonZeroU32;
use crate::runtime::eval::indexed::semantic::{RawSemanticPools, SemanticPools};
use crate::prepared_cache::receipt::{ImagePhase, image_phase};

mod shapes;

#[cfg(test)]
pub(super) use shapes::codec_width;

macro_rules! raw_full_rows {
    ($($field:ident: $ty:ty),* $(,)?) => {
        #[derive(Clone, Debug)]
        pub(super) struct RawFullRows {
            $(pub(super) $field: $ty,)*
            pub(super) scheme_schema_expectations: Vec<schemes::FullSchemeSchemaExpectation>,
            pub(super) scheme_schema_instances: Vec<schemes::FullSchemeSchemaInstance>,
            pub(super) scheme_schema_definitions: Vec<schemes::FullSchemeSchemaDefinition>,
            pub(super) scheme_schema_arguments: Vec<SchemeTypeId>,
            pub(super) scheme_schema_children: Vec<schemes::FullSchemeSchemaChild>,
            pub(super) schema_identities: BTreeMap<crate::syntax::arena::TypeDefId, crate::sema::check::SchemaIdentity>,
            pub(super) semantic: RawSemanticPools,
        }

        impl RawFullRows {
            pub(super) fn capture(program: &FullProgram) -> ImageResult<Self> {
                Ok(Self {
                    $($field: program.store.$field.clone(),)*
                    scheme_schema_expectations: program.store.scheme_schema_expectations().map_err(image_error)?.to_vec(),
                    scheme_schema_instances: program.store.scheme_schema_instances().map_err(image_error)?.to_vec(),
                    scheme_schema_definitions: program.store.scheme_schema_definitions().map_err(image_error)?.to_vec(),
                    scheme_schema_arguments: program.store.scheme_schema_arguments().map_err(image_error)?.to_vec(),
                    scheme_schema_children: program.store.scheme_schema_children().map_err(image_error)?.to_vec(),
                    schema_identities: program.store.schema_identities().map_err(image_error)?.clone(),
                    semantic: program.store.semantic.export_raw(&program.symbols),
                })
            }

            pub(super) fn into_store(self, encoded_schema: Option<Arc<EncodedSchemaColumns>>, extra_symbols: Option<Box<[u64]>>) -> (FullStore, crate::symbol::SymbolOwner) {
                let Self {
                    $($field,)*
                    scheme_schema_expectations,
                    scheme_schema_instances,
                    scheme_schema_definitions,
                    scheme_schema_arguments,
                    scheme_schema_children,
                    schema_identities,
                    semantic,
                } = self;
                let (semantic, symbols) = SemanticPools::from_raw(semantic);
                let store = FullStore {
                    $($field,)*
                    scheme_schema_expectations,
                    scheme_schema_instances,
                    scheme_schema_definitions,
                    scheme_schema_arguments,
                    scheme_schema_children,
                    schema_identities,
                    semantic,
                    encoded_schema,
                    extra_symbols,
                    link_names: std::sync::OnceLock::new(),
                    in_place: std::sync::OnceLock::new(),
                    scalar_calls: std::sync::OnceLock::new(),
                    fast_pattern_ifs: std::sync::OnceLock::new(),
                    static_calls: static_calls::StaticCallSites::default(),
                    checked_types: DecodedRows::default(),
                };
                (store, symbols)
            }

            pub(super) fn put_image(&self, output: &mut ImageWriter) -> ImageResult<Vec<(&'static str, usize)>> {
                let mut sizes = Vec::new();
                $(
                    let start = output.position();
                    ImageCodec::put(&self.$field, output)?;
                    sizes.push((stringify!($field), output.position() - start));
                )*
                let start = output.position();
                put_encoded_column(&self.scheme_schema_expectations, output)?;
                sizes.push(("scheme_schema_expectations", output.position() - start));
                let start = output.position();
                put_encoded_column(&self.scheme_schema_instances, output)?;
                sizes.push(("scheme_schema_instances", output.position() - start));
                let start = output.position();
                put_encoded_column(&self.scheme_schema_definitions, output)?;
                sizes.push(("scheme_schema_definitions", output.position() - start));
                let start = output.position();
                put_encoded_column(&self.scheme_schema_arguments, output)?;
                sizes.push(("scheme_schema_arguments", output.position() - start));
                let start = output.position();
                put_encoded_column(&self.scheme_schema_children, output)?;
                sizes.push(("scheme_schema_children", output.position() - start));
                let start = output.position();
                put_encoded_value(&self.schema_identities, output)?;
                sizes.push(("schema_identities", output.position() - start));
                let start = output.position();
                put_semantic(&self.semantic, output)?;
                sizes.push(("semantic", output.position() - start));
                Ok(sizes)
            }

            pub(super) fn take_image(
                input: &mut ImageReader<'_>,
                symbols: crate::symbol::SymbolOwner,
                module_layout: Option<Arc<ModuleImageLayout>>,
            ) -> ImageResult<(Self, Option<Arc<EncodedSchemaColumns>>)> {
                let ($($field,)*) = ($(ImageCodec::take(input).map(|value: $ty| value)?,)*);
                let expectations = EncodedColumn::take(input)?;
                let instances = EncodedColumn::take(input)?;
                let definitions = EncodedColumn::take(input)?;
                let arguments = EncodedColumn::take(input)?;
                let children = EncodedColumn::take(input)?;
                let schema_identities = EncodedValue::take(input)?;
                let symbols_table: Arc<[Name]> = input.symbols.as_deref().unwrap_or_default().into();
                let semantic = take_semantic(input, symbols)?;
                let encoded = Some(Arc::new(EncodedSchemaColumns {
                    symbols: symbols_table,
                    module_layout,
                    expectations,
                    instances,
                    definitions,
                    arguments,
                    children,
                    schema_identities,
                }));
                Ok((Self {
                    $($field,)*
                    scheme_schema_expectations: Vec::new(),
                    scheme_schema_instances: Vec::new(),
                    scheme_schema_definitions: Vec::new(),
                    scheme_schema_arguments: Vec::new(),
                    scheme_schema_children: Vec::new(),
                    schema_identities: BTreeMap::new(),
                    semantic,
                }, encoded))
            }
        }
    };
}

/// Packs one lazy column as `u32 count | u32 byte length | element bytes`.
fn put_encoded_column<T: ImageCodec>(values: &[T], output: &mut ImageWriter) -> ImageResult<()> {
    let Ok(count) = u32::try_from(values.len()) else { return unsupported("a pool is longer than u32") };
    output.u32(count);
    let start = output.position();
    output.u32(0);
    for value in values {
        value.put(output)?;
    }
    let Ok(len) = u32::try_from(output.position() - start - 4) else { return unsupported("a column is longer than u32") };
    output.bytes[start..start + 4].copy_from_slice(&len.to_le_bytes());
    Ok(())
}

/// Packs one lazy value as `u32 byte length | encoded value`.
fn put_encoded_value<T: ImageCodec>(value: &T, output: &mut ImageWriter) -> ImageResult<()> {
    let start = output.position();
    output.u32(0);
    value.put(output)?;
    let Ok(len) = u32::try_from(output.position() - start - 4) else { return unsupported("a value is longer than u32") };
    output.bytes[start..start + 4].copy_from_slice(&len.to_le_bytes());
    Ok(())
}

/// One image value decoded on its first read.
#[derive(Debug)]
pub(super) struct EncodedValue<T> {
    bytes: Box<[u8]>,
    decoded: std::sync::OnceLock<Result<Box<T>, IrVerifyError>>,
}

impl<T: ImageCodec> EncodedValue<T> {
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let len = input.u32()? as usize;
        let bytes: Box<[u8]> = input.take_bytes(len)?.into();
        Ok(Self { bytes, decoded: std::sync::OnceLock::new() })
    }

    fn get(&self, symbols: &[Name], module_layout: Option<&ModuleImageLayout>, what: &str) -> Result<&T, IrVerifyError> {
        let decoded = self.decoded.get_or_init(|| {
            let mut reader = ImageReader::new(&self.bytes);
            reader.symbols = Some(Cow::Borrowed(symbols));
            reader.module_layout = module_layout;
            T::take(&mut reader)
                .and_then(|value| { reader.finish()?; Ok(value) })
                .map(Box::new)
                .map_err(|error| {
                    let detail = match error { ImageError::Malformed(detail) | ImageError::Unsupported(detail) => detail };
                    IrVerifyError::new(format!("{what} column: {detail}"))
                })
        });
        decoded.as_deref().map_err(Clone::clone)
    }

    fn retained_bytes(&self) -> usize {
        self.bytes.len()
    }
}

/// One image column decoded on its first read. The image keeps the column's
/// bytes; reading it once decodes every element, checking every field the
/// eager decoder checks.
#[derive(Debug)]
pub(super) struct EncodedColumn<T> {
    count: usize,
    bytes: Box<[u8]>,
    decoded: std::sync::OnceLock<Result<Box<[T]>, IrVerifyError>>,
}

impl<T: ImageCodec> EncodedColumn<T> {
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let count = input.len()?;
        let len = input.u32()? as usize;
        let bytes: Box<[u8]> = input.take_bytes(len)?.into();
        Ok(Self { count, bytes, decoded: std::sync::OnceLock::new() })
    }

    fn len(&self) -> usize {
        self.count
    }

    fn get(&self, symbols: &[Name], module_layout: Option<&ModuleImageLayout>, what: &str) -> Result<&[T], IrVerifyError> {
        let decoded = self.decoded.get_or_init(|| {
            let mut reader = ImageReader::new(&self.bytes);
            reader.symbols = Some(Cow::Borrowed(symbols));
            reader.module_layout = module_layout;
            T::take_vec(&mut reader, self.count)
                .and_then(|values| { reader.finish()?; Ok(values) })
                .map(Box::<[T]>::from)
                .map_err(|error| {
                    let detail = match error { ImageError::Malformed(detail) | ImageError::Unsupported(detail) => detail };
                    IrVerifyError::new(format!("{what} column: {detail}"))
                })
        });
        decoded.as_deref().map_err(Clone::clone)
    }

    fn retained_bytes(&self) -> usize {
        self.bytes.len()
    }
}

/// The schema tables of a decoded image, kept encoded until a read needs them.
#[derive(Debug)]
pub(super) struct EncodedSchemaColumns {
    symbols: Arc<[Name]>,
    module_layout: Option<Arc<ModuleImageLayout>>,
    expectations: EncodedColumn<schemes::FullSchemeSchemaExpectation>,
    instances: EncodedColumn<schemes::FullSchemeSchemaInstance>,
    definitions: EncodedColumn<schemes::FullSchemeSchemaDefinition>,
    arguments: EncodedColumn<SchemeTypeId>,
    children: EncodedColumn<schemes::FullSchemeSchemaChild>,
    schema_identities: EncodedValue<BTreeMap<crate::syntax::arena::TypeDefId, crate::sema::check::SchemaIdentity>>,
}

impl EncodedSchemaColumns {
    pub(super) fn expectations(&self) -> Result<&[schemes::FullSchemeSchemaExpectation], IrVerifyError> {
        self.expectations.get(&self.symbols, self.module_layout.as_deref(), "scheme schema expectations")
    }

    pub(super) fn instances(&self) -> Result<&[schemes::FullSchemeSchemaInstance], IrVerifyError> {
        self.instances.get(&self.symbols, self.module_layout.as_deref(), "scheme schema instances")
    }

    pub(super) fn definitions(&self) -> Result<&[schemes::FullSchemeSchemaDefinition], IrVerifyError> {
        self.definitions.get(&self.symbols, self.module_layout.as_deref(), "scheme schema definitions")
    }

    pub(super) fn arguments(&self) -> Result<&[SchemeTypeId], IrVerifyError> {
        self.arguments.get(&self.symbols, self.module_layout.as_deref(), "scheme schema arguments")
    }

    pub(super) fn children(&self) -> Result<&[schemes::FullSchemeSchemaChild], IrVerifyError> {
        self.children.get(&self.symbols, self.module_layout.as_deref(), "scheme schema children")
    }

    pub(super) fn schema_identities(&self) -> Result<&BTreeMap<crate::syntax::arena::TypeDefId, crate::sema::check::SchemaIdentity>, IrVerifyError> {
        self.schema_identities.get(&self.symbols, self.module_layout.as_deref(), "schema identities")
    }


    pub(super) fn expectations_len(&self) -> usize {
        self.expectations.len()
    }

    pub(super) fn instances_len(&self) -> usize {
        self.instances.len()
    }

    pub(super) fn arguments_len(&self) -> usize {
        self.arguments.len()
    }

    pub(super) fn children_len(&self) -> usize {
        self.children.len()
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.symbols.len() * size_of::<Name>()
            + self.expectations.retained_bytes()
            + self.instances.retained_bytes()
            + self.definitions.retained_bytes()
            + self.arguments.retained_bytes()
            + self.children.retained_bytes()
            + self.schema_identities.retained_bytes()
    }
}

raw_full_rows! {
    source_id: SourceId,
    tags: Vec<FullTag>,
    resource_transfers: Vec<bool>,
    checked_call_target_required: Vec<bool>,
    data: Vec<IrData>,
    extra: Vec<u32>,
    patterns: Vec<FullPatternTag>,
    pattern_data: Vec<IrData>,
    stages: Vec<FullStageTag>,
    stage_data: Vec<IrData>,
    values: Vec<FullValueTag>,
    value_data: Vec<IrData>,
    blocks: Vec<FullBlock>,
    driver_steps: Vec<FullDriverStep>,
    driver_slots: Vec<FullDriverSlot>,
    driver_writers: Vec<FullDriverWriter>,
    driver_sync: Vec<FullDriverSync>,
    driver_regions: Vec<FullDriverRegion>,
    driver_programs: Vec<FullDriverProgram>,
    binding_identities: Vec<FullBindingIdentity>,
    driver_root: u32,
    functions: Vec<FullFunction>,
    slot_type_facts: Vec<u32>,
    checked_expr_types: Vec<FullCheckedExprType>,
    checked_call_targets: Vec<FullCheckedCallTarget>,
    checked_pattern_variants: BTreeMap<CheckedPatternVariantKey, FullPatternVariantSchema>,
    declared_pattern_variants: BTreeMap<CheckedPatternVariantKey, FullPatternVariantSchema>,
    function_instruction_starts: Vec<u32>,
    function_metadata: Vec<FullFunctionMetadata>,
    function_return_schemas: Vec<Option<schemes::FullSchemeSchemaExpectationId>>,
    function_parameter_schemas: Vec<Vec<Option<schemes::FullSchemeSchemaExpectationId>>>,
    schemes: Vec<schemes::FullScheme>,
    scheme_types: Vec<FullSchemeTypeNode>,
    scheme_callable_monotypes: Vec<schemes::FullSchemeCallableMonotype>,
    scheme_callable_values: Vec<scheme_values::FullSchemeCallableValue>,
    scheme_callable_targets: Vec<scheme_values::FullSchemeCallableTarget>,
    scheme_callable_binders: Vec<u32>,
    scheme_callable_calls: Vec<scheme_values::FullSchemeCallableCall>,
    value_materializations: Vec<value_materialization::FullValueMaterialization>,
    materialization_nodes: Vec<value_materialization::FullMaterializationNode>,
    materialization_edges: Vec<value_materialization::FullMaterializationEdge>,
    materialization_leaves: Vec<value_materialization::FullMaterializationLeaf>,
    scheme_callable_parameters: Vec<schemes::FullSchemeCallableParameter>,
    scheme_fields: Vec<schemes::FullSchemeField>,
    scheme_children: Vec<SchemeTypeId>,
    scheme_type_parameters: Vec<schemes::FullSchemeTypeParameter>,
    scheme_row_parameters: Vec<schemes::FullSchemeRowParameter>,
    scheme_row_lacks: Vec<u32>,
    scheme_params: Vec<schemes::FullSchemeParam>,
    scheme_validations: Vec<schemes::FullSchemeValidation>,
    scheme_effects: Vec<Effect>,
    scheme_effect_parameters: Vec<schemes::FullEffectParameter>,
    scheme_effect_terms: Vec<schemes::FullEffectTerm>,
    scheme_effect_predicates: Vec<schemes::FullEffectPredicate>,
    scheme_applications: Vec<schemes::FullSchemeApplication>,
    scheme_operations: Vec<schemes::FullSealedOperation>,
    scheme_methods: Vec<schemes::FullSchemeMethod>,
    call_guard_bindings: Vec<guard_schemes::FullGuardBinding>,
    scheme_guard_reads: Vec<guard_schemes::FullGuardRead>,
    scheme_guards: Vec<guard_schemes::FullGuardScope>,
    scheme_guard_calls: Vec<guard_schemes::FullGuardCall>,
    scheme_method_slots: Vec<u32>,
    scheme_method_arguments: Vec<SchemeTypeId>,
    call_operation_bindings: Vec<schemes::FullOperationBinding>,
    call_method_bindings: Vec<schemes::FullMethodBinding>,
    call_wrapper_bindings: Vec<schemes::FullWrapperBinding>,
    wrapper_contributions: Vec<schemes::FullWrapperContribution>,
    wrapper_captures: Vec<schemes::FullWrapperCapture>,
    wrapper_completions: Vec<schemes::FullWrapperCompletion>,
    wrapper_handlers: Vec<schemes::FullWrapperHandler>,
    wrapper_fields: Vec<schemes::FullWrapperField>,
    wrapper_key_validations: Vec<schemes::FullWrapperKeyValidation>,
    scheme_wrappers: Vec<schemes::FullWrapper>,
    scheme_application_arguments: Vec<schemes::FullApplicationArgument>,
    scheme_proc_returns: Vec<schemes::FullProcReturnEnvelope>,
    call_application_bindings: Vec<schemes::FullApplicationBinding>,
    call_application_slots: Vec<u32>,
    scheme_application_calls: Vec<schemes::FullSchemeApplicationCall>,
    scheme_application_returns: Vec<schemes::FullSchemeApplicationReturn>,
    call_effect_arguments: Vec<schemes::FullEffectArgument>,
    requirement_schema_roots: Vec<(u32, schemes::FullSchemeSchemaExpectationId)>,
    call_instantiations: Vec<schemes::FullCallInstantiation>,
    call_type_arguments: Vec<schemes::FullTypeArgument>,
    call_row_arguments: Vec<schemes::FullRowArgument>,
    call_row_fields: Vec<schemes::FullRowEvidenceField>,
    scheme_body_facts: Vec<schemes::FullSchemeBodyFact>,
    params: Vec<FullParam>,
    param_cold: Vec<FullParamCold>,
    captures: Vec<FullCapture>,
    validations: Vec<FullValidation>,
    strings: Vec<IrRange>,
    string_bytes: Vec<u8>,
    bytes: Vec<IrRange>,
    byte_data: Vec<u8>,
    prepared_regexes: Vec<RegexValue>,
    prepared_constants: Vec<PreparedConstantValue<TypeId>>,
    wire_enums: Vec<Arc<crate::sema::wire_enums::WireEnumMapping>>,
    prepared_schemas: Vec<Arc<crate::runtime::eval::require::PreparedSchema>>,
    prepared_module_call_plans: Vec<Arc<crate::runtime::eval::ModuleCallPlan>>,
    registered_calls: BTreeMap<u32, Arc<crate::sema::schemes::RegisteredCallPlan>>,
    locations: Vec<IrLocation>,
    location_sources: Vec<SourceId>,
    runtime_ops: Vec<RuntimeOp>,
    assign_ops: Vec<AssignOp>,
    binary_ops: Vec<BinaryOp>,
    run_kinds: Vec<RunKind>,
    redirection_kinds: Vec<RedirectionKind>,
    links: Vec<FullLink>,
    link_parameter_schemas: Vec<Vec<Option<schemes::FullSchemeSchemaExpectationId>>>,
    link_return_schemas: Vec<Option<schemes::FullSchemeSchemaExpectationId>>,
}

#[derive(Clone, Debug)]
pub(super) struct RawFullProgram {
    script_driver: ScriptDriver,
    pub(super) rows: RawFullRows,
    pub(super) sources: Arc<SourceMap>,
    pub(super) binding_namespace: u64,
    pub(super) dynamic_module: bool,
    pub(super) function_definition_spans: Vec<Span>,
    pub(super) statement_spans: Arc<[Option<Span>]>,
    encoded_schema: Option<Arc<EncodedSchemaColumns>>,
    extra_symbols: Option<Box<[u64]>>,
}

impl RawFullProgram {
    #[cfg(test)]
    pub(super) fn capture(program: &FullProgram) -> Self {
        Self {
            rows: RawFullRows::capture(program).expect("captured program schema columns decode"),
            script_driver: *program.script_driver,
            sources: Arc::clone(&program.sources),
            binding_namespace: program.binding_namespace,
            dynamic_module: program.dynamic_identities.is_some(),
            function_definition_spans: program.function_definition_spans.clone(),
            statement_spans: Arc::clone(&program.statement_spans),
            encoded_schema: None,
            extra_symbols: None,
        }
    }

    pub(super) fn into_program(self) -> FullProgram {
        let (store, symbols) = self.rows.into_store(self.encoded_schema, self.extra_symbols);
        let dynamic_identities = self.dynamic_module.then(|| (0..store.functions.len()).map(|_| std::sync::OnceLock::new()).collect());
        let statement_match_indexes = statement_matches::StatementMatchIndexes::from_tags(&store.tags);
        FullProgram {
            script_driver: Box::new(self.script_driver),
            store,
            statement_match_indexes,
            statement_spans: self.statement_spans,
            sources: self.sources,
            symbols,
            binding_namespace: self.binding_namespace,
            dynamic_identities,
            external_scopes: ExternalScopes::default(),
            function_definition_spans: self.function_definition_spans,
            headers: DecodedRows::default(),
            parameter_contracts: DecodedRows::default(),
            traceback_names: DecodedRows::default(),
            leaf_rows: DecodedRows::default(),
            identities: std::sync::OnceLock::new(),
            lazy_identities: LazyIdentities::default(),
            links: ProgramLinks::default(),
            shared_strings: super::SharedStringCache::default(),
            #[cfg(feature = "native-lex")]
            native: std::sync::OnceLock::new(),
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) enum ImageError {
    Malformed(String),
    Unsupported(String),
}

fn image_error(error: IrVerifyError) -> ImageError {
    ImageError::Malformed(error.message.clone())
}

pub(in crate::runtime::eval) type ImageResult<T> = Result<T, ImageError>;

pub(super) fn malformed<T>(message: impl Into<String>) -> ImageResult<T> {
    Err(ImageError::Malformed(message.into()))
}

pub(super) fn unsupported<T>(message: impl Into<String>) -> ImageResult<T> {
    Err(ImageError::Unsupported(message.into()))
}

#[derive(Default)]
pub(super) enum SymbolCanon {
    #[default]
    Raw,
    Collect(rustc_hash::FxHashSet<Name>),
    Canonical(FxHashMap<u32, u32>),
}

pub(super) fn first_dynamic_symbol() -> u32 {
    static FIRST: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *FIRST.get_or_init(|| (0..u32::MAX).find(|raw| !Name::from_symbol(Symbol::from_raw(*raw)).is_preloaded())
        .expect("the symbol space has dynamic identities"))
}

#[derive(Default)]
pub(super) struct ImageWriter {
    pub(super) bytes: Vec<u8>,
    type_ids: BTreeMap<u64, u64>,
    effect_ids: BTreeMap<u64, u64>,
    owners: BTreeMap<u64, u64>,
    symbols: SymbolCanon,
    sources: Option<Arc<SourceMap>>,
    module_layout: Option<Arc<ModuleImageLayout>>,
    extent: Option<ImageExtent>,
}

/// The sources and schema declarations an encoded program names.
#[derive(Default)]
pub(crate) struct ImageExtent {
    pub(crate) sources: rustc_hash::FxHashSet<SourceId>,
    pub(crate) definitions: rustc_hash::FxHashSet<crate::syntax::arena::TypeDefId>,
}

impl ImageWriter {
    fn symbol(&mut self, name: Name) -> ImageResult<u32> {
        let raw = name.symbol().raw();
        if name.is_preloaded() {
            return Ok(raw);
        }
        match &mut self.symbols {
            SymbolCanon::Raw => Ok(raw),
            SymbolCanon::Collect(names) => {
                if !names.contains(&name) {
                    if name.as_str().as_str() == INVALID_SYMBOL_TEXT {
                        return unsupported(format!("symbol {raw} has no live spelling"));
                    }
                    names.insert(name);
                }
                Ok(raw)
            }
            SymbolCanon::Canonical(table) => table.get(&raw).copied()
                .map_or_else(|| unsupported(format!("symbol `{}` is missing from the image table", name.as_str())), Ok),
        }
    }

    pub(super) fn position(&self) -> usize {
        self.bytes.len()
    }

    fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    fn u16(&mut self, value: u16) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn len(&mut self, len: usize) -> ImageResult<()> {
        let Ok(len) = u32::try_from(len) else { return unsupported("a pool is longer than u32") };
        self.u32(len);
        Ok(())
    }

    fn raw(&mut self, bytes: &[u8]) -> ImageResult<()> {
        self.len(bytes.len())?;
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }
}

pub(super) struct ImageReader<'a> {
    input: &'a [u8],
    depth: u32,
    type_ids: BTreeMap<u64, crate::sema::constraints::TypeVariableId>,
    effect_ids: BTreeMap<u64, crate::sema::constraints::EffectVariableId>,
    owners: BTreeMap<u64, crate::sema::scheme_callable::SchemeCallableOwner>,
    symbols: Option<Cow<'a, [Name]>>,
    sources: Option<&'a SourceMap>,
    module_layout: Option<&'a ModuleImageLayout>,
    regexes: BTreeMap<String, Arc<regex_lite::Regex>>,
}

impl<'a> ImageReader<'a> {
    pub(super) fn new(input: &'a [u8]) -> Self {
        Self { input, depth: 0, type_ids: BTreeMap::new(), effect_ids: BTreeMap::new(), owners: BTreeMap::new(), symbols: None, sources: None, module_layout: None, regexes: BTreeMap::new() }
    }

    fn with_sources(input: &'a [u8], sources: &'a SourceMap) -> Self {
        Self { sources: Some(sources), ..Self::new(input) }
    }

    fn symbol(&self, word: u32) -> ImageResult<Name> {
        let Some(table) = &self.symbols else { return Ok(Name::from_symbol(Symbol::from_raw(word))) };
        let first = first_dynamic_symbol();
        if word < first {
            return Ok(Name::from_symbol(Symbol::from_raw(word)));
        }
        table.get((word - first) as usize).copied().map_or_else(|| malformed(format!("symbol word {word} names no image table entry")), Ok)
    }

    fn array<const N: usize>(&mut self) -> ImageResult<[u8; N]> {
        let Some((head, rest)) = self.input.split_first_chunk::<N>() else { return malformed("image ends early") };
        self.input = rest;
        Ok(*head)
    }

    fn u8(&mut self) -> ImageResult<u8> {
        Ok(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> ImageResult<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    fn u32(&mut self) -> ImageResult<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn u64(&mut self) -> ImageResult<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    fn len(&mut self) -> ImageResult<usize> {
        let len = self.u32()? as usize;
        if len > self.input.len() {
            return malformed("a pool is longer than the rest of the image");
        }
        Ok(len)
    }

    fn raw(&mut self) -> ImageResult<&'a [u8]> {
        let len = self.len()?;
        let (head, rest) = self.input.split_at(len);
        self.input = rest;
        Ok(head)
    }

    /// Takes `len` bytes from the image, refusing a length past its end.
    fn take_bytes(&mut self, len: usize) -> ImageResult<&'a [u8]> {
        if len > self.input.len() {
            return malformed("image ends early");
        }
        let (head, rest) = self.input.split_at(len);
        self.input = rest;
        Ok(head)
    }

    /// Decodes a vector of a plain scalar type whose image bytes are its
    /// in-memory little-endian representation, in one copy.
    #[cfg(target_endian = "little")]
    fn take_plain_vec<T: PlainWord>(&mut self, len: usize) -> ImageResult<Vec<T>> {
        let Some(bytes) = len.checked_mul(size_of::<T>()) else {
            return malformed("a pool is longer than the rest of the image");
        };
        crate::runtime::process::preparation_checkpoint();
        let head = self.take_bytes(bytes)?;
        let mut values = Vec::<T>::with_capacity(len);
        // SAFETY: structure(none): this reads only the image's `head` bytes,
        // already checked to hold `len * size_of::<T>()` initialized bytes.
        // `T` is one of the plain scalar word types (`u32`, `u64`, `i64`),
        // whose little-endian image bytes are their memory and every bit
        // pattern of which is a valid value, and `values` has room for `len`
        // values, so the copy initializes all of them.
        unsafe {
            std::ptr::copy_nonoverlapping(head.as_ptr(), values.as_mut_ptr().cast::<u8>(), bytes);
            values.set_len(len);
        }
        Ok(values)
    }

    fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> ImageResult<T>) -> ImageResult<T> {
        if self.depth >= 64 {
            return malformed("image values nest too deeply");
        }
        self.depth += 1;
        let value = read(self);
        self.depth -= 1;
        value
    }

    pub(super) fn finish(self) -> ImageResult<()> {
        if self.input.is_empty() { Ok(()) } else { malformed("image has trailing bytes") }
    }
}

/// Little-endian scalar types whose image bytes are their memory and whose
/// every bit pattern is a valid value. While the trait is private to this
/// module, only the implementations below reach the bulk vector read.
#[cfg(target_endian = "little")]
trait PlainWord: Copy + 'static {}
#[cfg(target_endian = "little")]
impl PlainWord for u32 {}
#[cfg(target_endian = "little")]
impl PlainWord for u64 {}
#[cfg(target_endian = "little")]
impl PlainWord for i64 {}
const _: () = assert!(size_of::<bool>() == 1);
#[cfg(target_endian = "little")]
const _: () = assert!(size_of::<IrData>() == 8);
#[cfg(target_endian = "little")]
const _: () = assert!(size_of::<IrRange>() == 8);
#[cfg(target_endian = "little")]
const _: () = assert!(size_of::<IrLocation>() == 8);
#[cfg(target_endian = "little")]
const _: () = assert!(size_of::<FullBlock>() == 20);

/// Structs of plain little-endian words whose field order is their memory
/// order, with no padding; their vectors decode with one copy.
macro_rules! bulk_structs {
    ($($ty:ty { $($field:ident),* $(,)? })*) => {$(
        impl ImageCodec for $ty {
            fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
                type This = $ty;
                let This { $($field),* } = self;
                $(ImageCodec::put($field, output)?;)*
                Ok(())
            }

            fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
                type This = $ty;
                Ok(This { $($field: ImageCodec::take(input)?),* })
            }

            #[cfg(target_endian = "little")]
            fn take_vec(input: &mut ImageReader<'_>, len: usize) -> ImageResult<Vec<Self>> {
                input.take_plain_vec(len)
            }
        }

        #[cfg(target_endian = "little")]
        impl PlainWord for $ty {}
    )*};
}

pub(super) trait ImageCodec: Sized {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()>;
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self>;
    /// Decodes the `len` elements of a vector after its length word. Plain
    /// scalar columns override the element-by-element default with one bulk
    /// read of their fixed-width encoding.
    fn take_vec(input: &mut ImageReader<'_>, len: usize) -> ImageResult<Vec<Self>> {
        let mut values = Vec::with_capacity(len.min(input.input.len() / size_of::<Self>().max(1)));
        for index in 0..len {
            if index & 4095 == 4095 {
                crate::runtime::process::preparation_checkpoint();
            }
            values.push(Self::take(input)?);
        }
        Ok(values)
    }
}

impl ImageCodec for u8 {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.u8(*self);
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        input.u8()
    }

    fn take_vec(input: &mut ImageReader<'_>, len: usize) -> ImageResult<Vec<Self>> {
        crate::runtime::process::preparation_checkpoint();
        Ok(input.take_bytes(len)?.to_vec())
    }
}

impl ImageCodec for u32 {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.u32(*self);
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        input.u32()
    }

    #[cfg(target_endian = "little")]
    fn take_vec(input: &mut ImageReader<'_>, len: usize) -> ImageResult<Vec<Self>> {
        input.take_plain_vec(len)
    }
}

impl ImageCodec for u64 {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.u64(*self);
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        input.u64()
    }

    #[cfg(target_endian = "little")]
    fn take_vec(input: &mut ImageReader<'_>, len: usize) -> ImageResult<Vec<Self>> {
        input.take_plain_vec(len)
    }
}

impl ImageCodec for i64 {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.bytes.extend_from_slice(&self.to_le_bytes());
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(i64::from_le_bytes(input.array()?))
    }

    #[cfg(target_endian = "little")]
    fn take_vec(input: &mut ImageReader<'_>, len: usize) -> ImageResult<Vec<Self>> {
        input.take_plain_vec(len)
    }
}

impl ImageCodec for usize {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        let Ok(value) = u64::try_from(*self) else { return unsupported("a size exceeds u64") };
        output.u64(value);
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        usize::try_from(input.u64()?).or_else(|_| malformed("a size exceeds usize"))
    }
}

impl ImageCodec for bool {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.u8(u8::from(*self));
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        match input.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => malformed("a flag is not 0 or 1"),
        }
    }

    fn take_vec(input: &mut ImageReader<'_>, len: usize) -> ImageResult<Vec<Self>> {
        let bytes = input.take_bytes(len)?;
        if bytes.iter().any(|&byte| byte > 1) {
            return malformed("a flag is not 0 or 1");
        }
        let mut values: Vec<Self> = Vec::with_capacity(len);
        // SAFETY: structure(none): every byte of `bytes` was checked to be 0 or
        // 1, the only valid `bool` bit patterns, and `bool` is one byte wide, so
        // the copy initializes all `len` elements of `values`.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), values.as_mut_ptr().cast::<u8>(), len);
            values.set_len(len);
        }
        Ok(values)
    }
}

impl ImageCodec for NonZeroU32 {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.u32(self.get());
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        NonZeroU32::new(input.u32()?).map_or_else(|| malformed("a nonzero word is zero"), Ok)
    }
}

impl<T: ImageCodec + Copy + Default, const N: usize> ImageCodec for [T; N] {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.iter().try_for_each(|value| value.put(output))
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let mut values = [T::default(); N];
        for value in &mut values {
            *value = T::take(input)?;
        }
        Ok(values)
    }
}

impl<T: ImageCodec> ImageCodec for Option<T> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        match self {
            None => {
                output.u8(0);
                Ok(())
            }
            Some(value) => {
                output.u8(1);
                value.put(output)
            }
        }
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        match input.u8()? {
            0 => Ok(None),
            1 => Ok(Some(T::take(input)?)),
            _ => malformed("an option tag is not 0 or 1"),
        }
    }
}

impl<T: ImageCodec> ImageCodec for Vec<T> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.len(self.len())?;
        self.iter().try_for_each(|value| value.put(output))
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let len = input.len()?;
        T::take_vec(input, len)
    }
}

impl<T: ImageCodec> ImageCodec for Box<T> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.as_ref().put(output)
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(Box::new(T::take(input)?))
    }
}

impl<T: ImageCodec> ImageCodec for Arc<T> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.as_ref().put(output)
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(Arc::new(T::take(input)?))
    }
}

impl<T: ImageCodec> ImageCodec for crate::sema::types::Composite<T> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        (**self).put(output)
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(Self::new(T::take(input)?))
    }
}

impl<A: smallvec::Array> ImageCodec for smallvec::SmallVec<A>
where
    A::Item: ImageCodec,
{
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.len(self.len())?;
        self.iter().try_for_each(|value| value.put(output))
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let len = input.len()?;
        let mut values = Self::new();
        for index in 0..len {
            if index & 4095 == 4095 {
                crate::runtime::process::preparation_checkpoint();
            }
            values.push(A::Item::take(input)?);
        }
        Ok(values)
    }
}

impl<T: ImageCodec> ImageCodec for Arc<[T]> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.len(self.len())?;
        self.iter().try_for_each(|value| value.put(output))
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let items = Vec::<T>::take(input)?;
        Ok(if items.is_empty() { Self::default() } else { items.into() })
    }
}

impl ImageCodec for String {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.raw(self.as_bytes())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        std::str::from_utf8(input.raw()?).map(str::to_owned).or_else(|_| malformed("text is not UTF-8"))
    }
}

impl ImageCodec for Arc<str> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.raw(self.as_bytes())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        std::str::from_utf8(input.raw()?).map(Arc::from).or_else(|_| malformed("text is not UTF-8"))
    }
}

impl<A: ImageCodec, B: ImageCodec> ImageCodec for (A, B) {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.0.put(output)?;
        self.1.put(output)
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok((A::take(input)?, B::take(input)?))
    }
}

impl<K: ImageCodec + Ord, V: ImageCodec> ImageCodec for BTreeMap<K, V> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.len(self.len())?;
        self.iter().try_for_each(|(key, value)| {
            key.put(output)?;
            value.put(output)
        })
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let len = input.len()?;
        let mut values = BTreeMap::new();
        for _ in 0..len {
            let key = K::take(input)?;
            if values.insert(key, V::take(input)?).is_some() {
                return malformed("a map repeats a key");
            }
        }
        Ok(values)
    }
}

impl<K: ImageCodec + Ord> ImageCodec for BTreeSet<K> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.len(self.len())?;
        self.iter().try_for_each(|key| key.put(output))
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let len = input.len()?;
        let mut values = BTreeSet::new();
        for _ in 0..len {
            if !values.insert(K::take(input)?) {
                return malformed("a set repeats a key");
            }
        }
        Ok(values)
    }
}

impl ImageCodec for Name {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        let word = output.symbol(*self)?;
        output.u32(word);
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let word = input.u32()?;
        input.symbol(word)
    }
}

impl ImageCodec for FunctionName {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        if let Some(name) = self.as_name() {
            output.u8(0);
            name.put(output)
        } else if let Some(name) = self.as_qualified() {
            output.u8(1);
            name.namespace.put(output)?;
            name.member.put(output)
        } else {
            unsupported("function name has no spelling")
        }
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        match input.u8()? {
            0 => Ok(FunctionName::name(Name::take(input)?)),
            1 => Ok(FunctionName::qualified(QualifiedName::new(Name::take(input)?, Name::take(input)?))),
            _ => malformed("function name tag is invalid"),
        }
    }
}

impl ImageCodec for SourceId {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        if let Some(extent) = &mut output.extent { extent.sources.insert(*self); }
        let word = match (&output.module_layout, &output.sources) {
            (Some(layout), _) => layout.sources.iter().position(|id| id == self)
                .ok_or_else(|| ImageError::Unsupported("source outside the module closure".into()))?,
            (_, Some(sources)) => sources.files().binary_search_by_key(self, crate::source::SourceFile::id)
                .map_err(|_| ImageError::Unsupported("a source id names no file of the program's source map".into()))?,
            (_, None) => self.raw(),
        };
        let Ok(word) = u32::try_from(word) else { return unsupported("source id exceeds u32") };
        output.u32(word);
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let word = input.u32()? as usize;
        match (input.module_layout, input.sources) {
            (Some(layout), _) => layout.sources.get(word).copied().map_or_else(|| malformed("source outside the module closure"), Ok),
            (_, Some(sources)) => sources.files().get(word).map(crate::source::SourceFile::id).map_or_else(|| malformed("a source ordinal names no loaded file"), Ok),
            (_, None) => Ok(SourceId::new(word)),
        }
    }
}

impl ImageCodec for Span {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.source_id.put(output)?;
        self.start().put(output)?;
        self.end().put(output)
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let source = SourceId::take(input)?;
        let start = usize::take(input)?;
        let end = usize::take(input)?;
        if end < start {
            return malformed("span ends before it starts");
        }
        if u32::try_from(start).is_err() || u32::try_from(end - start).is_err() {
            return malformed("span exceeds the source offset range");
        }
        if let Some(sources) = input.sources {
            let Some(text) = sources.get(source).map(|file| file.text()) else {
                return malformed("span names a source outside the loaded closure");
            };
            if end > text.len() || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
                return malformed("span falls outside its source text");
            }
        }
        Ok(Span::new(source, start, end))
    }
}

macro_rules! image_ir_ids {
    ($($ty:ty),* $(,)?) => {$(
        impl ImageCodec for $ty {
            fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
                output.u32(self.raw());
                Ok(())
            }

            fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
                <$ty>::from_raw(input.u32()?).map_or_else(|| malformed(concat!(stringify!($ty), " is invalid")), Ok)
            }
        }
    )*};
}

image_ir_ids!(TypeId, SignatureId, IrFunctionId);

macro_rules! image_scheme_ids {
    ($($ty:ty => $raw:ident),* $(,)?) => {$(
        impl ImageCodec for $ty {
            fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
                let Some(raw) = u32::try_from(self.$raw()).ok() else { return unsupported(concat!(stringify!($ty), " exceeds u32")) };
                output.u32(raw);
                Ok(())
            }

            fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
                <$ty>::from_raw(input.u32()?).or_else(|error| malformed(error.message.clone()))
            }
        }
    )*};
}

image_scheme_ids!(
    SchemeTypeId => raw,
    FullSchemeId => index,
    schemes::FullSchemeSchemaExpectationId => raw,
);

#[cfg(test)]
pub(super) trait UnitVariants: Sized + 'static {
    const ALL: &'static [Self];
}

macro_rules! image_unit_enums {
    ($($ty:ty { $($variant:ident),* $(,)? })*) => {$(
        #[cfg(test)]
        impl UnitVariants for $ty {
            const ALL: &'static [Self] = &[$(<$ty>::$variant),*];
        }

        impl ImageCodec for $ty {
            fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
                type This = $ty;
                output.u8(match self { $(This::$variant => This::$variant as u8,)* });
                Ok(())
            }

            fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
                type This = $ty;
                let raw = input.u8()?;
                $(
                    if raw == This::$variant as u8 {
                        return Ok(This::$variant);
                    }
                )*
                malformed(concat!(stringify!($ty), " tag is invalid"))
            }
        }
    )*};
}

image_unit_enums! {
    FullValueTag { Null, Unit, Int, Float, Duration, Bool, Str, Bytes, Regex, Path, Record, RecordVec, Stats, StatsBlob, Module, List, Map, Tag, ResultOk, Set, DenseList }
    FullStageTag {
        TextLines, JsonLines, Where, WhereBlock, Map, MapBlock, FlatMap, FlatMapBlock, BytesChunks, BatchCount, BatchMaxArgv,
        BatchMaxBytes, BatchLimits, Shuffle, Fold, ReduceBy, ReduceByConfigured, ParMap, ParMapBlock, ParMapFlatMapReduceBy, Tee,
        Each, TablePrint, TablePrintConfigured, Enumerate, Zip, Sort, SortBy, GroupBy, CountBy, Any, AnyBlock, All, AllBlock,
        UniqueBy, Count, Sum, Collect, First, Last, Min, Max, Take, Drop, Repeat, Range,
    }
    ScriptTail { Ordinary, MainCall, ForwardScriptArgs }
    FullDriverTag { Skip, Use, Let, LetRecord, Assign, Discard, Stmt, Expr, Defer, SignalHook }
    TypeTag {
        Any, Null, Bool, Int, Float, Duration, Str, Bytes, Digest, FsTree, Regex, Path, List, Map, Stream, Record, Module, Result, Status,
        EnvPathList, Error, ErrorFamily, ErrorVariant, ErrorFacet, ProcessError, Function, Command, ProcessHandle, NetJob, FsRoot,
        FsFile, Unit, Tag, Optional, UInt, ErasedRecord, DynamicModule, ExactModule, Union, Callable, Validated, Nominal, Set, Bounded,
        FsLock, SchemeCallable, SshSession, SqliteDb, TcpListener, TcpConnection, UdpSocket, HttpStream, Http2Connection, SharedMap,
    }
    crate::runtime::eval::indexed::full::schema::FullSchemeTypeTag {
        Ground, SchemeCallable, Parameter, Callable, List, Map, Stream, Set, Result, Optional, Record, Union, Validated,
    }
    crate::runtime::eval::indexed::full::schema::FullSchemeValidationTag { NonEmpty, RelPath, Nominal, Range }
    crate::runtime::eval::indexed::full::schema::FullSchemeSchemaComponentTag { Field, Item, Value, Key, Optional, Success, Error, CallableParameter, CallableReturn, UnionMember }
    value_materialization::FullMaterializationKind { Keep, Callable, Record, List, MapValues, Optional, Result, Module }
    CallableKind { Pure, Proc, Stream }
    crate::sema::callable_application::CallableKindRequirement { Pure, Effectful }
    crate::sema::schemes::IterationSourceKind { Direct, DirectOrResult }
    crate::sema::schemes::InstantiationRole { Call, Value }
    crate::sema::sealed_operation::TypeDomain { SortKey, CountKey, CollectItem, MinMaxItem, OrderingOperand, NegationOperand, CacheCallback }
    crate::sema::sealed_operation::SliceBounds { Unbounded, Start, End, Both }
    xsh_registry::signature::ArithmeticOperator { Add, Subtract, Multiply, Divide, Remainder }
    xsh_registry::signature::ArithmeticSignature { Integer, Float, StringConcatenation, ListConcatenation, SetDifference, DurationPair, DurationScale, IntegerScale, DurationRatio }
    crate::sema::sealed_operation::MembershipDomain { List, Set, Map, UnsignedMap, Record, Str, Bytes, Path, EnvPath }
    crate::sema::wrapper_operation::WrapperSelection { Optional, Result, Capture, KeyValidation, ProcCompletion }
    crate::syntax::arena::UnknownFields { Preserve, Reject, Strip }
    xsh_registry::types::BuiltinTypeParameter { Receiver, Element, Key, Value, Error }
    crate::modules::MethodReceiver { PathConstructor, Result, EnvPathList, Path, Int, Float, List, Map, Record, Stream, Str, Bytes, Status, Digest, FsTree, Regex, ProcessHandle, NetJob, FsRoot, FsFile, SharedMap, NonEmpty, RelPath, Set, SqliteDb, TcpListener, TcpConnection, UdpSocket, HttpStream, Http2Connection }
    CheckedPatternVariantKind { Tag, Error }
    Effect { Fs, Net, Process, Env, Time, Error, Io }
    AssignOp { Set, Add, Sub, Mul, Div, Rem }
    BinaryOp { ResultFallback, Or, And, Eq, Ne, Lt, Le, Gt, Ge, In, NotIn, Add, Sub, Mul, Div, Rem, Union, Intersect }
    RunKind { Plain, Status, CaptureText, CaptureBytes, CaptureTextRecord, CaptureBytesRecord, StreamText, StreamBytes }
    RedirectionKind { StdoutWrite, StdoutAppend, StdinRead, StderrWrite, StderrAppend, StdoutDup, StdinDup }
}

fn instruction_tag_table() -> &'static [Option<FullTag>; 256] {
    static TAGS: std::sync::OnceLock<[Option<FullTag>; 256]> = std::sync::OnceLock::new();
    TAGS.get_or_init(|| {
        let mut tags = [None; 256];
        for tag in schema::INSTRUCTION_TAGS {
            tags[*tag as usize] = Some(*tag);
        }
        tags
    })
}

impl ImageCodec for FullTag {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.u8(*self as u8);
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        instruction_tag_table()[usize::from(input.u8()?)].map_or_else(|| malformed("instruction tag is invalid"), Ok)
    }

    fn take_vec(input: &mut ImageReader<'_>, len: usize) -> ImageResult<Vec<Self>> {
        let bytes = input.take_bytes(len)?;
        let tags = instruction_tag_table();
        let mut values = Vec::with_capacity(len);
        for &byte in bytes {
            values.push(tags[usize::from(byte)].ok_or_else(|| ImageError::Malformed("instruction tag is invalid".into()))?);
        }
        Ok(values)
    }
}

impl ImageCodec for FullPatternTag {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.u8(*self as u8);
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let raw = input.u8()?;
        schema::PATTERN_TAGS.iter().copied().find(|tag| *tag as u8 == raw).map_or_else(|| malformed("pattern tag is invalid"), Ok)
    }
}

mod registry_runtime_ops {
    use crate::modules::RuntimeOp;
    include!(concat!(env!("OUT_DIR"), "/runtime_ops.rs"));
}

pub(super) fn registered_runtime_ops() -> &'static FxHashMap<u16, RuntimeOp> {
    static OPS: std::sync::OnceLock<FxHashMap<u16, RuntimeOp>> = std::sync::OnceLock::new();
    OPS.get_or_init(|| {
        let mut ops: FxHashMap<u16, RuntimeOp> = registry_runtime_ops::REGISTERED_RUNTIME_OPS
            .iter().map(|op| (*op as u16, *op)).collect();
        for module in crate::stdlib::CATALOG {
            for bridge in module.bridges {
                ops.insert(bridge.op as u16, bridge.op);
            }
        }
        ops
    })
}

impl ImageCodec for RuntimeOp {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        let raw = *self as u16;
        if registered_runtime_ops().get(&raw) != Some(self) {
            return unsupported(format!("runtime operation {self:?} has no registered signature"));
        }
        output.u16(raw);
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        registered_runtime_ops().get(&input.u16()?).copied().map_or_else(|| malformed("runtime operation is not registered"), Ok)
    }
}

impl ImageCodec for crate::sema::schemes::MethodRequirementKind {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        match self {
            Self::Family(family) => {
                output.u8(0);
                output.u8(family.raw());
            }
            Self::Named(named) => {
                output.u8(1);
                output.u16(named.raw());
            }
            Self::Function(function) => {
                output.u8(2);
                output.u16(function.raw());
            }
        }
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        match input.u8()? {
            0 => xsh_registry::signature::MethodFamilyId::from_raw(input.u8()?).map(Self::Family).map_or_else(|| malformed("method family is invalid"), Ok),
            1 => Ok(Self::Named(xsh_registry::signature::NamedMethodId::from_raw(input.u16()?))),
            2 => Ok(Self::Function(xsh_registry::signature::OverloadedFunctionId::from_raw(input.u16()?))),
            _ => malformed("method requirement tag is invalid"),
        }
    }
}

macro_rules! image_structs {
    ($($ty:ty { $($field:ident),* $(,)? })*) => {$(
        impl ImageCodec for $ty {
            fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
                type This = $ty;
                let This { $($field),* } = self;
                $(ImageCodec::put($field, output)?;)*
                Ok(())
            }

            fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
                type This = $ty;
                Ok(This { $($field: ImageCodec::take(input)?),* })
            }
        }
    )*};
}

impl ImageCodec for crate::sema::types::ModuleType {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.exports.put(output)?;
        self.exact.put(output)
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(Self { exports: ImageCodec::take(input)?, exact: ImageCodec::take(input)?, origin: crate::sema::types::ModuleOrigin::Unknown })
    }
}

macro_rules! image_field {
    ($field:ident, $input:ident) => {
        ImageCodec::take($input)?
    };
}

macro_rules! image_enums {
    ($($ty:ty {
        $($variant:ident $(($($tuple:ident),*))? $({$($named:ident),*})? = $index:literal),* $(,)?
    })*) => {$(
        impl ImageCodec for $ty {
            fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
                type This = $ty;
                match self {
                    $(This::$variant $(($($tuple),*))? $({$($named),*})? => {
                        output.u8($index);
                        $($(ImageCodec::put($tuple, output)?;)*)?
                        $($(ImageCodec::put($named, output)?;)*)?
                    })*
                }
                Ok(())
            }

            fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
                type This = $ty;
                match input.u8()? {
                    $($index => Ok(This::$variant $(($(image_field!($tuple, input)),*))? $({$($named: ImageCodec::take(input)?),*})?),)*
                    _ => malformed(concat!(stringify!($ty), " tag is invalid")),
                }
            }
        }
    )*};
}

bulk_structs! {
    IrData { lhs, rhs }
    IrRange { start, len }
    IrLocation { start, len }
    FullBlock { instructions, result, owner, flags, reserved }
}

image_structs! {
    crate::sema::types::TypedCallable { kind, sig }
    crate::sema::types::CallableType { params, return_ty, effects }
    crate::sema::types::CallableParamType { name, ty, defaulted, rest }
    FullDriverStep { data, slots, writers, instruction_start, slot_count, location, effects, registered_module_type, tag, reserved }
    FullDriverSlot { name, type_id, slot, binding_identity, flags, reserved }
    FullDriverWriter { binding_identity, slot }
    FullDriverSync { name, type_id, flags, reserved }
    FullDriverRegion { steps, sync, effects }
    FullDriverProgram { steps, regions, effects, owner }
    FullBindingIdentity { name, location, owner, flags, reserved }
    FullFunction { name, contract, params, captures, body, slot_count, slot_type_facts, checked_return_type }
    FullCheckedExprType { instruction, type_id, purpose }
    FullCheckedCallTarget { instruction, function }
    CheckedPatternVariantKey { kind, owner, variant }
    FullPatternVariantSchema { fields }
    FullPatternFieldType { name, type_id }
    FullFunctionMetadata { owner, flags, callable_kind, reserved }
    FullParam { name, flags, reserved }
    FullParamCold { param, default, validation }
    FullCapture { name, type_id, slot_and_flags, binding_identity, owner, use_location }
    FullLink { namespace, member, contract }
    FullValidation { type_id, name }
    FullSchemeTypeNode { first, second, children, tag, reserved }
    schemes::FullScheme {
        type_parameters, row_parameters, effect_parameters, params, return_type, return_schema, effects, effect_predicates,
        applications, operations, methods, wrappers, guard_calls, body_facts, guards, callable_kind, explicit_return,
        inferred_effects, reserved,
    }
    schemes::FullEffectContract { direct, terms, known, reserved }
    schemes::FullEffectParameter { id, binder }
    schemes::FullEffectTerm { binder, mask, reserved }
    schemes::FullEffectArgument { binder, expression }
    schemes::FullSchemeInvocation { callee, result, effects, arguments, proc_returns, kind }
    schemes::FullApplicationArgument { ty, kind }
    schemes::FullProcReturnEnvelope { result, propagated_errors }
    schemes::FullSchemeApplicationReturn { instruction, function, application, envelope }
    schemes::FullSchemeTypeParameter { id, binder, iteration_item, iteration_error, map_key, conversions, iteration_source_kind, iteration_policy }
    schemes::FullSchemeRowParameter { id, binder, lacks }
    schemes::FullSchemeParam { ty, schema }
    schemes::FullSchemeCallableMonotype { params, return_type, return_schema, effects, kind, reserved }
    schemes::FullSchemeCallableParameter { name, ty, schema, flags, reserved }
    schemes::FullSchemeField { name, ty }
    schemes::FullSchemeValidation { name, low, high, tag, reserved }
    schemes::FullCallInstantiation { instruction, arguments }
    schemes::FullInstantiation {
        type_arguments, row_arguments, effect_arguments, application_bindings, operation_bindings, method_bindings,
        wrapper_bindings, guard_bindings, guard_call_bindings,
    }
    schemes::FullWrapperField { name, boundary, effects }
    schemes::FullWrapperKeyValidation { boundary }
    schemes::FullWrapperHandler { error, handler }
    schemes::FullWrapperCapture { contributions, expected, reserved }
    schemes::FullWrapperCompletion { contributions }
    schemes::FullSchemeMethod { kind, receiver, argument_slots, arguments, result }
    schemes::FullSchemeApplicationCall { instruction, application }
    schemes::FullTypeArgument { binder, ty }
    schemes::FullRowArgument { binder, fields, tail }
    schemes::FullRowEvidenceField { name, ty }
    schemes::FullSchemeBodyFact { instruction, function, value }
    scheme_values::FullSchemeCallableValue { canonical, targets }
    scheme_values::FullSchemeCallableTarget { function, types, rows, effects }
    scheme_values::FullSchemeCallableCall { instruction, relationship }
    value_materialization::FullValueMaterialization { instruction, source, destination, root }
    value_materialization::FullMaterializationNode { kind, reserved, children, leaf }
    value_materialization::FullMaterializationEdge { name, node }
    value_materialization::FullMaterializationLeaf { relationship, instance }
    guard_schemes::FullGuardScope {
        id, parent, binding_ordinal, binding_starts, source, view, source_instruction, comparison_instruction, reads,
        type_parameters, row_parameters, effect_parameters, effect_predicates, applications, operations, methods, wrappers,
        guard_calls, effects, output,
    }
    guard_schemes::FullGuardOutput { outward, present, absent, instruction, nonnull_when }
    guard_schemes::FullGuardEffects { outward, local }
    guard_schemes::FullGuardCall { instruction, function, leaf, role, target }
    guard_schemes::FullGuardRead { source, view, instruction }
    crate::sema::wire_enums::WireEnumMapping { type_name, variants }
    LoweredTagValue { type_name, name, fields, wire }
    DurationValue { millis }
}

impl ImageCodec for crate::map_key::MapKey {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        use crate::map_key::MapKey;
        match self {
            MapKey::Str(text) => { output.u8(0); text.put(output) }
            MapKey::Int(value) => { output.u8(1); value.put(output) }
            MapKey::Bool(value) => { output.u8(2); value.put(output) }
            MapKey::Bytes(bytes) => { output.u8(3); bytes.put(output) }
            MapKey::Path(bytes) => { output.u8(4); bytes.put(output) }
            MapKey::Duration(millis) => { output.u8(5); millis.put(output) }
        }
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        use crate::map_key::MapKey;
        Ok(match input.u8()? {
            0 => MapKey::Str(ImageCodec::take(input)?),
            1 => MapKey::Int(ImageCodec::take(input)?),
            2 => MapKey::Bool(ImageCodec::take(input)?),
            3 => MapKey::Bytes(ImageCodec::take(input)?),
            4 => MapKey::Path(Arc::from(PathValue::take(input)?.bytes)),
            5 => MapKey::Duration(ImageCodec::take(input)?),
            _ => return malformed("map key tag is invalid"),
        })
    }
}

impl ImageCodec for PathValue {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.bytes.put(output)
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        PathValue::new(Vec::<u8>::take(input)?).or_else(|error| malformed(error.message.clone()))
    }
}

image_enums! {
    crate::sema::types::ModuleExportType { Value { ty, optional } = 0, Callable { kind, sig, optional } = 1, GenericCallable { kind, optional } = 2 }
    crate::sema::validated::Validation { NonEmpty = 0, RelPath = 1, Nominal(name) = 2, Range(range) = 3 }
    crate::sema::schemes::RegisteredArgumentCheck { Unsigned(ty) = 0, UIntMapKey = 1 }
    schemes::FullOperationBinding { Selected(signature) = 0, Forwarded(ordinal) = 1 }
    schemes::FullMethodBinding { Selected(id) = 0, SelectedFunction(id) = 1, Forwarded(ordinal) = 2 }
    schemes::FullWrapperBinding { Selected(selection) = 0, Forwarded(ordinal) = 1 }
    crate::sema::sealed_operation::SealedOperationSignature {
        TypePredicate(domain) = 0, Binary(signature) = 1, Field = 2, IndexList = 3, IndexMap = 4,
        IndexRecord = 5, IndexModule = 6, StoreValue = 7, SliceList = 8, SliceStr = 9,
        SliceBytes = 10, RecordOverride = 11, TargetVariant = 12, Equality = 13,
        Membership(domain) = 14, MapKey = 15,
    }
    FullCallableContract { Ground(signature) = 0, Scheme(scheme) = 1 }
    FullCheckedExprPurpose { CheckedContract { function_ref } = 0, ProducerContext(owner) = 1, CapturedErrorContract(owner) = 2 }
    ExecutableOwner { Function(function) = 0, Driver(step) = 1 }
    schemes::FullEffectPredicate { Equal(left, right) = 0, Included(left, right) = 1, Covered(left, right) = 2, Excluded(left, mask) = 3 }
    schemes::FullSchemeApplication { Invocation(invocation) = 0, KnownArguments { parameters, arguments } = 1 }
    schemes::FullApplicationArgumentKind { Positional = 0, Named(name) = 1, Splice = 2 }
    schemes::FullApplicationBinding { Selected { argument_slots, omitted_slots } = 0, Forwarded(slot) = 1 }
    schemes::FullWrapper {
        Field { source, result, detail } = 0,
        Fallback { source, result, backup } = 1,
        Handler { source, result, detail } = 2,
        Capture { result, detail } = 3,
        KeyValidation { operation, detail } = 4,
        ProcCompletion { returned, group, detail } = 5,
        Propagation { source, returned } = 6,
    }
    schemes::FullWrapperBoundary {
        Captured = 0, Return(ty) = 1, ErrorReturn(ty) = 2, ProcCompletion { returned, group } = 3, Producer = 4, TopLevel = 5,
    }
    schemes::FullWrapperContribution {
        Explicit(ty) = 0, Source(ty) = 1, KeyValidation(index) = 2, KeyValidationBoundary(index) = 3, PropagatedError(ty) = 4,
        ReturnedResult(ty) = 5, FieldSource(ty) = 6, ApplicationSource(ty) = 7,
    }
    schemes::FullSealedOperation {
        TargetVariant { subject, result, name, families } = 0,
        TypePredicate { domain, subject } = 1,
        Field { receiver, name, result } = 2,
        Binary { left, right, result, operator } = 3,
        Index { receiver, key, result, syntax, constant_key } = 4,
        IndexStore { receiver, key, result } = 5,
        StoreValue { storage, replacement } = 6,
        Slice { receiver, result, bounds } = 7,
        RecordOverride { receiver, result, overrides } = 8,
        Equality { left, right } = 9,
        Membership { needle, container } = 10,
        MapKey { receiver, key } = 11,
    }
    schemes::FullSchemeBodyFactValue {
        Operation(index) = 0, Method(index) = 1, Wrapper(index) = 2, CompletionLiftedValue(index) = 3,
        CompletionReturnedResult(index) = 4, CompletionAuthoredOk(index) = 5, CompletionAuthoredErr(index) = 6,
        Expression(ty) = 7, Tail(ty) = 8, LocalImmutable(ty) = 9, LocalMutable(ty) = 10, Assignment(ty) = 11,
        EmptyList = 12, EmptyMap = 13, RecordProducer = 14, NoCompletion = 15, GuardScope(index) = 16,
    }
    guard_schemes::FullGuardBinding { NonNull(instance) = 0, Optional(instance) = 1, Null = 2, Call(index) = 3, Recursive = 4 }
    guard_schemes::FullGuardCallTarget { Scope(index) = 0, Call(index) = 1 }
    crate::sema::sealed_operation::IndexSyntax { Ordinary = 0, NegativeLiteral(index) = 1 }
}

macro_rules! registered_id_codec {
    ($($ty:ty),* $(,)?) => {$(
        impl ImageCodec for $ty {
            fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
                self.raw().put(output)
            }

            fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
                Ok(Self::from_raw(u32::take(input)?))
            }
        }
    )*};
}

registered_id_codec! {
    xsh_registry::signature::RegisteredMethodId,
    xsh_registry::signature::RegisteredFunctionId,
}

#[test]
fn binding_images_round_trip_and_reject_invalid_tags() {
    fn check<T: ImageCodec + std::fmt::Debug + PartialEq>(value: T) {
        let mut output = ImageWriter::default();
        value.put(&mut output).unwrap();
        let mut input = ImageReader::new(&output.bytes);
        assert_eq!(T::take(&mut input).unwrap(), value);
        input.finish().unwrap();
        assert!(T::take(&mut ImageReader::new(&[255])).is_err());
    }

    use crate::sema::sealed_operation::{MembershipDomain, SealedOperationSignature};
    use crate::sema::wrapper_operation::WrapperSelection;
    check(schemes::FullOperationBinding::Selected(SealedOperationSignature::Membership(MembershipDomain::EnvPath)));
    check(schemes::FullOperationBinding::Forwarded(u32::MAX));
    check(schemes::FullMethodBinding::Selected(xsh_registry::signature::RegisteredMethodId::from_raw(37)));
    check(schemes::FullMethodBinding::SelectedFunction(xsh_registry::signature::RegisteredFunctionId::from_raw(42)));
    check(schemes::FullMethodBinding::Forwarded(u32::MAX));
    check(schemes::FullWrapperBinding::Selected(WrapperSelection::ProcCompletion));
    check(schemes::FullWrapperBinding::Forwarded(u32::MAX));
}

impl ImageCodec for FloatValue {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        output.u64(self.0.to_bits());
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(FloatValue(f64::from_bits(input.u64()?)))
    }
}

impl ImageCodec for RegexValue {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.pattern.put(output)
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let pattern = String::take(input)?;
        if let Some(regex) = input.regexes.get(&pattern) {
            return Ok(RegexValue { regex: regex.clone(), pattern });
        }
        let regex = Arc::new(regex_lite::Regex::new(&pattern).or_else(|error| malformed(format!("image regex does not compile: {error}")))?);
        input.regexes.insert(pattern.clone(), regex.clone());
        Ok(RegexValue { pattern, regex })
    }
}

fn put_dense_width(output: &mut ImageWriter) -> ImageResult<()> {
    output.u32(super::DENSE_LIST_WIDTH_BYTES);
    Ok(())
}

fn take_dense_width(input: &mut ImageReader<'_>) -> ImageResult<()> {
    let width = input.u32()?;
    if width != super::DENSE_LIST_WIDTH_BYTES {
        return malformed(format!("dense list width is {width} bytes where eight is required"));
    }
    Ok(())
}

fn put_dense_bool_width(output: &mut ImageWriter) -> ImageResult<()> {
    output.u32(super::DENSE_BOOL_WIDTH_BITS);
    Ok(())
}

fn take_dense_bool_width(input: &mut ImageReader<'_>) -> ImageResult<()> {
    let width = input.u32()?;
    if width != super::DENSE_BOOL_WIDTH_BITS {
        return malformed(format!("dense bool list width is {width} bits where one is required"));
    }
    Ok(())
}

impl ImageCodec for LoweredValue {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        match self {
            LoweredValue::Null => output.u8(0),
            LoweredValue::Bool(value) => {
                output.u8(1);
                value.put(output)?;
            }
            LoweredValue::Int(value) => {
                output.u8(2);
                value.put(output)?;
            }
            LoweredValue::Float(value) => {
                output.u8(3);
                value.put(output)?;
            }
            LoweredValue::Duration(value) => {
                output.u8(4);
                value.put(output)?;
            }
            LoweredValue::Str(value) => {
                output.u8(5);
                value.put(output)?;
            }
            LoweredValue::Bytes(value) => {
                output.u8(6);
                output.raw(value)?;
            }
            LoweredValue::Path(value) => {
                output.u8(7);
                value.put(output)?;
            }
            LoweredValue::Regex(value) => {
                output.u8(8);
                value.put(output)?;
            }
            LoweredValue::Set(values) => {
                output.u8(9);
                values.put(output)?;
            }
            LoweredValue::List(values) => {
                output.u8(10);
                values.put(output)?;
            }
            LoweredValue::SharedList(values) => {
                output.u8(11);
                values.put(output)?;
            }
            LoweredValue::Record(values) => {
                output.u8(12);
                values.put(output)?;
            }
            LoweredValue::Map(values) => {
                output.u8(13);
                values.put(output)?;
            }
            LoweredValue::Tag(value) => {
                output.u8(14);
                value.put(output)?;
            }
            LoweredValue::DenseList(crate::runtime::eval::DenseList::Ints(values)) => {
                output.u8(15);
                put_dense_width(output)?;
                values.put(output)?;
            }
            LoweredValue::DenseList(crate::runtime::eval::DenseList::OptInts(values)) => {
                output.u8(16);
                put_dense_width(output)?;
                values.values.put(output)?;
                values.present.put(output)?;
            }
            LoweredValue::DenseList(crate::runtime::eval::DenseList::Bools(values)) => {
                output.u8(17);
                put_dense_bool_width(output)?;
                ImageCodec::put(&values.len, output)?;
                values.bits.put(output)?;
            }
            _ => return unsupported("prepared constant holds a runtime value"),
        }
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        input.nested(|input| Ok(match input.u8()? {
            0 => LoweredValue::Null,
            1 => LoweredValue::Bool(ImageCodec::take(input)?),
            2 => LoweredValue::Int(ImageCodec::take(input)?),
            3 => LoweredValue::Float(ImageCodec::take(input)?),
            4 => LoweredValue::Duration(ImageCodec::take(input)?),
            5 => LoweredValue::Str(ImageCodec::take(input)?),
            6 => LoweredValue::Bytes(Arc::<[u8]>::take(input)?.into()),
            7 => LoweredValue::Path(ImageCodec::take(input)?),
            8 => LoweredValue::Regex(ImageCodec::take(input)?),
            9 => LoweredValue::Set(ImageCodec::take(input)?),
            10 => LoweredValue::List(ImageCodec::take(input)?),
            11 => LoweredValue::SharedList(ImageCodec::take(input)?),
            12 => LoweredValue::Record(ImageCodec::take(input)?),
            13 => LoweredValue::Map(ImageCodec::take(input)?),
            14 => LoweredValue::Tag(ImageCodec::take(input)?),
            15 => {
                take_dense_width(input)?;
                LoweredValue::DenseList(crate::runtime::eval::DenseList::Ints(Arc::new(ImageCodec::take(input)?)))
            }
            16 => {
                take_dense_width(input)?;
                let values: Vec<i64> = ImageCodec::take(input)?;
                let present: Vec<u64> = ImageCodec::take(input)?;
                if present.len() != values.len().div_ceil(64) {
                    return malformed(format!(
                        "dense optional list has {} presence words for {} elements",
                        present.len(),
                        values.len()
                    ));
                }
                LoweredValue::DenseList(crate::runtime::eval::DenseList::OptInts(Arc::new(
                    crate::runtime::eval::DenseOptInts { values, present },
                )))
            }
            17 => {
                take_dense_bool_width(input)?;
                let len: usize = ImageCodec::take(input)?;
                let bits: Vec<u64> = ImageCodec::take(input)?;
                if bits.len() != len.div_ceil(64) {
                    return malformed(format!(
                        "dense bool list has {} bitmap words for {len} elements",
                        bits.len()
                    ));
                }
                if len % 64 != 0 && bits.last().is_some_and(|word| word >> (len % 64) != 0) {
                    return malformed(format!("dense bool list has bits past {len} elements"));
                }
                LoweredValue::DenseList(crate::runtime::eval::DenseList::Bools(Arc::new(
                    crate::runtime::eval::DenseBools { len, bits },
                )))
            }
            _ => return malformed("prepared constant tag is invalid"),
        }))
    }
}

#[test]
fn dense_list_constants_round_trip_through_the_prepared_constant_codec() {
    use crate::runtime::eval::{DenseList, DenseOptInts};
    let ints = LoweredValue::DenseList(DenseList::Ints(Arc::new((0..20).map(i64::from).collect())));
    let opt = LoweredValue::DenseList(DenseList::OptInts(Arc::new(DenseOptInts {
        values: (0..20).map(i64::from).collect(),
        present: vec![0b10101],
    })));
    let bools = LoweredValue::DenseList(DenseList::Bools(Arc::new(crate::runtime::eval::DenseBools {
        len: 70,
        bits: vec![0b10101, 0b10],
    })));
    for (value, tag) in [(ints, 15u8), (opt, 16u8), (bools, 17u8)] {
        let mut output = ImageWriter::default();
        value.put(&mut output).unwrap();
        assert_eq!(output.bytes[0], tag);
        let mut input = ImageReader::new(&output.bytes);
        let decoded = LoweredValue::take(&mut input).unwrap();
        input.finish().unwrap();
        assert!(crate::runtime::eval::lowered_values_semantically_equal(&decoded, &value));
    }
}

#[test]
fn dense_list_constants_refuse_a_foreign_width_or_short_presence_words() {
    let mut wrong_width = ImageWriter::default();
    wrong_width.u8(15);
    wrong_width.u32(4);
    vec![7i64].put(&mut wrong_width).unwrap();
    let error = LoweredValue::take(&mut ImageReader::new(&wrong_width.bytes)).unwrap_err();
    assert!(format!("{error:?}").contains("dense list width"), "{error:?}");

    let mut short = ImageWriter::default();
    short.u8(16);
    short.u32(8);
    vec![0i64; 65].put(&mut short).unwrap();
    vec![0u64; 1].put(&mut short).unwrap();
    let error = LoweredValue::take(&mut ImageReader::new(&short.bytes)).unwrap_err();
    assert!(format!("{error:?}").contains("presence words"), "{error:?}");

    let mut valid = ImageWriter::default();
    valid.u8(16);
    valid.u32(8);
    vec![0i64; 65].put(&mut valid).unwrap();
    vec![0u64; 2].put(&mut valid).unwrap();
    let mut input = ImageReader::new(&valid.bytes);
    let decoded = LoweredValue::take(&mut input).unwrap();
    input.finish().unwrap();
    assert!(matches!(decoded, LoweredValue::DenseList(crate::runtime::eval::DenseList::OptInts(_))));

    let mut wrong_bool_width = ImageWriter::default();
    wrong_bool_width.u8(17);
    wrong_bool_width.u32(8);
    ImageCodec::put(&0usize, &mut wrong_bool_width).unwrap();
    Vec::<u64>::new().put(&mut wrong_bool_width).unwrap();
    let error = LoweredValue::take(&mut ImageReader::new(&wrong_bool_width.bytes)).unwrap_err();
    assert!(format!("{error:?}").contains("dense bool list width"), "{error:?}");

    let mut short_bool = ImageWriter::default();
    short_bool.u8(17);
    short_bool.u32(super::DENSE_BOOL_WIDTH_BITS);
    ImageCodec::put(&65usize, &mut short_bool).unwrap();
    vec![0u64; 1].put(&mut short_bool).unwrap();
    let error = LoweredValue::take(&mut ImageReader::new(&short_bool.bytes)).unwrap_err();
    assert!(format!("{error:?}").contains("bitmap words"), "{error:?}");

    let mut padding = ImageWriter::default();
    padding.u8(17);
    padding.u32(super::DENSE_BOOL_WIDTH_BITS);
    ImageCodec::put(&5usize, &mut padding).unwrap();
    vec![1u64 << 5].put(&mut padding).unwrap();
    let error = LoweredValue::take(&mut ImageReader::new(&padding.bytes)).unwrap_err();
    assert!(format!("{error:?}").contains("bits past"), "{error:?}");

    let mut valid_bool = ImageWriter::default();
    valid_bool.u8(17);
    valid_bool.u32(super::DENSE_BOOL_WIDTH_BITS);
    ImageCodec::put(&65usize, &mut valid_bool).unwrap();
    vec![0b10101u64, 1].put(&mut valid_bool).unwrap();
    let mut input = ImageReader::new(&valid_bool.bytes);
    let decoded = LoweredValue::take(&mut input).unwrap();
    input.finish().unwrap();
    assert!(matches!(decoded, LoweredValue::DenseList(crate::runtime::eval::DenseList::Bools(values)) if values.len() == 65));
}

impl ImageCodec for PreparedConstantOrigin<TypeId> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        match self {
            Self::Record { constructor, fields } => {
                output.u8(0);
                constructor.put(output)?;
                fields.put(output)
            }
            Self::List(children) => {
                output.u8(1);
                children.put(output)
            }
            Self::Map(children) => {
                output.u8(2);
                children.put(output)
            }
            Self::Tag(children) => {
                output.u8(3);
                children.put(output)
            }
        }
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        input.nested(|input| match input.u8()? {
            0 => Ok(Self::Record { constructor: ImageCodec::take(input)?, fields: ImageCodec::take(input)? }),
            1 => Ok(Self::List(ImageCodec::take(input)?)),
            2 => Ok(Self::Map(ImageCodec::take(input)?)),
            3 => Ok(Self::Tag(ImageCodec::take(input)?)),
            _ => malformed("prepared constant origin tag is invalid"),
        })
    }
}

impl ImageCodec for PreparedConstantValue<TypeId> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.0.put(output)?;
        self.1.put(output)
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(PreparedConstantValue(ImageCodec::take(input)?, ImageCodec::take(input)?))
    }
}

pub(super) fn put_runtime_value(value: &crate::runtime::value::Value, output: &mut ImageWriter) -> ImageResult<()> {
    crate::runtime::eval::lowered_ops::lowered_value_from_runtime_any(value)
        .map_or_else(|| unsupported(format!("runtime value {} has no lowered image", value.type_name())), Ok)?
        .put(output)
}

pub(super) fn take_runtime_value(input: &mut ImageReader<'_>) -> ImageResult<crate::runtime::value::Value> {
    Ok(LoweredValue::take(input)?.into_value())
}

fn put_cli_value(value: &crate::runtime::value::Value, output: &mut ImageWriter) -> ImageResult<()> {
    use crate::runtime::value::Value;
    match value {
        Value::Record(record) => {
            output.u8(0);
            let mut fields = record.iter().collect::<Vec<_>>();
            fields.sort_unstable_by_key(|(name, _)| *name);
            output.len(fields.len())?;
            for (name, value) in fields {
                output.raw(name.as_bytes())?;
                put_cli_value(value, output)?;
            }
            Ok(())
        }
        Value::List(items) => {
            output.u8(1);
            output.len(items.len())?;
            items.iter().try_for_each(|item| put_cli_value(item, output))
        }
        value => {
            output.u8(2);
            put_runtime_value(value, output)
        }
    }
}

fn take_cli_value(input: &mut ImageReader<'_>) -> ImageResult<crate::runtime::value::Value> {
    use crate::runtime::value::{RecordMap, Value};
    input.nested(|input| match input.u8()? {
        0 => {
            let mut record = RecordMap::new();
            for _ in 0..input.len()? {
                let name = std::str::from_utf8(input.raw()?).or_else(|_| malformed("CLI plan field name is not UTF-8"))?;
                let name = Arc::<str>::from(name);
                if record.insert(name, take_cli_value(input)?).is_some() {
                    return malformed("CLI plan schema repeats a field");
                }
            }
            Ok(Value::Record(record))
        }
        1 => {
            let mut items = Vec::new();
            for _ in 0..input.len()? {
                items.push(take_cli_value(input)?);
            }
            Ok(Value::List(items))
        }
        2 => take_runtime_value(input),
        _ => malformed("CLI plan value tag is invalid"),
    })
}

fn put_cli_schema(schema: &crate::runtime::value::RecordMap, output: &mut ImageWriter) -> ImageResult<()> {
    put_cli_value(&crate::runtime::value::Value::Record(schema.clone()), output)
}

fn take_cli_schema(input: &mut ImageReader<'_>) -> ImageResult<crate::runtime::value::RecordMap> {
    match take_cli_value(input)? {
        crate::runtime::value::Value::Record(schema) => Ok(schema),
        _ => malformed("CLI plan schema is not a record"),
    }
}

impl ImageCodec for crate::modules::cli::CliDescriptorPlan {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        use crate::modules::cli::{CliPlanSource, ParsePolicy};
        match self.source() {
            CliPlanSource::Options { schema, policy } => {
                output.u8(0);
                (*policy == ParsePolicy::Applet).put(output)?;
                put_cli_schema(schema, output)
            }
            CliPlanSource::Commands { schema, fallback } => {
                output.u8(1);
                put_cli_schema(schema, output)?;
                fallback.is_some().put(output)?;
                fallback.as_ref().map_or(Ok(()), |fallback| put_cli_schema(fallback, output))
            }
        }
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        use crate::modules::cli::{CliPlanSource, ParsePolicy};
        let source = match input.u8()? {
            0 => {
                let policy = if bool::take(input)? { ParsePolicy::Applet } else { ParsePolicy::Strict };
                CliPlanSource::Options { schema: take_cli_schema(input)?, policy }
            }
            1 => {
                let schema = take_cli_schema(input)?;
                let fallback = if bool::take(input)? { Some(take_cli_schema(input)?) } else { None };
                CliPlanSource::Commands { schema, fallback }
            }
            _ => return malformed("CLI plan tag is invalid"),
        };
        crate::modules::cli::CliDescriptorPlan::from_source(source, crate::runtime::eval::zero_span())
            .or_else(|error| malformed(format!("CLI plan does not normalize: {}", error.message)))
    }
}

impl ImageCodec for crate::runtime::eval::ModuleCallPlan {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        match self {
            Self::SignatureCli(plan) => { 0u8.put(output)?; plan.put(output) }
        }
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        match u8::take(input)? {
            0 => Ok(Self::SignatureCli(ImageCodec::take(input)?)),
            _ => malformed("module call plan tag is invalid"),
        }
    }
}

impl ImageCodec for crate::modules::cli::SignatureDefault {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        match self {
            Self::Value(value) => { 0u8.put(output)?; put_runtime_value(value, output) }
            Self::Computed(text) => { 1u8.put(output)?; text.put(output) }
        }
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        match u8::take(input)? {
            0 => Ok(Self::Value(take_runtime_value(input)?)),
            1 => Ok(Self::Computed(ImageCodec::take(input)?)),
            _ => malformed("signature default tag is invalid"),
        }
    }
}

image_structs! {
    crate::sema::cli_entry::CliParameterMetadata { form, min }
    crate::modules::cli::SignatureParameter { name, type_name, default, rest, metadata }
    crate::modules::cli::SignatureCommand { path, summary, parser }
    crate::modules::cli::PreparedSignatureCommands { commands, description, span }
}

impl ImageCodec for crate::modules::cli::PreparedSignatureCli {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        let (parameters, description) = self.image_inputs();
        parameters.to_vec().put(output)?;
        description.to_owned().put(output)?;
        self.name.put(output)?;
        self.help.put(output)?;
        self.span.put(output)
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let parameters = ImageCodec::take(input)?;
        let description = ImageCodec::take(input)?;
        let metadata = crate::sema::cli_entry::CliEntryMetadata { name: ImageCodec::take(input)?, help: ImageCodec::take(input)? };
        let span = ImageCodec::take(input)?;
        Self::prepare(parameters, description, &metadata, span).or_else(|error| malformed(format!("signature CLI image does not prepare: {}", error.message)))
    }
}

pub(super) fn registered_signatures() -> &'static [&'static crate::modules::ModuleFnSig] {
    static SIGNATURES: std::sync::OnceLock<Vec<&'static crate::modules::ModuleFnSig>> = std::sync::OnceLock::new();
    SIGNATURES.get_or_init(|| {
        let spec = crate::modules::api_spec();
        let mut signatures: Vec<&'static crate::modules::ModuleFnSig> = spec.module_entries()
            .flat_map(|(_, module)| module.functions.iter()).flat_map(|function| function.overloads.iter())
            .chain(spec.method_entries().flat_map(|(_, methods)| methods.iter())
                .flat_map(|method| method.overloads.iter().map(|overload| &overload.sig)))
            .collect();
        let mut operations = registered_runtime_ops().iter().collect::<Vec<_>>();
        operations.sort_unstable_by_key(|(raw, _)| **raw);
        for (_, &op) in operations {
            for signature in crate::modules::signature::native_static_operation_signatures(op) {
                if !signatures.iter().any(|existing| std::ptr::eq(*existing, signature)) {
                    signatures.push(signature);
                }
            }
        }
        signatures
    })
}

impl ImageCodec for crate::sema::schemes::RegisteredCallPlan {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        let Some(index) = registered_signatures().iter().position(|signature| std::ptr::eq(*signature, self.signature)) else {
            return unsupported("call plan signature is not registered");
        };
        let Ok(index) = u32::try_from(index) else { return unsupported("registered signature index exceeds u32") };
        self.receiver.put(output)?;
        self.name.put(output)?;
        index.put(output)?;
        self.argument_slots.put(output)?;
        self.argument_checks.put(output)
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let receiver = ImageCodec::take(input)?;
        let name = ImageCodec::take(input)?;
        let index = u32::take(input)? as usize;
        let Some(&signature) = registered_signatures().get(index) else { return malformed("registered signature index is invalid") };
        Ok(Self { receiver, name, signature, argument_slots: ImageCodec::take(input)?, argument_checks: ImageCodec::take(input)? })
    }
}

#[test]
fn registered_call_plan_image_preserves_signature_identity() {
    use crate::sema::schemes::{RegisteredArgumentCheck, RegisteredCallPlan};
    use crate::sema::types::Type;
    let spec = crate::modules::api_spec();
    let function = &spec.module_overloads("json", "decode").unwrap()[0];
    let method = &spec.method_overloads(crate::modules::MethodReceiver::List, "push").unwrap()[0].sig;
    for (receiver, name, signature) in [
        (None, "decode", function),
        (Some(crate::modules::MethodReceiver::List), "push", method),
    ] {
        let plan = RegisteredCallPlan {
            receiver,
            name: Arc::from(name),
            signature,
            argument_slots: Arc::from([0usize]),
            argument_checks: Arc::from([Some(RegisteredArgumentCheck::Unsigned(Type::UInt)), Some(RegisteredArgumentCheck::UIntMapKey)]),
        };
        let mut output = ImageWriter::default();
        plan.put(&mut output).unwrap();
        let mut input = ImageReader::new(&output.bytes);
        let decoded = RegisteredCallPlan::take(&mut input).unwrap();
        input.finish().unwrap();
        assert_eq!(decoded, plan);
        let mut reencoded = ImageWriter::default();
        decoded.put(&mut reencoded).unwrap();
        assert_eq!(reencoded.bytes, output.bytes);
        assert!(RegisteredCallPlan::take(&mut ImageReader::new(&output.bytes[..output.bytes.len() - 1])).is_err());
    }
}

macro_rules! image_identity {
    ($ty:ty, $field:ident) => {
        impl ImageCodec for $ty {
            fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
                let next = output.$field.len() as u64 + 1;
                let canonical = *output.$field.entry(self.image_raw()).or_insert(next);
                canonical.put(output)
            }
            fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
                let canonical = u64::take(input)?;
                if canonical == 0 || (!input.$field.contains_key(&canonical) && canonical != input.$field.len() as u64 + 1) {
                    return malformed("identity is not canonical");
                }
                Ok(*input.$field.entry(canonical).or_insert_with(Self::fresh_image_id))
            }
        }
    };
}

image_identity!(crate::sema::constraints::TypeVariableId, type_ids);
image_identity!(crate::sema::constraints::EffectVariableId, effect_ids);

pub(super) fn put_owner(owner: u64, output: &mut ImageWriter) -> ImageResult<()> {
    let next = output.owners.len() as u64 + 1;
    let canonical = *output.owners.entry(owner).or_insert(next);
    canonical.put(output)
}

pub(super) fn take_owner(input: &mut ImageReader<'_>) -> ImageResult<crate::sema::scheme_callable::SchemeCallableOwner> {
    let canonical = u64::take(input)?;
    if canonical == 0 || (!input.owners.contains_key(&canonical) && canonical != input.owners.len() as u64 + 1) {
        return malformed("scheme callable owner is not canonical");
    }
    Ok(*input.owners.entry(canonical).or_insert_with(crate::sema::scheme_callable::SchemeCallableOwner::fresh))
}

impl ImageCodec for crate::sema::types::SchemeCallableId {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        let (owner, index) = self.image_raw();
        put_owner(owner, output)?;
        index.put(output)
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let owner = take_owner(input)?;
        Ok(owner.id(u32::take(input)?))
    }
}

impl ImageCodec for crate::sema::validated::IntRange {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> { self.low().put(output)?; self.high().put(output) }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Self::new(i64::take(input)?, i64::take(input)?).map_or_else(|| malformed("integer range is empty"), Ok)
    }
}

impl ImageCodec for crate::sema::validated::ValidatedType {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> { self.validation().put(output)?; self.base().put(output) }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Self::new(ImageCodec::take(input)?, ImageCodec::take(input)?).map_err(ImageError::Malformed)
    }
}

impl ImageCodec for crate::sema::effects::CallableEffects {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        use crate::sema::effects::EffectContract;
        match self.contract() {
            EffectContract::Unknown => 0u8.put(output),
            EffectContract::Known(expression) => {
                1u8.put(output)?;
                expression.direct().bits().put(output)?;
                let mut variables = Vec::new();
                for (id, mask) in expression.variables() {
                    let next = output.effect_ids.len() as u64 + 1;
                    let canonical = *output.effect_ids.entry(id.image_raw()).or_insert(next);
                    variables.push((canonical, mask.bits()));
                }
                variables.sort_unstable_by_key(|entry| entry.0);
                variables.put(output)
            }
        }
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        use crate::sema::effects::{EffectContract, EffectExpr, EffectSet};
        match u8::take(input)? {
            0 => Ok(Self::unknown()),
            1 => {
                let direct = EffectSet::from_bits(u8::take(input)?).ok_or_else(|| ImageError::Malformed("invalid effect bits".into()))?;
                let variables = BTreeMap::<crate::sema::constraints::EffectVariableId, u8>::take(input)?;
                let mut expression = EffectExpr::finite(direct);
                for (variable, bits) in variables {
                    let mask = EffectSet::from_bits(bits).filter(|mask| !mask.is_empty()).ok_or_else(|| ImageError::Malformed("invalid effect mask".into()))?;
                    expression = expression.union(EffectExpr::variable(variable).masked(mask));
                }
                Ok(Self::from_contract(EffectContract::Known(expression)))
            }
            _ => malformed("callable effects tag is invalid"),
        }
    }
}

macro_rules! image_type {
    ($($variant:ident $(($($tuple:ident),*))? $({$($named:ident),*})? = $index:literal),* $(,)?) => {
        impl ImageCodec for crate::sema::types::Type {
            fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
                use crate::sema::types::Type as T;
                match self {
                    $(T::$variant $(($($tuple),*))? $({$($named),*})? => {
                        output.u8($index);
                        $($(ImageCodec::put($tuple, output)?;)*)?
                        $($(ImageCodec::put($named, output)?;)*)?
                    })*
                }
                Ok(())
            }
            fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
                use crate::sema::types::Type as T;
                input.nested(|input| match input.u8()? {
                    $($index => Ok(T::$variant $(($(image_field!($tuple, input)),*))? $({$($named: ImageCodec::take(input)?),*})?),)*
                    _ => malformed("semantic type tag is invalid"),
                })
            }
        }
    };
}

image_type! {
    BuiltinParameter(parameter) = 0, Inference(variable) = 1, Any = 2, Unknown = 3, Invalid = 4,
    Null = 5, Bool = 6, Int = 7, UInt = 8, Float = 9, Duration = 10, Str = 11, Bytes = 12,
    Digest = 13, Regex = 14, Path = 15, List(item) = 16, Map(key, value) = 17, Stream(item) = 18,
    Set(item) = 19, ErasedRecord = 20, Record(fields) = 21, Module(module) = 22, DynamicModule = 23,
    Result(value, error) = 24, Status = 25, EnvPathList = 26, Error = 27, ErrorFamily(name) = 28,
    ErrorVariant { family, variant } = 29, ErrorFacet(name) = 30, ProcessError = 31,
    Function(kind) = 32, Command = 33, ProcessHandle = 34, NetJob = 35, FsRoot = 36, FsLock = 37,
    SshSession = 38, Unit = 39, Tag(name) = 40, Optional(item) = 41, Union(members) = 42,
    Callable(callable) = 43, SchemeCallable(id) = 44, Validated(validated) = 45, SqliteDb = 46,
    TcpListener = 47, TcpConnection = 48,
    UdpSocket = 49, FsTree = 50, HttpStream = 51, Http2Connection = 52, FsFile = 53, SharedMap = 54,
}

#[test]
fn semantic_type_images_preserve_recovery_and_foreign_identities() {
    use crate::sema::types::{CallableKind, CallableParamType, CallableType, ModuleExportType, ModuleType, Type, TypedCallable};
    use crate::sema::effects::{CallableEffects, EffectContract, EffectExpr, EffectSet};
    let symbols = SymbolOwner::new();
    symbols.with_current(|| {
        let name = Name::intern("image_recovery");
        let variable = crate::sema::constraints::TypeVariableId::from_image_raw(412);
        let effect = crate::sema::constraints::EffectVariableId::from_image_raw(501);
        let identity = crate::sema::types::SchemeCallableId::from_image_raw(619, 3).unwrap();
        let effects = CallableEffects::from_contract(EffectContract::Known(
            EffectExpr::variable(effect).masked(EffectSet::singleton(Effect::Net))));
        let callable = Type::Callable(Composite::new(TypedCallable { kind: CallableKind::Proc, sig: CallableType {
            params: vec![CallableParamType { name, ty: Type::Inference(variable), defaulted: true, rest: false }],
            return_ty: Box::new(Type::SchemeCallable(identity)), effects,
        } }));
        let module = Type::Module(Composite::new(ModuleType::exact(BTreeMap::from([
            (name, ModuleExportType::Value { ty: callable, optional: false }),
        ]))));
        let cases = [Type::Unknown, Type::Invalid, Type::BuiltinParameter(xsh_registry::types::BuiltinTypeParameter::Value),
            Type::Inference(variable), Type::SchemeCallable(identity), Type::List(Box::new(module))];
        for ty in cases {
            let mut output = ImageWriter::default();
            ty.put(&mut output).unwrap();
            let mut input = ImageReader::new(&output.bytes);
            let restored = Type::take(&mut input).unwrap();
            input.finish().unwrap();
            if !matches!(ty, Type::Inference(_) | Type::SchemeCallable(_) | Type::List(_)) { assert_eq!(restored, ty); }
            let mut reencoded = ImageWriter::default();
            restored.put(&mut reencoded).unwrap();
            assert_eq!(reencoded.bytes, output.bytes);
            assert!(Type::take(&mut ImageReader::new(&output.bytes[..output.bytes.len() - 1])).is_err());
        }
        assert!(Type::take(&mut ImageReader::new(&[44, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])).is_err());
        assert!(Type::take(&mut ImageReader::new(&[16; 65])).is_err());
    });
}

#[test]
fn decoded_semantic_identities_do_not_alias_allocated_ids() {
    use crate::sema::constraints::{EffectVariableId, TypeVariableId};
    use crate::sema::scheme_callable::SchemeCallableOwner;
    let original = (TypeVariableId::fresh_image_id(), EffectVariableId::fresh_image_id(), SchemeCallableOwner::fresh().id(3));
    let mut output = ImageWriter::default();
    let original_pair = (original.0, (original.1, original.2));
    (original_pair, original_pair).put(&mut output).unwrap();
    let allocated = (TypeVariableId::fresh_image_id(), EffectVariableId::fresh_image_id(), SchemeCallableOwner::fresh().id(3));
    let mut input = ImageReader::new(&output.bytes);
    type Ids = (TypeVariableId, (EffectVariableId, crate::sema::types::SchemeCallableId));
    let (first, second): (Ids, Ids) = ImageCodec::take(&mut input).unwrap();
    assert_eq!(first, second);
    let decoded = (first.0, (first.1).0, (first.1).1);
    input.finish().unwrap();
    assert_ne!(decoded.0, original.0);
    assert_ne!(decoded.0, allocated.0);
    assert_ne!(decoded.1, original.1);
    assert_ne!(decoded.1, allocated.1);
    assert_ne!(decoded.2, original.2);
    assert_ne!(decoded.2, allocated.2);
    let mut reencoded = ImageWriter::default();
    (first, second).put(&mut reencoded).unwrap();
    assert_eq!(reencoded.bytes, output.bytes);
    assert!(TypeVariableId::take(&mut ImageReader::new(&2u64.to_le_bytes())).is_err());
}

#[test]
fn zeroed_bytes_keep_the_arc_slice_image_format() {
    let span = Span::new(SourceId::new(0), 0, 1);
    let bytes = crate::modules::bytes::zero_arc(3, span).unwrap();
    let mut original = ImageWriter::default();
    original.u8(6);
    Arc::<[u8]>::from([0, 0, 0]).put(&mut original).unwrap();
    let mut encoded = ImageWriter::default();
    LoweredValue::Bytes(bytes.clone()).put(&mut encoded).unwrap();
    assert_eq!(encoded.bytes, original.bytes);
    let mut input = ImageReader::new(&original.bytes);
    let LoweredValue::Bytes(decoded) = LoweredValue::take(&mut input).unwrap() else {
        panic!("expected bytes");
    };
    input.finish().unwrap();
    assert_eq!(decoded, bytes);
}

#[test]
fn effect_images_order_previously_seen_identities_canonically() {
    use crate::sema::constraints::EffectVariableId;
    use crate::sema::effects::{CallableEffects, EffectContract, EffectExpr};
    let earlier = EffectVariableId::fresh_image_id();
    let later = EffectVariableId::fresh_image_id();
    let effects = CallableEffects::from_contract(EffectContract::Known(EffectExpr::variable(earlier).union(EffectExpr::variable(later))));
    let original = (later, effects);
    let mut output = ImageWriter::default();
    original.put(&mut output).unwrap();
    let mut input = ImageReader::new(&output.bytes);
    let decoded: (EffectVariableId, CallableEffects) = ImageCodec::take(&mut input).unwrap();
    input.finish().unwrap();
    let mut reencoded = ImageWriter::default();
    decoded.put(&mut reencoded).unwrap();
    assert_eq!(reencoded.bytes, output.bytes);
}

#[test]
fn semantic_pool_image_preserves_scheme_callable_owner() {
    use crate::runtime::eval::indexed::semantic::{SemanticPoolBuilder, SemanticPools};
    use crate::sema::types::Type;
    let symbols = SymbolOwner::new();
    let mut pools = SemanticPools::default();
    let identity = pools.register_scheme_callable().unwrap();
    let id = SemanticPoolBuilder::default().intern_type(&mut pools, &Type::SchemeCallable(identity)).unwrap();
    let mut output = ImageWriter::default();
    put_semantic(&pools.export_raw(&symbols), &mut output).unwrap();
    let mut input = ImageReader::new(&output.bytes);
    let raw = take_semantic(&mut input, symbols).unwrap();
    input.finish().unwrap();
    let (decoded, symbols) = SemanticPools::from_raw(raw);
    decoded.verify().unwrap();
    let Type::SchemeCallable(restored) = decoded.to_type(id).unwrap() else { panic!("expected scheme callable") };
    assert_ne!(restored, identity);
    assert!(decoded.scheme_callable_index(identity).is_err());
    assert_eq!(decoded.scheme_callable_index(restored).unwrap(), 0);
    let mut reencoded = ImageWriter::default();
    put_semantic(&decoded.export_raw(&symbols), &mut reencoded).unwrap();
    assert_eq!(reencoded.bytes, output.bytes);
}

/// Writes an unsigned LEB128 word.
fn put_uleb(output: &mut ImageWriter, mut value: u64) {
    while value >= 0x80 {
        output.u8((value as u8) | 0x80);
        value >>= 7;
    }
    output.u8(value as u8);
}

fn take_uleb(input: &mut ImageReader<'_>) -> ImageResult<u64> {
    let mut value = 0u64;
    let mut shift = 0u32;
    loop {
        let byte = input.u8()?;
        let part = u64::from(byte & 0x7f);
        if shift >= 64 || (shift > 0 && part.leading_zeros() < shift) {
            return malformed("a variable word overflows");
        }
        value |= part << shift;
        if byte & 0x80 == 0 { return Ok(value); }
        shift += 7;
    }
}

fn put_u32_word(output: &mut ImageWriter, value: u32) {
    put_uleb(output, u64::from(value));
}

fn take_u32_word(input: &mut ImageReader<'_>) -> ImageResult<u32> {
    u32::try_from(take_uleb(input)?).or_else(|_| malformed("a variable word exceeds u32"))
}

fn put_schema_range(output: &mut ImageWriter, range: IrRange) {
    put_u32_word(output, range.start);
    put_u32_word(output, range.len);
}

fn take_schema_range(input: &mut ImageReader<'_>) -> ImageResult<IrRange> {
    Ok(IrRange { start: take_u32_word(input)?, len: take_u32_word(input)? })
}

/// The schema definition index the image names, resolved against the module
/// closure when there is one.
fn schema_definition_index(input: &mut ImageReader<'_>, index: u32) -> ImageResult<u32> {
    if let Some(layout) = input.module_layout {
        return layout.definitions.get(index as usize).copied()
            .map(|definition| definition.index() as u32)
            .ok_or_else(|| ImageError::Malformed("schema outside the module closure".into()));
    }
    if index == u32::MAX { return malformed("schema definition index overflows"); }
    Ok(crate::syntax::arena::TypeDefId::from_index(index as usize).index() as u32)
}

fn put_schema_definition(output: &mut ImageWriter, definition: u32) -> ImageResult<()> {
    if definition == u32::MAX { return unsupported("schema definition index overflows"); }
    let id = crate::syntax::arena::TypeDefId::from_index(definition as usize);
    if let Some(extent) = &mut output.extent { extent.definitions.insert(id); }
    let index = match &output.module_layout {
        Some(layout) => layout.definitions.iter().position(|candidate| *candidate == id)
            .ok_or_else(|| ImageError::Unsupported("schema outside the module closure".into()))?,
        None => id.index(),
    };
    put_uleb(output, u64::try_from(index).map_err(|_| ImageError::Malformed("schema definition index overflows".into()))?);
    Ok(())
}

/// These verifier-only schema columns are compressed with variable words so a
/// hit copies a compact block and decodes it only if a schema read needs it.
impl ImageCodec for schemes::FullSchemeSchemaInstance {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        put_schema_definition(output, self.definition)?;
        put_schema_range(output, self.arguments);
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let index = take_u32_word(input)?;
        let definition = schema_definition_index(input, index)?;
        Ok(Self { definition, arguments: take_schema_range(input)? })
    }
}

impl ImageCodec for schemes::FullSchemeSchemaExpectation {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        let mut flags = 0u32;
        if self.constructor_instruction != IR_NONE { flags |= 1 << 0; }
        if self.ground_return_function.is_some() { flags |= 1 << 1; }
        if self.ground_parameter_function.is_some() { flags |= 1 << 2; }
        if self.ground_parameter_slot != IR_NONE { flags |= 1 << 3; }
        if self.scheme_owner != IR_NONE { flags |= 1 << 4; }
        if self.scheme_parameter != IR_NONE { flags |= 1 << 5; }
        if self.requirement_owner != IR_NONE { flags |= 1 << 6; }
        if self.constructor_template != IR_NONE { flags |= 1 << 7; }
        if !self.constructor_defaults.is_empty() { flags |= 1 << 8; }
        put_u32_word(output, flags);
        put_schema_range(output, self.instances);
        put_schema_range(output, self.children);
        if flags & (1 << 0) != 0 { put_u32_word(output, self.constructor_instruction); }
        if let Some(function) = self.ground_return_function { put_u32_word(output, function.raw()); }
        if let Some(function) = self.ground_parameter_function { put_u32_word(output, function.raw()); }
        if flags & (1 << 3) != 0 { put_u32_word(output, self.ground_parameter_slot); }
        if flags & (1 << 4) != 0 { put_u32_word(output, self.scheme_owner); }
        if flags & (1 << 5) != 0 { put_u32_word(output, self.scheme_parameter); }
        if flags & (1 << 6) != 0 { put_u32_word(output, self.requirement_owner); }
        if flags & (1 << 7) != 0 { put_u32_word(output, self.constructor_template); }
        if flags & (1 << 8) != 0 {
            put_uleb(output, self.constructor_defaults.len() as u64);
            for name in self.constructor_defaults.iter() { name.put(output)?; }
        }
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let flags = take_u32_word(input)?;
        if flags & !0x1ff != 0 { return malformed("scheme schema expectation flags are invalid"); }
        let instances = take_schema_range(input)?;
        let children = take_schema_range(input)?;
        let constructor_instruction = if flags & (1 << 0) != 0 { take_u32_word(input)? } else { IR_NONE };
        let option_function = |input: &mut ImageReader<'_>, present: bool| -> ImageResult<Option<IrFunctionId>> {
            if !present { return Ok(None); }
            let raw = take_u32_word(input)?;
            IrFunctionId::from_raw(raw).map(Some).ok_or_else(|| ImageError::Malformed("function id is invalid".into()))
        };
        let ground_return_function = option_function(input, flags & (1 << 1) != 0)?;
        let ground_parameter_function = option_function(input, flags & (1 << 2) != 0)?;
        let ground_parameter_slot = if flags & (1 << 3) != 0 { take_u32_word(input)? } else { IR_NONE };
        let scheme_owner = if flags & (1 << 4) != 0 { take_u32_word(input)? } else { IR_NONE };
        let scheme_parameter = if flags & (1 << 5) != 0 { take_u32_word(input)? } else { IR_NONE };
        let requirement_owner = if flags & (1 << 6) != 0 { take_u32_word(input)? } else { IR_NONE };
        let constructor_template = if flags & (1 << 7) != 0 { take_u32_word(input)? } else { IR_NONE };
        let constructor_defaults: Arc<[Name]> = if flags & (1 << 8) != 0 {
            let len = usize::try_from(take_uleb(input)?).or_else(|_| malformed("a schema default count exceeds usize"))?;
            if len > input.input.len() / 4 { return malformed("a schema default count exceeds the image"); }
            let mut names = Vec::with_capacity(len);
            for _ in 0..len { names.push(Name::take(input)?); }
            names.into()
        } else { Arc::default() };
        Ok(Self {
            instances, children, constructor_instruction, ground_return_function, ground_parameter_function,
            ground_parameter_slot, scheme_owner, scheme_parameter, requirement_owner, constructor_template, constructor_defaults,
        })
    }
}

impl ImageCodec for schemes::FullSchemeSchemaChild {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        let mut header = self.component as u8;
        if self.reserved != [0; 3] { header |= 0x80; }
        if self.name != IR_NONE { header |= 0x40; }
        output.u8(header);
        if self.reserved != [0; 3] { output.bytes.extend_from_slice(&self.reserved); }
        if self.name != IR_NONE { put_u32_word(output, self.name); }
        put_u32_word(output, self.expectation.raw());
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        use super::schema::FullSchemeSchemaComponentTag as Tag;
        let header = input.u8()?;
        let component = match header & 0x3f {
            0 => Tag::Field, 1 => Tag::Item, 2 => Tag::Value, 3 => Tag::Key, 4 => Tag::Optional,
            5 => Tag::Success, 6 => Tag::Error, 7 => Tag::CallableParameter, 8 => Tag::CallableReturn, 9 => Tag::UnionMember,
            _ => return malformed("scheme schema component tag is invalid"),
        };
        let reserved = if header & 0x80 != 0 { [input.u8()?, input.u8()?, input.u8()?] } else { [0; 3] };
        let name = if header & 0x40 != 0 { take_u32_word(input)? } else { IR_NONE };
        let expectation = schemes::FullSchemeSchemaExpectationId::from_raw(take_u32_word(input)?)
            .map_err(|error| ImageError::Malformed(error.message.clone()))?;
        Ok(Self { component, reserved, name, expectation })
    }
}

impl ImageCodec for schemes::FullSchemeSchemaDefinition {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        if self.definition == u32::MAX { return unsupported("schema definition index overflows"); }
        crate::syntax::arena::TypeDefId::from_index(self.definition as usize).put(output)?;
        self.parameters.put(output)?;
        self.result.put(output)?;
        self.context.put(output)?;
        self.defaults.put(output)?;
        Ok(())
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(Self {
            definition: crate::syntax::arena::TypeDefId::take(input)?.index() as u32,
            parameters: ImageCodec::take(input)?,
            result: ImageCodec::take(input)?,
            context: ImageCodec::take(input)?,
            defaults: ImageCodec::take(input)?,
        })
    }
}

impl ImageCodec for crate::syntax::arena::TypeDefId {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        if let Some(extent) = &mut output.extent { extent.definitions.insert(*self); }
        let index = match &output.module_layout {
            Some(layout) => layout.definitions.iter().position(|id| id == self)
                .ok_or_else(|| ImageError::Unsupported("schema outside the module closure".into()))?,
            None => self.index(),
        };
        u32::try_from(index).map_err(|_| ImageError::Malformed("schema definition index overflows".into()))?.put(output)
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let index = u32::take(input)?;
        if let Some(layout) = input.module_layout {
            return layout.definitions.get(index as usize).copied().map_or_else(|| malformed("schema outside the module closure"), Ok);
        }
        if index == u32::MAX { return malformed("schema definition index overflows"); }
        Ok(Self::from_index(index as usize))
    }
}

impl ImageCodec for crate::sema::constants::SchemaComponent {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        use crate::sema::constants::SchemaComponent as C;
        match self {
            C::Field(name) => { 0u8.put(output)?; name.put(output) }
            C::Item => 1u8.put(output),
            C::Value => 2u8.put(output),
            C::Key => 3u8.put(output),
            C::Optional => 4u8.put(output),
            C::Success => 5u8.put(output),
            C::Error => 6u8.put(output),
            C::CallableParameter(name) => { 7u8.put(output)?; name.put(output) }
            C::CallableReturn => 8u8.put(output),
            C::UnionMember(index) => { 9u8.put(output)?; index.put(output) }
        }
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        use crate::sema::constants::SchemaComponent as C;
        Ok(match input.u8()? {
            0 => C::Field(Name::take(input)?),
            1 => C::Item,
            2 => C::Value,
            3 => C::Key,
            4 => C::Optional,
            5 => C::Success,
            6 => C::Error,
            7 => C::CallableParameter(Name::take(input)?),
            8 => C::CallableReturn,
            9 => C::UnionMember(u32::take(input)?),
            _ => return malformed("schema component is invalid"),
        })
    }
}

impl<T: ImageCodec> ImageCodec for crate::sema::constants::SchemaInstance<T> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.definition.put(output)?;
        self.arguments.put(output)
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(Self { definition: ImageCodec::take(input)?, arguments: ImageCodec::take(input)? })
    }
}

impl<T: ImageCodec> ImageCodec for crate::sema::constants::SchemaExpectation<T> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.instances.put(output)?;
        self.children.put(output)
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        input.nested(|input| Ok(Self { instances: ImageCodec::take(input)?, children: ImageCodec::take(input)? }))
    }
}

impl ImageCodec for crate::sema::check::SchemaSemantics {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        use crate::sema::check::SchemaSemantics as S;
        match self {
            S::Structural(ty) => { 0u8.put(output)?; ty.put(output) }
            S::Retained => 1u8.put(output),
            S::Content(content) => { 2u8.put(output)?; content.ty.put(output)?; content.defaults.put(output)?; content.alias.put(output) }
        }
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        use crate::sema::check::SchemaSemantics as S;
        Ok(match input.u8()? {
            0 => S::Structural(ImageCodec::take(input)?),
            1 => S::Retained,
            2 => S::Content(std::sync::Arc::new(crate::sema::check::SchemaContent {
                ty: ImageCodec::take(input)?, defaults: ImageCodec::take(input)?, alias: ImageCodec::take(input)?,
            })),
            _ => return malformed("schema semantics are invalid"),
        })
    }
}

impl ImageCodec for crate::sema::check::SchemaIdentity {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.module.put(output)?;
        self.name.put(output)?;
        self.semantics.put(output)
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(Self { module: ImageCodec::take(input)?, name: ImageCodec::take(input)?, semantics: ImageCodec::take(input)? })
    }
}

impl ImageCodec for crate::runtime::eval::require::PreparedModuleSchema {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.ty.put(output)?;
        self.context.put(output)?;
        self.identities.put(output)
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(Self { ty: ImageCodec::take(input)?, context: ImageCodec::take(input)?, identities: ImageCodec::take(input)? })
    }
}

impl ImageCodec for crate::runtime::eval::require::PreparedSchema {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        use crate::runtime::eval::require::PreparedSchema as S;
        match self {
            S::UnknownFields(policy, schema) => { 0u8.put(output)?; policy.put(output)?; schema.put(output) }
            S::Validate(ty) => { 1u8.put(output)?; ty.put(output) }
            S::Record(fields) => { 2u8.put(output)?; fields.put(output) }
            S::List(schema) => { 3u8.put(output)?; schema.put(output) }
            S::Map(key, schema) => { 4u8.put(output)?; key.put(output)?; schema.put(output) }
            S::Optional(schema) => { 5u8.put(output)?; schema.put(output) }
            S::WireEnum(mapping) => { 6u8.put(output)?; mapping.put(output) }
            S::Union(ty, members) => { 7u8.put(output)?; ty.put(output)?; members.put(output) }
            S::Validated(ty, schema) => { 8u8.put(output)?; ty.put(output)?; schema.put(output) }
            S::Set(ty) => { 9u8.put(output)?; ty.put(output) }
            S::Module(schema) => { 10u8.put(output)?; schema.put(output) }
        }
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        use crate::runtime::eval::require::PreparedSchema as S;
        input.nested(|input| Ok(match input.u8()? {
            0 => S::UnknownFields(ImageCodec::take(input)?, ImageCodec::take(input)?),
            1 => S::Validate(ImageCodec::take(input)?),
            2 => S::Record(ImageCodec::take(input)?),
            3 => S::List(ImageCodec::take(input)?),
            4 => S::Map(ImageCodec::take(input)?, ImageCodec::take(input)?),
            5 => S::Optional(ImageCodec::take(input)?),
            6 => S::WireEnum(ImageCodec::take(input)?),
            7 => S::Union(ImageCodec::take(input)?, ImageCodec::take(input)?),
            8 => S::Validated(ImageCodec::take(input)?, ImageCodec::take(input)?),
            9 => S::Set(ImageCodec::take(input)?),
            10 => S::Module(ImageCodec::take(input)?),
            _ => return malformed("prepared schema tag is invalid"),
        }))
    }
}

#[test]
fn scheme_schema_owner_image_round_trip() {
    let minimal = schemes::FullSchemeSchemaExpectation {
        instances: IrRange::default(),
        children: IrRange::default(),
        constructor_instruction: IR_NONE,
        ground_return_function: None,
        ground_parameter_function: None,
        ground_parameter_slot: IR_NONE,
        scheme_owner: 7,
        scheme_parameter: 2,
        requirement_owner: IR_NONE,
        constructor_template: IR_NONE,
        constructor_defaults: Arc::from([]),
    };
    // The optional columns are written only when set, so each one is written
    // here to hold the codec's flag encoding to every field.
    let full = schemes::FullSchemeSchemaExpectation {
        instances: IrRange::new(3, 5),
        children: IrRange::new(1, 200_000),
        constructor_instruction: 70_000,
        ground_return_function: Some(IrFunctionId::from_raw(3).unwrap()),
        ground_parameter_function: Some(IrFunctionId::from_raw(4).unwrap()),
        ground_parameter_slot: 6,
        scheme_owner: 7,
        scheme_parameter: 2,
        requirement_owner: 9,
        constructor_template: 11,
        constructor_defaults: Arc::from([Name::STR]),
    };
    for schema in [minimal.clone(), full] {
        let mut output = ImageWriter::default();
        schema.put(&mut output).unwrap();
        let mut input = ImageReader::new(&output.bytes);
        let decoded = schemes::FullSchemeSchemaExpectation::take(&mut input).unwrap();
        input.finish().unwrap();
        assert_eq!(decoded, schema);
        let mut reencoded = ImageWriter::default();
        decoded.put(&mut reencoded).unwrap();
        assert_eq!(reencoded.bytes, output.bytes);
        // Every proper prefix of a valid encoding is malformed.
        for length in 0..output.bytes.len() {
            assert!(schemes::FullSchemeSchemaExpectation::take(&mut ImageReader::new(&output.bytes[..length])).is_err(), "prefix {length}");
        }
    }
    let child = schemes::FullSchemeSchemaChild {
        component: schema::FullSchemeSchemaComponentTag::UnionMember,
        reserved: [1, 2, 3],
        name: 70_000,
        expectation: schemes::FullSchemeSchemaExpectationId::from_raw(5).unwrap(),
    };
    let mut output = ImageWriter::default();
    child.put(&mut output).unwrap();
    let mut input = ImageReader::new(&output.bytes);
    let decoded = schemes::FullSchemeSchemaChild::take(&mut input).unwrap();
    input.finish().unwrap();
    assert_eq!(decoded, child);
    let mut reencoded = ImageWriter::default();
    decoded.put(&mut reencoded).unwrap();
    assert_eq!(reencoded.bytes, output.bytes);
    assert!(schemes::FullSchemeSchemaChild::take(&mut ImageReader::new(&[0xff])).is_err());
    // A variable word that overflows u32 or exceeds the image is refused.
    assert!(take_u32_word(&mut ImageReader::new(&[0xff, 0xff, 0xff, 0xff, 0x7f])).is_err());
    assert!(take_u32_word(&mut ImageReader::new(&[0x80])).is_err());
}

#[test]
fn prepared_schema_image_round_trip_and_malformed_inputs() {
    use crate::runtime::eval::require::PreparedSchema as S;
    use crate::sema::types::Type;
    use crate::sema::wire_enums::WireEnumMapping;
    use crate::syntax::arena::UnknownFields;

    let symbols = SymbolOwner::new();
    symbols.with_current(|| {
        let name = Name::intern("schema_image_field");
        let leaf = Arc::new(S::Validate(Type::Int));
        let mapping = Arc::new(WireEnumMapping { type_name: name, variants: BTreeMap::from([(name, Arc::from("value"))]) });
        let schemas = [
            S::UnknownFields(UnknownFields::Reject, Arc::clone(&leaf)),
            S::Validate(Type::Str),
            S::Record(vec![(name, Arc::clone(&leaf))]),
            S::List(Arc::clone(&leaf)),
            S::Map(Type::Str, Arc::clone(&leaf)),
            S::Optional(Arc::clone(&leaf)),
            S::WireEnum(mapping),
            S::Union(Type::Union(vec![Type::Int, Type::Str]), vec![Arc::clone(&leaf)]),
            S::Validated(Type::non_empty(Type::Int), Arc::clone(&leaf)),
            S::Set(Type::Str),
            S::Module(Arc::new(crate::runtime::eval::require::PreparedModuleSchema {
                ty: Type::Module(Composite::new(crate::sema::types::ModuleType::open(BTreeMap::new()))),
                context: crate::sema::constants::SchemaExpectation::default(),
                identities: Arc::new(BTreeMap::new()),
            })),
        ];
        for schema in schemas {
            let mut output = ImageWriter::default();
            schema.put(&mut output).unwrap();
            let mut input = ImageReader::new(&output.bytes);
            let decoded = S::take(&mut input).unwrap();
            input.finish().unwrap();
            assert_eq!(decoded, schema);
            let mut reencoded = ImageWriter::default();
            decoded.put(&mut reencoded).unwrap();
            assert_eq!(reencoded.bytes, output.bytes);
            assert!(S::take(&mut ImageReader::new(&output.bytes[..output.bytes.len() - 1])).is_err());
        }
        assert!(S::take(&mut ImageReader::new(&[255])).is_err());
        assert!(S::take(&mut ImageReader::new(&[3; 65])).is_err());
    });
}

pub(super) fn put_semantic(semantic: &RawSemanticPools, output: &mut ImageWriter) -> ImageResult<()> {
    let RawSemanticTables {
        scheme_callable_owner,
        scheme_callable_count,
        type_tags,
        type_data,
        type_extra,
        signature_data,
        signature_extra,
        shapes,
        shape_fields,
    } = &semantic.tables;
    put_owner(scheme_callable_owner.image_raw(), output)?;
    scheme_callable_count.put(output)?;
    type_tags.put(output)?;
    type_data.put(output)?;
    type_extra.put(output)?;
    signature_data.put(output)?;
    signature_extra.put(output)?;
    shapes.put(output)?;
    shape_fields.put(output)
}

pub(super) fn take_semantic(input: &mut ImageReader<'_>, symbols: SymbolOwner) -> ImageResult<RawSemanticPools> {
    Ok(RawSemanticPools {
        symbols,
        tables: RawSemanticTables {
            scheme_callable_owner: take_owner(input)?,
            scheme_callable_count: ImageCodec::take(input)?,
            type_tags: ImageCodec::take(input)?,
            type_data: ImageCodec::take(input)?,
            type_extra: ImageCodec::take(input)?,
            signature_data: ImageCodec::take(input)?,
            signature_extra: ImageCodec::take(input)?,
            shapes: ImageCodec::take(input)?,
            shape_fields: ImageCodec::take(input)?,
        },
    })
}

pub(super) const IMAGE_MAGIC: &[u8; 8] = b"XSHIMG09";
const MODULE_IMAGE_MAGIC: &[u8; 8] = b"XSHMOD08";
pub(super) const INVALID_SYMBOL_TEXT: &str = "<invalid-symbol>";

pub(super) fn packed_symbol_positions(rows: &RawFullRows) -> ImageResult<(Vec<usize>, Vec<shapes::SemanticSymbol>)> {
    let extra = shapes::extra_symbol_positions(rows).map_err(ImageError::Malformed)?;
    let semantic = shapes::semantic_symbol_positions(&rows.semantic.tables).map_err(ImageError::Malformed)?;
    Ok((extra, semantic))
}

pub(super) fn map_packed_symbols(rows: &mut RawFullRows, mut map: impl FnMut(u32) -> ImageResult<u32>) -> ImageResult<Vec<usize>> {
    let (extra, semantic) = packed_symbol_positions(rows)?;
    for &position in &extra {
        rows.extra[position] = map(rows.extra[position])?;
    }
    for position in semantic {
        let word = position.word(&mut rows.semantic.tables);
        *word = map(*word)?;
    }
    Ok(extra)
}

fn symbol_bitmap(positions: &[usize], words: usize) -> Vec<u64> {
    let mut bitmap = vec![0u64; words.div_ceil(64)];
    for &position in positions {
        bitmap[position >> 6] |= 1 << (position & 63);
    }
    bitmap
}

fn put_symbol_bitmap(bitmap: &[u64], output: &mut ImageWriter) -> ImageResult<()> {
    bitmap.to_vec().put(output)
}

fn take_symbol_bitmap(input: &mut ImageReader<'_>) -> ImageResult<Vec<u64>> {
    Vec::<u64>::take(input)
}

fn apply_symbol_bitmap(extra: &mut [u32], bitmap: &[u64], mut map: impl FnMut(u32) -> ImageResult<u32>) -> ImageResult<()> {
    if bitmap.len() != extra.len().div_ceil(64) {
        return malformed("symbol bitmap length differs from the word table");
    }
    for (word_index, &word) in bitmap.iter().enumerate() {
        let mut bits = word;
        while bits != 0 {
            let bit = bits.trailing_zeros() as usize;
            let position = (word_index << 6) | bit;
            if position >= extra.len() {
                return malformed("symbol bitmap names a word outside the image");
            }
            extra[position] = map(extra[position])?;
            bits &= bits - 1;
        }
    }
    Ok(())
}

fn spelling_ordered(names: rustc_hash::FxHashSet<Name>) -> Vec<Name> {
    let mut table = names.into_iter().collect::<Vec<_>>();
    table.sort_unstable();
    table
}

pub(super) fn canonical_symbol_table(rows: &RawFullRows, encode: impl Fn(&mut ImageWriter) -> ImageResult<()>) -> ImageResult<(Vec<Name>, ImageExtent)> {
    let mut collector = ImageWriter {
        symbols: SymbolCanon::Collect(rustc_hash::FxHashSet::default()), extent: Some(ImageExtent::default()), ..ImageWriter::default()
    };
    // Collection is a read-only pass over the same validated positions used
    // by the later canonical remap. Do not clone the owned rows for an
    // identity remap: the original rows are encoded just below.
    let (extra, semantic) = packed_symbol_positions(rows)?;
    for position in extra {
        collector.symbol(Name::from_symbol(Symbol::from_raw(rows.extra[position])))?;
    }
    for position in semantic {
        let word = position.read_word(&rows.semantic.tables);
        collector.symbol(Name::from_symbol(Symbol::from_raw(word)))?;
    }
    encode(&mut collector)?;
    let SymbolCanon::Collect(names) = collector.symbols else { unreachable!("the collector keeps its mode") };
    Ok((spelling_ordered(names), collector.extent.unwrap_or_default()))
}

#[cfg(test)]
pub(super) fn assert_borrowed_symbol_collection_matches_clone(program: &FullProgram, state: &ImageRunState) -> usize {
    let _symbols = program.symbols.enter();
    let rows = RawFullRows::capture(program).unwrap();
    let encode = |output: &mut ImageWriter| -> ImageResult<()> {
        program.function_definition_spans.put(output)?;
        put_statement_spans(&program.statement_spans, output)?;
        rows.put_image(output)?;
        program.script_driver.put(output)?;
        state.put(output)
    };
    // This is the full collection callback used by encode_image, including
    // the entry driver and run state. The clone-based oracle is test-only.
    let (actual_table, actual_extent) = canonical_symbol_table(&rows, &encode).unwrap();
    let (extra, semantic) = packed_symbol_positions(&rows).unwrap();
    // Some legitimate checked fixtures have no packed extra-symbol words.
    // The complete real-image oracle still applies; a shape-controlled probe
    // below independently requires both kinds of packed symbol positions.
    let actual_words = extra.into_iter().map(|position| rows.extra[position])
        .chain(semantic.into_iter().map(|position| position.read_word(&rows.semantic.tables)))
        .collect::<Vec<_>>();
    let mut legacy = ImageWriter {
        symbols: SymbolCanon::Collect(rustc_hash::FxHashSet::default()), extent: Some(ImageExtent::default()), ..ImageWriter::default()
    };
    let mut packed = rows.clone();
    let mut legacy_words = Vec::new();
    map_packed_symbols(&mut packed, |word| {
        legacy_words.push(word);
        legacy.symbol(Name::from_symbol(Symbol::from_raw(word)))?;
        Ok(word)
    }).unwrap();
    assert_eq!(actual_words, legacy_words);
    encode(&mut legacy).unwrap();
    let SymbolCanon::Collect(names) = legacy.symbols else { panic!("collector changed mode") };
    let expected_table = spelling_ordered(names);
    let dynamic_names = expected_table.len();
    assert_eq!(actual_table, expected_table);
    let expected_extent = legacy.extent.unwrap();
    assert_eq!(actual_extent.sources, expected_extent.sources);
    assert_eq!(actual_extent.definitions, expected_extent.definitions);

    // Reconstruct the full prior entry-image writer using the old clone
    // collector's table. Compare every byte, including canonical remapped
    // row words, bitmap, spans, source digests, driver and run state.
    let (expected_map, expected_rows, expected_bitmap) = canonical_packed_rows(packed, &expected_table).unwrap();
    let mut expected_writer = ImageWriter {
        symbols: SymbolCanon::Canonical(expected_map), sources: Some(Arc::clone(&program.sources)), ..ImageWriter::default()
    };
    expected_writer.bytes.extend_from_slice(IMAGE_MAGIC);
    source_digests(&program.sources).put(&mut expected_writer).unwrap();
    expected_table.iter().map(|name| name.as_str().as_str().to_owned()).collect::<Vec<String>>()
        .put(&mut expected_writer).unwrap();
    program.function_definition_spans.put(&mut expected_writer).unwrap();
    put_statement_spans(&program.statement_spans, &mut expected_writer).unwrap();
    put_symbol_bitmap(&expected_bitmap, &mut expected_writer).unwrap();
    expected_rows.put_image(&mut expected_writer).unwrap();
    program.script_driver.put(&mut expected_writer).unwrap();
    state.put(&mut expected_writer).unwrap();
    assert_eq!(encode_image(program, state).unwrap().bytes, expected_writer.bytes);

    assert_borrowed_symbol_shape_probe(program, &rows);

    // The exact same malformed positions must refuse before the callback.
    let mut malformed_rows = rows;
    assert!(malformed_rows.semantic.tables.type_tags.pop().is_some());
    let mut legacy_malformed = malformed_rows.clone();
    let legacy_error = map_packed_symbols(&mut legacy_malformed, Ok).unwrap_err();
    let actual_error = canonical_symbol_table(&malformed_rows, |_| panic!("malformed positions reached encoding"))
        .err().expect("malformed positions must refuse");
    assert_eq!(actual_error, legacy_error);
    dynamic_names
}

#[cfg(test)]
fn assert_borrowed_symbol_shape_probe(program: &FullProgram, rows: &RawFullRows) {
    // This synthetic row exists only in a private collection probe, never
    // in a verified program or passed to an image writer/installer. ExprField
    // has the exact packed shape Expr, Symbol, Location.
    let spellings = ["canonical_collection_probe_field", "canonical_collection_probe_family", "canonical_collection_probe_variant"];
    let names = spellings.map(|text| program.symbols.intern(text));
    assert!(names.iter().all(|name| !name.is_preloaded()));
    let [field, family, variant] = names;
    let (original_extra, original_semantic) = packed_symbol_positions(rows).unwrap();
    let mut probe = rows.clone();
    let start = probe.extra.len();
    probe.extra.extend([0, field.symbol().raw(), 0]);
    probe.tags.push(FullTag::ExprField);
    probe.data.push(IrData { lhs: u32::try_from(start).unwrap(), rhs: 3 });

    // ErrorVariant has exactly two symbol-bearing semantic-data words.
    let index = probe.semantic.tables.type_data.len();
    probe.semantic.tables.type_tags.push(TypeTag::ErrorVariant);
    probe.semantic.tables.type_data.push(IrData { lhs: family.symbol().raw(), rhs: variant.symbol().raw() });
    let (extra, semantic) = packed_symbol_positions(&probe).unwrap();
    assert_eq!(extra.len(), original_extra.len() + 1);
    assert_eq!(&extra[..original_extra.len()], original_extra.as_slice());
    assert_eq!(extra.last(), Some(&(start + 1)));
    assert_eq!(probe.extra[start + 1], field.symbol().raw());
    assert_eq!(semantic.len(), original_semantic.len() + 2);
    let added = [shapes::SemanticSymbol::TypeLhs(index), shapes::SemanticSymbol::TypeRhs(index)];
    assert!(added.iter().all(|position| semantic.contains(position)));
    assert!(semantic.iter().copied().filter(|position| !added.contains(position))
        .eq(original_semantic.iter().copied()));

    // Feed a real source ID to the collector to exercise nonempty extent,
    // without encoding the synthetic row into any image.
    let source = program.sources.files().first().unwrap().id();
    let encode = |output: &mut ImageWriter| source.put(output);
    let (actual_table, actual_extent) = canonical_symbol_table(&probe, &encode).unwrap();
    let actual_words = extra.into_iter().map(|position| probe.extra[position])
        .chain(semantic.into_iter().map(|position| position.read_word(&probe.semantic.tables)))
        .collect::<Vec<_>>();
    let mut legacy = ImageWriter {
        symbols: SymbolCanon::Collect(rustc_hash::FxHashSet::default()), extent: Some(ImageExtent::default()), ..ImageWriter::default()
    };
    let mut packed = probe.clone();
    let mut legacy_words = Vec::new();
    map_packed_symbols(&mut packed, |word| {
        legacy_words.push(word);
        legacy.symbol(Name::from_symbol(Symbol::from_raw(word)))?;
        Ok(word)
    }).unwrap();
    assert_eq!(actual_words, legacy_words);
    encode(&mut legacy).unwrap();
    let SymbolCanon::Collect(expected_names) = legacy.symbols else { panic!("collector changed mode") };
    assert_eq!(actual_table, spelling_ordered(expected_names));
    for (name, spelling) in names.into_iter().zip(spellings) {
        assert!(actual_table.contains(&name), "missing packed symbol {spelling}");
        assert_eq!(name.as_str().as_str(), spelling);
    }
    let expected_extent = legacy.extent.unwrap();
    assert_eq!(actual_extent.sources, expected_extent.sources);
    assert_eq!(actual_extent.definitions, expected_extent.definitions);
    assert_eq!(actual_extent.sources.len(), 1);
    assert!(actual_extent.sources.contains(&source));
}

pub(super) fn canonical_packed_rows(rows: RawFullRows, table: &[Name]) -> ImageResult<(FxHashMap<u32, u32>, RawFullRows, Vec<u64>)> {
    let first = first_dynamic_symbol();
    let canonical = table.iter().enumerate().map(|(index, name)| {
        u32::try_from(index).ok().and_then(|index| first.checked_add(index)).map(|word| (name.symbol().raw(), word))
            .map_or_else(|| unsupported("the symbol table exceeds the symbol word space"), Ok)
    }).collect::<ImageResult<FxHashMap<u32, u32>>>()?;
    let mut packed = rows;
    let extra_symbols = map_packed_symbols(&mut packed, |word| {
        if word < first { return Ok(word) }
        canonical.get(&word).copied().map_or_else(|| unsupported(format!("packed symbol {word} is missing from the image table")), Ok)
    })?;
    let bitmap = symbol_bitmap(&extra_symbols, packed.extra.len());
    Ok((canonical, packed, bitmap))
}

pub(in crate::runtime::eval) struct EncodedImage {
    pub(in crate::runtime::eval) bytes: Vec<u8>,
    #[cfg(test)]
    pub(super) sizes: Vec<(&'static str, usize)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) enum ImageCliPreparation {
    Eager,
    Selected(Option<usize>),
}

#[derive(Clone, Debug)]
pub(in crate::runtime::eval) struct ImageSignatureCli {
    pub(in crate::runtime::eval) commands: crate::modules::cli::PreparedSignatureCommands,
    pub(in crate::runtime::eval) functions: Vec<Name>,
    pub(in crate::runtime::eval) statements: Vec<Span>,
    pub(in crate::runtime::eval) preparation: ImageCliPreparation,
}

#[derive(Clone, Debug)]
pub(in crate::runtime::eval) struct ImageRunState {
    pub(in crate::runtime::eval) signature_cli: Option<ImageSignatureCli>,
    pub(in crate::runtime::eval) byte_arguments: bool,
    pub(in crate::runtime::eval) auto_main_required: bool,
    pub(in crate::runtime::eval) skip_final_main: bool,
}

image_enums! {
    ImageCliPreparation { Eager = 0, Selected(selected) = 1 }
}

image_structs! {
    ScriptDriver { main_declaration, tail }
    ImageSignatureCli { commands, functions, statements, preparation }
    ImageRunState { signature_cli, byte_arguments, auto_main_required, skip_final_main }
}

pub(crate) struct ModuleImageLayout {
    pub(crate) sources: Vec<SourceId>,
    definitions: Vec<crate::syntax::arena::TypeDefId>,
}

impl std::fmt::Debug for ModuleImageLayout {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("ModuleImageLayout").field("sources", &self.sources).field("definitions", &self.definitions).finish()
    }
}

impl ModuleImageLayout {
    pub(crate) fn definitions(&self) -> impl Iterator<Item = crate::syntax::arena::TypeDefId> + '_ {
        self.definitions.iter().copied()
    }

    pub(crate) fn new(program: &crate::syntax::arena::ArenaProgram, entry: SourceId, sources: &SourceMap) -> Option<Self> {
        let mut units = program.modules.iter().map(|module| {
            Some((sources.get(module.source_id)?.name(), module.source_id, module.statements))
        }).collect::<Option<Vec<_>>>()?;
        units.sort_unstable_by_key(|unit| unit.0);
        if units.windows(2).any(|pair| pair[0].0 == pair[1].0) { return None; }
        Some(Self::ordered(program, std::iter::once((entry, program.statements)).chain(
            units.into_iter().map(|(_, source, statements)| (source, statements)),
        )))
    }

    /// The layout of a unit image over `modules`, in their order.
    pub(crate) fn for_unit(program: &crate::syntax::arena::ArenaProgram, modules: &[&crate::syntax::arena::ArenaUserModule]) -> Self {
        Self::ordered(program, modules.iter().map(|module| (module.source_id, module.statements)))
    }

    fn ordered(
        program: &crate::syntax::arena::ArenaProgram, modules: impl Iterator<Item = (SourceId, crate::syntax::arena::ArenaRange)>,
    ) -> Self {
        use crate::syntax::arena::ArenaStmtKind;
        let mut layout = Self { sources: Vec::new(), definitions: Vec::new() };
        for (source, statements) in modules {
            layout.sources.push(source);
            for statement in program.arena.stmt_ids(statements) {
                let mut statement = program.arena.core_stmt_id(statement);
                if let ArenaStmtKind::Export(inner) = program.arena.stmt_kind(statement) {
                    statement = program.arena.core_stmt_id(inner);
                }
                if let ArenaStmtKind::TypeDef(definition) = program.arena.stmt_kind(statement) {
                    layout.definitions.push(definition);
                }
            }
        }
        layout
    }
}

pub(crate) type SourceDigests = Vec<(String, [u8; 32])>;

pub(in crate::runtime::eval) fn source_digests(sources: &SourceMap) -> SourceDigests {
    sources.files().iter().map(|file| (file.name().to_owned(), *blake3::hash(file.text().as_bytes()).as_bytes())).collect()
}

pub(in crate::runtime::eval) fn encode_image(program: &FullProgram, state: &ImageRunState) -> ImageResult<EncodedImage> {
    encode_program(program, |_| Ok((source_digests(&program.sources), None)), IMAGE_MAGIC, |output| {
        let start = output.position();
        program.script_driver.put(output)?;
        state.put(output)?;
        Ok(vec![("runtime declarations", output.position() - start)])
    }).map(|(image, _)| image)
}

pub(in crate::runtime::eval) fn encode_module_image(
    program: &FullProgram, digests: &SourceDigests, layout: Arc<ModuleImageLayout>,
) -> ImageResult<Vec<u8>> {
    encode_owned_program(program, |_| Ok((digests.clone(), Some(layout))))
}

/// Encodes a unit over the modules `closure` gives for what it names.
pub(in crate::runtime::eval) fn encode_unit_image(
    program: &FullProgram, closure: impl FnOnce(&ImageExtent) -> Option<(SourceDigests, ModuleImageLayout)>,
) -> ImageResult<Vec<u8>> {
    encode_owned_program(program, |extent| match closure(extent) {
        Some((digests, layout)) => Ok((digests, Some(Arc::new(layout)))),
        None => unsupported("the unit names a declaration outside its module closure"),
    })
}

/// The modules a unit image names, by key, in image order.
pub(in crate::runtime::eval) fn unit_image_modules(bytes: &[u8]) -> ImageResult<Vec<&str>> {
    let mut input = ImageReader::new(bytes);
    if &input.array::<8>()? != MODULE_IMAGE_MAGIC {
        return malformed("image magic differs");
    }
    let count = input.len()?;
    let mut modules = Vec::new();
    for _ in 0..count {
        modules.push(std::str::from_utf8(input.raw()?).or_else(|_| malformed("text is not UTF-8"))?);
        <[u8; 32]>::take(&mut input)?;
    }
    Ok(modules)
}

type ImageClosure = (SourceDigests, Option<Arc<ModuleImageLayout>>);

fn encode_owned_program(program: &FullProgram, closure: impl FnOnce(&ImageExtent) -> ImageResult<ImageClosure>) -> ImageResult<Vec<u8>> {
    let (image, identities) = encode_program(program, closure, MODULE_IMAGE_MAGIC, |_| Ok(Vec::new()))?;
    if !identities.program_owned() {
        return unsupported("the module program shares identities with its checker");
    }
    Ok(image.bytes)
}

struct ImageIdentities {
    scheme_callable_owners: usize,
    type_variables: usize,
    effect_variables: usize,
}

impl ImageIdentities {
    fn program_owned(&self) -> bool {
        self.scheme_callable_owners <= 1 && self.type_variables == 0 && self.effect_variables == 0
    }
}

fn encode_program(
    program: &FullProgram,
    closure: impl FnOnce(&ImageExtent) -> ImageResult<ImageClosure>,
    magic: &[u8; 8],
    put_tail: impl Fn(&mut ImageWriter) -> ImageResult<Vec<(&'static str, usize)>>,
) -> ImageResult<(EncodedImage, ImageIdentities)> {
    if program.dynamic_identities.is_some() {
        return unsupported("dynamic module callable identities");
    }
    let _symbols = program.symbols.enter();
    let rows = RawFullRows::capture(program)?;
    let put_named = |output: &mut ImageWriter, rows: &RawFullRows, extra_symbols: Option<&[u64]>| -> ImageResult<Vec<(&'static str, usize)>> {
        let mut sizes = Vec::new();
        let start = output.position();
        program.function_definition_spans.put(output)?;
        sizes.push(("function definition spans", output.position() - start));
        let start = output.position();
        put_statement_spans(&program.statement_spans, output)?;
        sizes.push(("statement spans", output.position() - start));
        if let Some(extra_symbols) = extra_symbols {
            let start = output.position();
            put_symbol_bitmap(extra_symbols, output)?;
            sizes.push(("symbol bitmap", output.position() - start));
        }
        sizes.extend(rows.put_image(output)?);
        sizes.extend(put_tail(output)?);
        Ok(sizes)
    };
    let (table, extent) = canonical_symbol_table(&rows, |collector| put_named(collector, &rows, None).map(drop))?;
    let (digests, module_layout) = closure(&extent)?;
    let (canonical, packed, extra_symbols) = canonical_packed_rows(rows, &table)?;
    let mut output = ImageWriter {
        symbols: SymbolCanon::Canonical(canonical),
        sources: Some(Arc::clone(&program.sources)),
        module_layout,
        ..ImageWriter::default()
    };
    output.bytes.extend_from_slice(magic);
    let mut sizes = Vec::new();
    let start = output.position();
    digests.put(&mut output)?;
    sizes.push(("source digests", output.position() - start));
    let start = output.position();
    table.iter().map(|name| name.as_str().as_str().to_owned()).collect::<Vec<String>>().put(&mut output)?;
    sizes.push(("symbol table", output.position() - start));
    sizes.extend(put_named(&mut output, &packed, Some(&extra_symbols))?);
    let identities = ImageIdentities {
        scheme_callable_owners: output.owners.len(),
        type_variables: output.type_ids.len(),
        effect_variables: output.effect_ids.len(),
    };
    Ok((EncodedImage {
        bytes: output.bytes,
        #[cfg(test)]
        sizes,
    }, identities))
}

#[cfg(test)]
pub(in crate::runtime::eval) fn decode_image(bytes: &[u8], sources: Arc<SourceMap>, digests: &SourceDigests) -> ImageResult<(FullProgram, ImageRunState)> {
    decode_entry_image(bytes, sources, digests, false)
}

/// Decodes an entry image keeping its verifier-only schema columns encoded
/// until the verifier or a caller reads them.
pub(in crate::runtime::eval) fn decode_entry_image_lazy(bytes: &[u8], sources: Arc<SourceMap>, digests: &SourceDigests) -> ImageResult<(FullProgram, ImageRunState)> {
    decode_entry_image(bytes, sources, digests, true)
}

fn decode_entry_image(bytes: &[u8], sources: Arc<SourceMap>, digests: &SourceDigests, lazy_schema: bool) -> ImageResult<(FullProgram, ImageRunState)> {
    let (mut program, (driver, state), _) = decode_program(bytes, sources, digests, SymbolOwner::new(), None, IMAGE_MAGIC, |input| {
        Ok((ScriptDriver::take(input)?, ImageRunState::take(input)?))
    })?;
    if !lazy_schema {
        program.store.validate_schema_columns().map_err(image_error)?;
    }
    *program.script_driver = driver;
    Ok((program, state))
}

/// Packs the statement spans as four little-endian words per instruction:
/// `present, source ordinal, start, length`, so decoding copies the whole
/// column in one read and checks only the spans it holds.
fn put_statement_spans(spans: &[Option<Span>], output: &mut ImageWriter) -> ImageResult<()> {
    output.len(spans.len())?;
    for span in spans {
        match span {
            None => {
                output.u32(0);
                output.u32(0);
                output.u32(0);
                output.u32(0);
            }
            Some(span) => {
                output.u32(1);
                span.source_id.put(output)?;
                let Ok(start) = u32::try_from(span.start()) else { return unsupported("a span start exceeds u32") };
                let Ok(len) = u32::try_from(span.end() - span.start()) else { return unsupported("a span exceeds u32") };
                output.u32(start);
                output.u32(len);
            }
        }
    }
    Ok(())
}

fn take_statement_spans(input: &mut ImageReader<'_>) -> ImageResult<Arc<[Option<Span>]>> {
    let count = input.len()?;
    let Some(bytes) = count.checked_mul(16) else { return malformed("a pool is longer than the rest of the image") };
    let raw = input.take_bytes(bytes)?;
    let mut spans = Vec::with_capacity(count);
    let mut last_ordinal = usize::MAX;
    let mut last_source = SourceId::new(0);
    let mut last_text: Option<&str> = None;
    let mut last_start = u32::MAX;
    let mut last_len = u32::MAX;
    for chunk in raw.chunks_exact(16) {
        let word = |at: usize| u32::from_le_bytes(chunk[at..at + 4].try_into().expect("a span word"));
        match word(0) {
            0 => spans.push(None),
            1 => {
                let ordinal = word(4) as usize;
                if ordinal != last_ordinal {
                    last_ordinal = ordinal;
                    last_start = u32::MAX;
                    last_source = match (input.module_layout, input.sources) {
                        (Some(layout), _) => layout.sources.get(ordinal).copied().ok_or_else(|| ImageError::Malformed("source outside the module closure".into()))?,
                        (_, Some(sources)) => sources.files().get(ordinal).map(crate::source::SourceFile::id)
                            .ok_or_else(|| ImageError::Malformed("a source ordinal names no loaded file".into()))?,
                        (_, None) => SourceId::new(ordinal),
                    };
                    last_text = match input.sources {
                        Some(sources) => Some(sources.get(last_source).map(|file| file.text())
                            .ok_or_else(|| ImageError::Malformed("span names a source outside the loaded closure".into()))?),
                        None => None,
                    };
                }
                let start = word(8);
                let len = word(12);
                if (last_start, last_len) != (start, len) {
                    last_start = start;
                    last_len = len;
                    if let Some(text) = last_text {
                        let bytes = text.as_bytes();
                        let begin = start as usize;
                        let end = begin + len as usize;
                        let boundary = |at: usize| at == bytes.len() || bytes.get(at).is_some_and(|byte| byte & 0xC0 != 0x80);
                        if end > bytes.len() || end < begin || !boundary(begin) || !boundary(end) {
                            return malformed("span falls outside its source text");
                        }
                    }
                }
                spans.push(Some(Span::from_start_len(last_source, start, len)));
            }
            _ => return malformed("an option tag is not 0 or 1"),
        }
    }
    Ok(spans.into())
}

/// Compare the stored closure in its existing wire order without allocating its names.
fn check_source_digests(input: &mut ImageReader<'_>, digests: &SourceDigests) -> ImageResult<()> {
    let count = input.len()?;
    let mut matches = count == digests.len();
    for index in 0..count {
        let name = std::str::from_utf8(input.raw()?).or_else(|_| malformed("text is not UTF-8"))?;
        let digest = <[u8; 32]>::take(input)?;
        // Read the whole vector before reporting inequality, as the owning decoder did.
        matches &= digests.get(index).is_some_and(|(expected_name, expected_digest)| {
            name == expected_name.as_str() && digest == *expected_digest
        });
    }
    if !matches { return malformed("image sources differ from the loaded closure"); }
    Ok(())
}

/// Decodes a sorted symbol table by interning each borrowed spelling, without
/// allocating an owned copy of every string.
fn take_symbol_table<'a>(input: &mut ImageReader<'a>, symbols: &SymbolOwner) -> ImageResult<Cow<'a, [Name]>> {
    let count = input.len()?;
    let mut texts = Vec::<&'a str>::with_capacity(count.min(input.input.len() / 4));
    for _ in 0..count {
        let text = std::str::from_utf8(input.raw()?).or_else(|_| malformed("text is not UTF-8"))?;
        if texts.last().is_some_and(|previous| *previous >= text) {
            return malformed("image symbol table is not strictly ordered by spelling");
        }
        texts.push(text);
    }
    let names = symbols.intern_many(&texts);
    for (text, name) in texts.iter().zip(&names) {
        if name.is_preloaded() {
            return malformed(format!("image symbol `{text}` is a preloaded spelling"));
        }
    }
    Ok(Cow::Owned(names))
}

fn decode_program<T>(
    bytes: &[u8],
    sources: Arc<SourceMap>,
    digests: &SourceDigests,
    symbols: SymbolOwner,
    module_layout: Option<Arc<ModuleImageLayout>>,
    magic: &[u8; 8],
    take_tail: impl FnOnce(&mut ImageReader<'_>) -> ImageResult<T>,
) -> ImageResult<(FullProgram, T, ImageIdentities)> {
    let mut input = ImageReader::with_sources(bytes, &sources);
    input.module_layout = module_layout.as_deref();
    if &input.array::<8>()? != magic {
        return malformed("image magic differs");
    }
    check_source_digests(&mut input, digests)?;
    let names = take_symbol_table(&mut input, &symbols)?;
    input.symbols = Some(names);
    let _current = symbols.enter();
    let function_definition_spans = ImageCodec::take(&mut input)?;
    let statement_spans: Arc<[Option<Span>]> = take_statement_spans(&mut input)?;
    let symbol_bitmap = take_symbol_bitmap(&mut input)?;
    let (mut rows, encoded_schema) = RawFullRows::take_image(&mut input, symbols.clone(), module_layout.clone())?;
    let tail = take_tail(&mut input)?;
    apply_symbol_bitmap(&mut rows.extra, &symbol_bitmap, |word| input.symbol(word).map(|name| name.symbol().raw()))?;
    let semantic = shapes::semantic_symbol_positions(&rows.semantic.tables).map_err(ImageError::Malformed)?;
    for position in semantic {
        let word = position.word(&mut rows.semantic.tables);
        *word = input.symbol(*word).map(|name| name.symbol().raw())?;
    }
    let identities = ImageIdentities {
        scheme_callable_owners: input.owners.len(),
        type_variables: input.type_ids.len(),
        effect_variables: input.effect_ids.len(),
    };
    input.finish()?;
    if statement_spans.len() != rows.tags.len() {
        return malformed("statement spans do not match the instruction count");
    }
    let program = RawFullProgram {
        script_driver: ScriptDriver::default(),
        rows,
        sources,
        binding_namespace: FullProgram::fresh_binding_namespace(),
        dynamic_module: false,
        function_definition_spans,
        statement_spans,
        encoded_schema,
        extra_symbols: Some(symbol_bitmap.into_boxed_slice()),
    }.into_program();
    Ok((program, tail, identities))
}

/// What a stored image holds: an entry program, or the program of a loaded
/// module or a unit, which shares its workspace's sources and may carry links.
#[derive(Clone, Copy)]
pub(in crate::runtime::eval) enum ImageKind<'a> {
    Entry,
    Module(&'a Arc<ModuleImageLayout>),
}

impl<'a> ImageKind<'a> {
    fn layout(self) -> Option<&'a Arc<ModuleImageLayout>> {
        match self {
            Self::Entry => None,
            Self::Module(layout) => Some(layout),
        }
    }
}

fn decode_module_image(
    bytes: &[u8],
    sources: Arc<SourceMap>,
    digests: &SourceDigests,
    symbols: SymbolOwner,
    module_layout: &Arc<ModuleImageLayout>,
    lazy_schema: bool,
) -> ImageResult<FullProgram> {
    let (program, (), identities) = image_phase(ImagePhase::Decode, || {
        decode_program(bytes, sources, digests, symbols, Some(Arc::clone(module_layout)), MODULE_IMAGE_MAGIC, |_| Ok(()))
    })?;
    if !identities.program_owned() {
        return malformed("the module image shares identities with a checker");
    }
    if !lazy_schema {
        program.store.validate_schema_columns().map_err(image_error)?;
    }
    Ok(program)
}

pub(in crate::runtime::eval) fn decode_module_image_lazy(
    bytes: &[u8], sources: Arc<SourceMap>, digests: &SourceDigests, symbols: SymbolOwner, module_layout: &Arc<ModuleImageLayout>,
) -> ImageResult<FullProgram> {
    decode_module_image(bytes, sources, digests, symbols, module_layout, true)
}

#[cfg(test)]
pub(in crate::runtime::eval) fn decode_verified_module_image(
    bytes: &[u8],
    sources: Arc<SourceMap>,
    digests: &SourceDigests,
    symbols: SymbolOwner,
    module_layout: &Arc<ModuleImageLayout>,
) -> ImageResult<FullProgram> {
    let program = decode_module_image(bytes, sources, digests, symbols, module_layout, false)?;
    image_phase(ImagePhase::Structure, || FullVerifier::verify_structure(&program))
        .or_else(|error| malformed(format!("decoded module program failed structural verification: {}", error.message)))?;
    image_phase(ImagePhase::Full, || FullVerifier::verify(&program))
        .or_else(|error| malformed(format!("decoded module program failed verification: {}", error.message)))?;
    Ok(program)
}

mod proof;

pub(in crate::runtime::eval) use proof::{load_entry_image, load_module_image};
#[cfg(test)]
pub(in crate::runtime::eval::indexed::full) use proof::{PROOF_FORMAT_VERSION, ProofBinding, decode_proof, encode_tables};

const RUN_STATE_MAGIC: &[u8; 8] = b"XSHRUN02";

pub(in crate::runtime::eval) fn encode_run_state(state: &ImageRunState) -> ImageResult<Vec<u8>> {
    let mut collector = ImageWriter { symbols: SymbolCanon::Collect(rustc_hash::FxHashSet::default()), ..ImageWriter::default() };
    state.put(&mut collector)?;
    let SymbolCanon::Collect(names) = collector.symbols else { unreachable!("the collector keeps its mode") };
    let first = first_dynamic_symbol();
    let table = spelling_ordered(names);
    let canonical = table.iter().enumerate().map(|(index, name)| {
        u32::try_from(index).ok().and_then(|index| first.checked_add(index)).map(|word| (name.symbol().raw(), word))
            .map_or_else(|| unsupported("the symbol table exceeds the symbol word space"), Ok)
    }).collect::<ImageResult<FxHashMap<u32, u32>>>()?;
    let mut output = ImageWriter { symbols: SymbolCanon::Canonical(canonical), ..ImageWriter::default() };
    output.bytes.extend_from_slice(RUN_STATE_MAGIC);
    table.iter().map(|name| name.as_str().as_str().to_owned()).collect::<Vec<String>>().put(&mut output)?;
    state.put(&mut output)?;
    Ok(output.bytes)
}

pub(in crate::runtime::eval) fn decode_run_state(bytes: &[u8]) -> ImageResult<(ImageRunState, SymbolOwner)> {
    let mut input = ImageReader::new(bytes);
    if &input.array::<8>()? != RUN_STATE_MAGIC {
        return malformed("run state magic differs");
    }
    let table = Vec::<String>::take(&mut input)?;
    if !table.is_sorted_by(|left, right| left < right) {
        return malformed("run state symbol table is not strictly ordered by spelling");
    }
    let symbols = SymbolOwner::new();
    let names = table.iter().map(|text| {
        let name = symbols.intern(text);
        if name.is_preloaded() { malformed(format!("run state symbol `{text}` is a preloaded spelling")) } else { Ok(name) }
    }).collect::<ImageResult<Vec<_>>>()?;
    input.symbols = Some(Cow::Owned(names));
    let state = {
        let _current = symbols.enter();
        ImageRunState::take(&mut input)?
    };
    input.finish()?;
    Ok((state, symbols))
}

#[test]
fn borrowed_source_digests_match_the_owning_decoder() {
    let digests: SourceDigests = vec![
        ("/first/root.xsh".to_owned(), [11; 32]),
        ("/first/leaf.xsh".to_owned(), [22; 32]),
    ];
    let mut output = ImageWriter::default();
    digests.put(&mut output).unwrap();
    output.u8(42);
    let valid = &output.bytes;
    let compare = |bytes: &[u8], expected: &SourceDigests| {
        let mut owned = ImageReader::new(bytes);
        let previous = Vec::<(String, [u8; 32])>::take(&mut owned).and_then(|actual| {
            if actual == *expected { Ok(()) } else { malformed("image sources differ from the loaded closure") }
        });
        let mut borrowed = ImageReader::new(bytes);
        let current = check_source_digests(&mut borrowed, expected);
        assert_eq!(current, previous);
        assert_eq!(borrowed.input, owned.input);
    };

    compare(valid, &digests);
    let mut wrong_order = digests.clone();
    wrong_order.reverse();
    compare(valid, &wrong_order);
    let mut wrong_source = digests.clone();
    wrong_source[1].0 = "/other/leaf.xsh".to_owned();
    compare(valid, &wrong_source);
    let mut wrong_digest = digests.clone();
    wrong_digest[1].1 = [33; 32];
    compare(valid, &wrong_digest);
    compare(valid, &vec![digests[0].clone()]);
    compare(valid, &Vec::new());
    for length in 0..valid.len() {
        compare(&valid[..length], &digests);
        compare(&valid[..length], &wrong_order);
    }

    let mut invalid_text = valid.to_vec();
    // First byte of the first length-prefixed source name.
    invalid_text[8] = 0xff;
    compare(&invalid_text, &digests);
}

#[test]
fn lazy_image_symbol_reads_match_owned_table_decoding() {
    let owner = SymbolOwner::new();
    let _current = owner.enter();
    let first = first_dynamic_symbol();
    let table: Arc<[Name]> = vec![
        owner.intern("lazy_image_symbol_one_test"),
        owner.intern("lazy_image_symbol_two_test"),
    ].into();
    assert!(first > 0 && table.iter().all(|name| !name.is_preloaded()));
    let preloaded = Name::from_symbol(Symbol::from_raw(first - 1));
    let expected = [table[0], preloaded, table[1]];
    let bytes = [first, first - 1, first + 1].into_iter()
        .flat_map(u32::to_le_bytes).collect::<Vec<_>>();

    let mut borrowed = ImageReader::new(&bytes);
    borrowed.symbols = Some(Cow::Borrowed(&table));
    let Some(Cow::Borrowed(attached)) = &borrowed.symbols else { panic!("lazy table must be borrowed") };
    assert!(std::ptr::eq(*attached, table.as_ref()));
    assert_eq!(Name::take_vec(&mut borrowed, expected.len()).unwrap(), expected);
    borrowed.finish().unwrap();

    let owned_column = |bytes: &[u8], count| {
        let mut reader = ImageReader::new(bytes);
        reader.symbols = Some(Cow::Owned(table.to_vec()));
        let values = Name::take_vec(&mut reader, count)?;
        reader.finish()?;
        Ok::<_, ImageError>(values)
    };
    let owned_value = |bytes: &[u8]| {
        let mut reader = ImageReader::new(bytes);
        reader.symbols = Some(Cow::Owned(table.to_vec()));
        let value = Name::take(&mut reader)?;
        reader.finish()?;
        Ok::<_, ImageError>(value)
    };
    let make_column = |bytes: &[u8]| EncodedColumn::<Name> {
        count: expected.len(),
        bytes: bytes.into(),
        decoded: std::sync::OnceLock::new(),
    };
    let make_value = |bytes: &[u8]| EncodedValue::<Name> {
        bytes: bytes.into(),
        decoded: std::sync::OnceLock::new(),
    };
    let column = make_column(&bytes);
    let decoded = column.get(&table, None, "symbol test").unwrap();
    assert_eq!(decoded, owned_column(&bytes, expected.len()).unwrap().as_slice());
    assert_eq!(decoded, &expected);
    assert!(std::ptr::eq(decoded, column.get(&table, None, "symbol test").unwrap()));
    let value = make_value(&bytes[..4]);
    let decoded = value.get(&table, None, "symbol test").unwrap();
    assert_eq!(*decoded, owned_value(&bytes[..4]).unwrap());
    assert_eq!(*decoded, table[0]);
    assert!(std::ptr::eq(decoded, value.get(&table, None, "symbol test").unwrap()));

    // Invalid dynamic ordinal, truncated word, and trailing bytes must fail
    // with the same decoder attribution on both lazy shapes.
    let mut invalid_column = bytes.clone();
    invalid_column[8..12].copy_from_slice(&(first + 2).to_le_bytes());
    let mut trailing_column = bytes.clone();
    trailing_column.push(0);
    let invalid_word = (first + 2).to_le_bytes();
    let mut trailing_word = bytes[..4].to_vec();
    trailing_word.push(0);
    for input in [&invalid_column[..], &bytes[..11], &trailing_column[..]] {
        let ImageError::Malformed(detail) = owned_column(input, expected.len()).unwrap_err() else { panic!("expected malformed image") };
        let column = make_column(input);
        let error = column.get(&table, None, "symbol test").unwrap_err();
        assert_eq!(error.message, format!("symbol test column: {detail}"));
        assert_eq!(column.get(&table, None, "symbol test").unwrap_err().message, error.message);
    }
    for input in [&invalid_word[..], &bytes[..3], &trailing_word[..]] {
        let ImageError::Malformed(detail) = owned_value(input).unwrap_err() else { panic!("expected malformed image") };
        let value = make_value(input);
        let error = value.get(&table, None, "symbol test").unwrap_err();
        assert_eq!(error.message, format!("symbol test column: {detail}"));
        assert_eq!(value.get(&table, None, "symbol test").unwrap_err().message, error.message);
    }

    // The initially decoded table still owns exactly the ordered names.
    let mut output = ImageWriter::default();
    vec!["lazy_image_symbol_one_test".to_owned(), "lazy_image_symbol_two_test".to_owned()].put(&mut output).unwrap();
    let mut reader = ImageReader::new(&output.bytes);
    reader.symbols = Some(take_symbol_table(&mut reader, &owner).unwrap());
    assert!(matches!(&reader.symbols, Some(Cow::Owned(names)) if names.as_slice() == table.as_ref()));
    let retained: Arc<[Name]> = reader.symbols.as_deref().unwrap_or_default().into();
    assert_eq!(retained.as_ref(), table.as_ref());
    reader.finish().unwrap();
}

#[test]
fn image_vectors_reserve_no_more_than_the_image_holds() {
    let elements = 1u32 << 16;
    let mut bytes = elements.to_le_bytes().to_vec();
    bytes.resize(4 + elements as usize, 0);
    crate::mem_track::enable_tracking();
    crate::mem_track::begin_stage();
    let decoded = Vec::<[u64; 16]>::take(&mut ImageReader::new(&bytes));
    let traffic = crate::mem_track::end_stage();
    assert!(decoded.is_err());
    assert!(traffic.alloc_bytes <= 2 * bytes.len(), "decoding reserved {} bytes for a {}-byte image", traffic.alloc_bytes, bytes.len());
}

#[test]
fn image_regexes_compile_once_each_under_the_fresh_build_limit() {
    let decode = |patterns: Vec<String>| {
        let mut output = ImageWriter::default();
        patterns.put(&mut output).unwrap();
        Vec::<RegexValue>::take(&mut ImageReader::new(&output.bytes)).map(|regexes| regexes.len())
    };
    assert_eq!(decode(vec![r"[a-z]+\d{2}".to_owned(); 64]), Ok(64));
    assert_eq!(decode(vec!["a{300}{300}".to_owned(); 4]), Ok(4));
    assert!(regex_lite::Regex::new("a{1000}{400}").is_err(), "a fresh build compiles the over-limit pattern");
    assert!(matches!(decode(vec!["a{1000}{400}".to_owned()]), Err(ImageError::Malformed(_))));
}

#[test]
fn an_image_compiles_a_repeated_regex_once() {
    let mut output = ImageWriter::default();
    vec!["a{1000}{300}".to_owned(); 60].put(&mut output).unwrap();
    let regexes = Vec::<RegexValue>::take(&mut ImageReader::new(&output.bytes)).unwrap();
    assert_eq!(regexes.len(), 60);
    assert!(regexes.iter().all(|regex| Arc::ptr_eq(&regex.regex, &regexes[0].regex)));
}

#[test]
fn an_image_path_key_holds_no_nul() {
    let decode = |bytes: &[u8]| {
        let mut output = ImageWriter::default();
        crate::map_key::MapKey::Path(Arc::from(bytes)).put(&mut output).unwrap();
        crate::map_key::MapKey::take(&mut ImageReader::new(&output.bytes))
    };
    assert_eq!(decode(b"/tmp/a"), Ok(crate::map_key::MapKey::Path(Arc::from(&b"/tmp/a"[..]))));
    assert!(matches!(decode(b"a\0b"), Err(ImageError::Malformed(_))));
}

#[test]
fn an_image_path_holds_no_nul() {
    let decode = |bytes: &[u8]| {
        let mut output = ImageWriter::default();
        PathValue { bytes: bytes.to_vec() }.put(&mut output).unwrap();
        PathValue::take(&mut ImageReader::new(&output.bytes))
    };
    assert_eq!(decode(b"/tmp/a").map(|path| path.bytes), Ok(b"/tmp/a".to_vec()));
    assert!(matches!(decode(b"a\0b"), Err(ImageError::Malformed(_))));
}
