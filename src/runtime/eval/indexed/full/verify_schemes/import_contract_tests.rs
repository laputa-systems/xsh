use crate::sema::types::Composite;
use super::super::*;
use crate::sema::check::Checker;

fn field_view(program: &FullProgram, instruction: usize) -> schema::ExprView<'_> {
    stage_view_decoder(&program.store).expression_view(instruction).unwrap()
}

fn module_fixture(entry_source: &str, module_source: &str) -> FullProgram {
    module_graph_fixture(entry_source, &[("model", module_source)])
}

fn module_graph_fixture(entry_source: &str, modules: &[(&str, &str)]) -> FullProgram {
    let mut sources = SourceMap::new();
    let entry_id = sources.add_file("import-entry.xsh", entry_source);
    let mut builder = crate::syntax::arena::ArenaProgramBuilder::with_token_capacity(256);
    let entry = crate::syntax::parser::Parser::parse_source_into_arena_builder(entry_id, entry_source, &mut builder);
    assert!(entry.diagnostics.is_empty(), "{:?}", entry.diagnostics);
    for (key, module_source) in modules {
        let module_id = sources.add_file(format!("{key}.xsh"), *module_source);
        let model = crate::syntax::parser::Parser::parse_source_into_arena_builder(module_id, module_source, &mut builder);
        assert!(model.diagnostics.is_empty(), "{:?}", model.diagnostics);
        let name = builder.symbol_owner().with_current(|| Name::intern(key));
        builder.push_arena_module(key.to_string(), name, model.source_id(), model.statements);
    }
    let mut resolved = 0;
    for statement in builder.statement_ids(entry.statements) {
        if let Some((use_id, _, _)) = builder.use_stmt_for_statement(statement) {
            let key = modules[resolved].0;
            resolved += 1;
            builder.set_use_resolved(use_id, Arc::from(key));
        }
    }
    let arena = builder.finish_with_statements(entry.statements);
    let declarations = Checker::check_compact_declarations(&arena, &sources, entry_id);
    assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
    FullBuilder::build_compact(&arena, &declarations, entry_source, Arc::new(sources), entry_id).unwrap()
}

fn execute_both_routes(program: FullProgram) {
    let program = Arc::new(program);
    for force_frames in [false, true] {
        let mut evaluator = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), (*program.sources).clone());
        evaluator.force_frames = force_frames;
        evaluator.indexed_program = Some(Arc::clone(&program));
        for step in 0..program.driver_step_count().unwrap() {
            evaluator.eval_indexed_driver_step(step, Span::new(program.store.source_id, 0, 0)).unwrap().unwrap();
        }
    }
}

#[test]
fn imported_generic_callable_storage_authenticates_selected_export() {
    let mut program = module_fixture(
        "use model\ntype StringIdentity = pure(value: Str) -> Str\nlet generic = model.identity\nlet stored: StringIdentity = generic\nassert stored(\"demo\") == \"demo\"\n",
        "##! Generic callable fixture.\n## Preserves its input.\nexport pure identity(value) { value }\n## Inverts a Boolean.\nexport pure invert(value: Bool) -> Bool { !value }\n",
    );
    program.store.in_place.take();
    FullVerifier::verify(&program).unwrap();
    execute_both_routes(program.clone());
    let identity = owned_field_symbol(&program, "identity");
    let invert = owned_field_symbol(&program, "invert");
    let (instruction, field) = program.store.tags.iter().enumerate().find_map(|(instruction, tag)| {
        if *tag != FullTag::ExprField { return None; }
        let words = program.store.data[instruction].range().bounds(program.store.extra.len()).unwrap();
        (program.store.extra[words.start + 1] == identity).then_some((instruction, words.start + 1))
    }).unwrap();
    program.store.extra[field] = invert;
    assert!(matches!(field_view(&program, instruction), schema::ExprView::Field { name, .. } if name == "invert"));
    assert_eq!(FullVerifier::verify(&program).unwrap_err().message, "materialized callable has no immutable function reference source");
}

#[test]
fn undemanded_generic_export_arguments_authenticate_selected_export() {
    let mut program = module_fixture(
        "use model\ntype IntIdentity = pure(value: Int) -> Int\npure hold(step: IntIdentity) -> Int { 7 }\nassert hold(model.identity) == 7\n",
        "##! Generic callable fixture.\n## Preserves its input.\nexport pure identity(value) { value }\n## Doubles its input.\nexport pure double(value: Int) -> Int { value * 2 }\n",
    );
    program.store.in_place.take();
    FullVerifier::verify(&program).unwrap();
    execute_both_routes(program.clone());
    let identity = owned_field_symbol(&program, "identity");
    let double = owned_field_symbol(&program, "double");
    let field = program.store.tags.iter().enumerate().find_map(|(instruction, tag)| {
        if *tag != FullTag::ExprField { return None; }
        let words = program.store.data[instruction].range().bounds(program.store.extra.len()).unwrap();
        (program.store.extra[words.start + 1] == identity).then_some(words.start + 1)
    }).unwrap();
    program.store.extra[field] = double;
    assert_eq!(FullVerifier::verify(&program).unwrap_err().message, "materialized callable field has no imported function source");
}

#[test]
fn imported_module_storage_executes_after_frontend_disposal() {
    let program = module_fixture(
        "use model\nvar total = 0\nproc imported() [] -> Int { total += model.marker; total }\nassert imported() == 7\n",
        "##! Module storage fixture.\n## The count.\nexport let marker: Int = 7\n",
    );
    FullVerifier::verify(&program).unwrap();
    execute_both_routes(program);
}

#[test]
fn imported_module_storage_accepts_erased_read_precision() {
    let mut program = module_fixture(
        "use model\npure observed() -> Bool { model == model }\nassert observed()\n",
        "##! Module storage fixture.\n## The count.\nexport let marker: Int = 7\n## Preserves its input.\nexport pure identity(value: Int) -> Int { value }\n",
    );
    FullVerifier::verify(&program).unwrap();
    let step = program.store.driver_steps.iter().position(|step| step.tag == FullDriverTag::Use).unwrap();
    let registered = program.store.driver_steps[step].registered_module_type;
    assert_ne!(registered, IR_NONE);
    erase_module_read_precision(&mut program, registered);
    FullVerifier::verify(&program).unwrap();
    execute_both_routes(program);
}

fn erase_module_read_precision(program: &mut FullProgram, registered: u32) {
    let dynamic = SemanticPoolBuilder::default().intern_type(&mut program.store.semantic, &Type::DynamicModule).unwrap();
    replace_module_reads(program, registered, dynamic);
}

fn replace_module_reads(program: &mut FullProgram, registered: u32, replacement: TypeId) {
    for sync in &mut program.store.driver_sync {
        if sync.type_id.raw() == registered { sync.type_id = replacement; }
    }
    for capture in &mut program.store.captures {
        if capture.type_id.raw() == registered { capture.type_id = replacement; }
    }
    for slot in &mut program.store.driver_slots {
        if slot.type_id.raw() == registered { slot.type_id = replacement; }
    }
    for ty in &mut program.store.slot_type_facts {
        if *ty == registered { *ty = replacement.raw(); }
    }
    for fact in &mut program.store.checked_expr_types {
        if fact.type_id.raw() == registered { fact.type_id = replacement; }
    }
}

#[test]
fn imported_module_storage_rejects_forged_registered_exports() {
    let mut program = module_fixture(
        "use model\nlet saved = model\nvar total = 0\nproc imported() [] -> Int { total += model.marker; total }\nassert imported() == 7\n",
        "##! Module storage fixture.\n## The count.\nexport let marker: Int = 7\n## Preserves its input.\nexport pure identity(value: Int) -> Int { value }\n",
    );
    FullVerifier::verify(&program).unwrap();
    let step = program.store.driver_steps.iter().position(|step| step.tag == FullDriverTag::Use).unwrap();
    let actual = TypeId::from_raw(program.store.driver_steps[step].registered_module_type).unwrap();
    let Type::Module(mut module) = program.store.semantic.to_type(actual).unwrap() else { panic!("registered module") };
    let _symbols = program.symbol_owner().enter();
    Composite::make_mut(&mut module).exports.insert(Name::intern("marker"), crate::sema::types::ModuleExportType::Value { ty: Type::Bool, optional: false });
    let forged = SemanticPoolBuilder::default().intern_type(&mut program.store.semantic, &Type::Module(module)).unwrap();
    replace_module_reads(&mut program, actual.raw(), forged);
    program.store.driver_steps[step].registered_module_type = forged.raw();
    let error = FullVerifier::verify(&program).unwrap_err();
    assert_eq!(error.message, "ground producer value disagrees with its checked contract");
}

fn module_export_binding_word(program: &FullProgram, step: usize, name: &str) -> usize {
    let _symbols = program.symbol_owner().enter();
    let payload = program.store.payload(program.store.driver_steps[step].data.range()).unwrap();
    let block = IrBlockId::from_raw(payload[4]).unwrap();
    let range = program.store.blocks[block.index()].instructions.bounds(program.store.extra.len()).unwrap();
    let words = &program.store.extra[range.clone()];
    let mut cursor = 1;
    for _ in 0..words[0] {
        if Name::from_symbol(crate::symbol::Symbol::from_raw(words[cursor])).as_str() == name {
            assert_eq!(words[cursor + 1], 0);
            return range.start + cursor + 2;
        }
        cursor += if words[cursor + 1] == 3 { 4 } else { 3 };
    }
    panic!("module value export")
}

#[test]
fn imported_module_storage_rejects_another_childs_value_origin() {
    let program = module_graph_fixture(
        "use model\nuse other\npure observed() -> Bool { model == model }\npure second() -> Bool { other == other }\nassert observed()\nassert second()\n",
        &[
            ("model", "##! First module.\n## The count.\nexport let marker: Int = 7\n"),
            ("other", "##! Second module.\n## The count.\nexport let marker: Int = 11\n"),
        ],
    );
    FullVerifier::verify(&program).unwrap();
    let steps = program.store.driver_steps.iter().enumerate().filter_map(|(index, step)| (step.tag == FullDriverTag::Use).then_some(index)).collect::<Vec<_>>();
    assert_eq!(steps.len(), 2);
    let first = module_export_binding_word(&program, steps[0], "marker");
    let second = module_export_binding_word(&program, steps[1], "marker");
    assert_ne!(program.store.extra[first], program.store.extra[second]);
    for broad in [false, true] {
        let mut forged = program.clone();
        if broad {
            let registered = forged.store.driver_steps[steps[0]].registered_module_type;
            erase_module_read_precision(&mut forged, registered);
            forged.store.driver_steps[steps[0]].registered_module_type = IR_NONE;
            FullVerifier::verify(&forged).unwrap();
        }
        forged.store.extra[first] = forged.store.extra[second];
        let error = FullVerifier::verify(&forged).unwrap_err();
        assert!(error.message.contains("module value export identity is not an exported child binding"), "{}", error.message);
    }
}

#[test]
fn imported_module_storage_rejects_forged_member_context() {
    let mut program = module_fixture(
        "use model\nlet chosen = model\nvar total = 0\nproc imported() [] -> Int { let ignored = chosen.text; total += chosen.marker; total }\nassert imported() == 7\n",
        "##! Module storage fixture.\n## The count.\nexport let marker: Int = 7\n## The text.\nexport let text: Str = \"wrong\"\n",
    );
    FullVerifier::verify(&program).unwrap();
    let marker = owned_field_symbol(&program, "marker");
    let text = owned_field_symbol(&program, "text");
    let (instruction, field) = program.store.tags.iter().enumerate().find_map(|(instruction, tag)| {
        if *tag != FullTag::ExprField { return None; }
        let words = program.store.data[instruction].range().bounds(program.store.extra.len()).unwrap();
        (program.store.extra[words.start + 1] == marker).then_some((instruction, words.start + 1))
    }).unwrap();
    program.store.extra[field] = text;
    assert!(matches!(field_view(&program, instruction), schema::ExprView::Field { name, .. } if name == "text"));
    let owner = (0..program.store.functions.len()).find(|index| program.store.function_instruction_range(*index).unwrap().contains(&instruction)).unwrap();
    let int = SemanticPoolBuilder::default().intern_type(&mut program.store.semantic, &Type::Int).unwrap();
    program.store.checked_expr_types.retain(|fact| fact.instruction != instruction as u32);
    let position = program.store.checked_expr_types.partition_point(|fact| fact.instruction < instruction as u32);
    program.store.checked_expr_types.insert(position, FullCheckedExprType {
        instruction: instruction as u32, type_id: int,
        purpose: FullCheckedExprPurpose::ProducerContext(ExecutableOwner::Function(IrFunctionId::new(owner).unwrap())),
    });
    let error = FullVerifier::verify(&program).unwrap_err();
    assert!(error.message.contains("ground producer value disagrees with its checked contract") || error.message.contains("compound storage writer has incompatible operands"), "{}", error.message);
}

#[test]
fn union_member_schema_children_keep_their_positions() {
    let program = module_fixture(
        "use model\nlet value = model.same(\"s\")\nassert value is Str\n",
        "##! Union fixture.\ntype Row[T] = {value: Int}\n## Returns its argument.\nexport pure same(r: Union[Row[Int], Str]) -> Union[Row[Int], Str] { r }\n",
    );
    FullVerifier::verify(&program).unwrap();
    let members = program.store.scheme_schema_children.iter().enumerate()
        .filter(|(_, child)| child.component == schema::FullSchemeSchemaComponentTag::UnionMember)
        .map(|(index, child)| (index, child.name)).collect::<Vec<_>>();
    assert!(members.windows(2).any(|pair| pair[0].0 + 1 == pair[1].0 && (pair[0].1, pair[1].1) == (0, 1)), "{members:?}");
    let (first, _) = members[0];
    let mut unpositioned = program.clone();
    unpositioned.store.scheme_schema_children[first].name = IR_NONE;
    assert_eq!(FullVerifier::verify(&unpositioned).unwrap_err().message, "scheme schema union member has no position");
    let mut repeated = program.clone();
    repeated.store.scheme_schema_children[first + 1].name = repeated.store.scheme_schema_children[first].name;
    assert_eq!(FullVerifier::verify(&repeated).unwrap_err().message, "scheme schema children are duplicated or unsorted");
}

#[test]
fn union_member_schema_children_stay_within_their_union() {
    let program = module_fixture(
        "use model\nlet value = model.same(\"s\")\nassert value is Str\n",
        "##! Union fixture.\ntype Row[T] = {value: Int}\n## Returns its argument.\nexport pure same(r: Union[Str, Row[Int]]) -> Union[Str, Row[Int]] { r }\n",
    );
    FullVerifier::verify(&program).unwrap();
    let last = program.store.scheme_schema_children.iter().rposition(|child| child.component == schema::FullSchemeSchemaComponentTag::UnionMember).unwrap();
    assert_eq!(program.store.scheme_schema_children[last].name, 1);
    let mut beyond = program.clone();
    beyond.store.scheme_schema_children[last].name = 2;
    assert_eq!(FullVerifier::verify(&beyond).unwrap_err().message, "scheme schema union member position is out of range");
}

#[test]
fn union_member_schema_children_need_a_union_parent() {
    let program = module_fixture(
        "use model\nlet value = model.same([{value: 1}])\nassert value[0].value == 1\n",
        "##! Row fixture.\ntype Row[T] = {value: Int}\n## Returns its argument.\nexport pure same(r: List[Row[Int]]) -> List[Row[Int]] { r }\n",
    );
    FullVerifier::verify(&program).unwrap();
    let item = program.store.scheme_schema_children.iter().rposition(|child| child.component == schema::FullSchemeSchemaComponentTag::Item).unwrap();
    let mut orphan = program.clone();
    orphan.store.scheme_schema_children[item].component = schema::FullSchemeSchemaComponentTag::UnionMember;
    orphan.store.scheme_schema_children[item].name = 0;
    assert_eq!(FullVerifier::verify(&orphan).unwrap_err().message, "scheme schema union member has no union parent");
}

const STATIC_CONTRACT_MODULE: &str = "##! Generic export.\n## Returns the number.\nexport pure value(payload, number: Int) -> Int { let _ = payload; number }\n";

fn static_contract_fixture() -> FullProgram {
    let mut program = module_graph_fixture(
        "use plugin\nuse other\ntype C = module { export pure value(payload: Str, number: Int) -> Int }\nlet m: C = plugin\nassert m.value(\"note\", 41) == 41\nif true {\n  let n: C = other\n  assert n.value(\"note\", 41) == 41\n}\n",
        &[("plugin", STATIC_CONTRACT_MODULE), ("other", STATIC_CONTRACT_MODULE)],
    );
    program.store.in_place.take();
    program
}

#[test]
fn static_module_materialization_rejects_forged_evidence() {
    let program = static_contract_fixture();
    FullVerifier::verify(&program).unwrap();
    execute_both_routes(program.clone());
    assert_eq!(program.store.value_materializations.len(), 2);
    assert_eq!(program.store.materialization_leaves.len(), 2);
    let forge = |change: &dyn Fn(&mut FullProgram)| {
        let mut forged = program.clone();
        forged.store.in_place.take();
        change(&mut forged);
        FullVerifier::verify(&forged).unwrap_err().message.clone()
    };
    let evidence = "value materialization has incomplete or inconsistent owned evidence";
    assert_eq!(forge(&|forged| {
        let [first, second] = forged.store.materialization_leaves.as_mut_slice() else { unreachable!() };
        std::mem::swap(&mut first.relationship, &mut second.relationship);
    }), evidence);
    assert_eq!(forge(&|forged| {
        let plan = &mut forged.store.value_materializations[0];
        std::mem::swap(&mut plan.source, &mut plan.destination);
    }), evidence);
    assert_eq!(forge(&|forged| {
        let root = forged.store.value_materializations[0].root as usize;
        forged.store.materialization_nodes[root].kind = super::super::value_materialization::FullMaterializationKind::Record;
    }), evidence);
}

#[test]
fn a_static_module_argument_needs_the_contract_its_parameter_declares() {
    let mut program = module_graph_fixture(
        "use plugin\nuse other\ntype C = module { export pure value(payload: Str, number: Int) -> Int }\ntype D = module { export pure value(payload: Int, number: Int) -> Int }\npure text(m: C) -> Int { m.value(\"note\", 41) }\npure shown(m: C) -> Int { m.value(\"note\", 41) }\npure count(m: D) -> Int { m.value(7, 42) }\npure inner() -> Int { count(other) }\ntype Held = pure(m: C) -> Int\ntype Counted = pure(m: D) -> Int\npure held(call: Held) -> Int { call(plugin) }\npure counted(call: Counted) -> Int { call(plugin) }\nassert shown(plugin) == 41\nassert inner() == 42\nassert held(text) == 41\nassert counted(count) == 42\n",
        &[("plugin", STATIC_CONTRACT_MODULE), ("other", STATIC_CONTRACT_MODULE)],
    );
    program.store.in_place.take();
    FullVerifier::verify(&program).unwrap();
    execute_both_routes(program.clone());
    assert_eq!(program.store.value_materializations.len(), 4);
    let forge = |change: &dyn Fn(&mut FullProgram)| {
        let mut forged = program.clone();
        change(&mut forged);
        FullVerifier::verify(&forged).unwrap_err().message.clone()
    };
    let evidence = "value materialization has incomplete or inconsistent owned evidence";
    assert_eq!(forge(&|forged| {
        let [first, second, ..] = forged.store.materialization_leaves.as_mut_slice() else { unreachable!() };
        std::mem::swap(&mut first.relationship, &mut second.relationship);
    }), evidence);
    assert_eq!(forge(&|forged| {
        let plan = &mut forged.store.value_materializations[0];
        std::mem::swap(&mut plan.source, &mut plan.destination);
    }), evidence);
    assert_eq!(forge(&|forged| {
        let [first, second, ..] = forged.store.value_materializations.as_mut_slice() else { unreachable!() };
        std::mem::swap(&mut first.destination, &mut second.destination);
    }), evidence);
    let position = |name: &str| program.store.functions.iter()
        .position(|function| program.store.string(function.name).is_ok_and(|found| found == name)).unwrap();
    assert_eq!(forge(&|forged| {
        forged.store.functions[position("shown")].contract = program.store.functions[position("count")].contract;
    }), evidence);
    let signature = |name: &str| {
        let owner = program.store.function_instruction_range(position(name)).unwrap();
        let call = owner.into_iter().find(|&instruction| program.store.tags[instruction] == FullTag::ExprTypedCall).unwrap();
        program.store.data[call].range().bounds(program.store.extra.len()).unwrap().start + 2
    };
    assert_eq!(forge(&|forged| {
        forged.store.extra[signature("held")] = program.store.extra[signature("counted")];
    }), "typed call signature differs from its callee slot's callable type");
    let plan = |name: &str| {
        let owner = program.store.function_instruction_range(position(name)).unwrap();
        program.store.value_materializations.iter().position(|plan| owner.contains(&(plan.instruction as usize))).unwrap()
    };
    assert_eq!(forge(&|forged| {
        let (held, counted) = (plan("held"), plan("counted"));
        let plans = &mut forged.store.value_materializations;
        plans.swap(held, counted);
        let instruction = plans[held].instruction;
        plans[held].instruction = plans[counted].instruction;
        plans[counted].instruction = instruction;
    }), evidence);
}

#[test]
fn a_static_module_reached_through_a_receiver_needs_the_contract_it_declares() {
    let mut program = module_graph_fixture(
        "use plugin\nuse other\ntype C = module { export pure value(payload: Str, number: Int) -> Int }\ntype D = module { export pure value(payload: Int, number: Int) -> Int }\npure text() -> C { plugin }\npure count() -> D { other }\npure texts() -> List[C] { [plugin] }\npure counts() -> List[D] { [plugin] }\npure idle() -> C { plugin }\npure loose() -> Any { 1 }\nassert text().value(\"note\", 41) == 41\nassert count().value(7, 42) == 42\nassert texts()[0].value(\"note\", 41) == 41\nassert counts()[0].value(7, 42) == 42\n",
        &[("plugin", STATIC_CONTRACT_MODULE), ("other", STATIC_CONTRACT_MODULE)],
    );
    program.store.in_place.take();
    FullVerifier::verify(&program).unwrap();
    execute_both_routes(program.clone());
    assert_eq!(program.store.value_materializations.len(), 5);
    let refusal = |change: &dyn Fn(&mut FullProgram)| {
        let mut forged = program.clone();
        change(&mut forged);
        FullVerifier::verify(&forged).err().map_or_else(|| "verified".to_string(), |error| error.message.to_string())
    };
    let position = |name: &str| program.store.functions.iter()
        .position(|function| program.store.string(function.name).is_ok_and(|found| found == name)).unwrap();
    let plan = |name: &str| {
        let owner = program.store.function_instruction_range(position(name)).unwrap();
        program.store.value_materializations.iter().position(|plan| owner.contains(&(plan.instruction as usize))).unwrap()
    };
    let leaf = |plan: usize| {
        let root = program.store.materialization_nodes[program.store.value_materializations[plan].root as usize];
        let edge = root.children.bounds(program.store.materialization_edges.len()).unwrap().start;
        program.store.materialization_nodes[program.store.materialization_edges[edge].node as usize].leaf as usize
    };
    let refusals = [
        refusal(&|forged| {
            let relationship = program.store.materialization_leaves[leaf(plan("count"))].relationship;
            forged.store.materialization_leaves[leaf(plan("text"))].relationship = relationship;
        }),
        refusal(&|forged| {
            let (first, second) = (plan("text"), plan("count"));
            let plans = &mut forged.store.value_materializations;
            (plans[first].destination, plans[second].destination) = (plans[second].destination, plans[first].destination);
        }),
        refusal(&|forged| {
            let (first, second) = (plan("texts"), plan("counts"));
            let plans = &mut forged.store.value_materializations;
            (plans[first].instruction, plans[second].instruction) = (plans[second].instruction, plans[first].instruction);
            plans.swap(first, second);
        }),
        refusal(&|forged| forged.store.functions[position("text")].contract = program.store.functions[position("count")].contract),
        refusal(&|forged| {
            let loose = program.store.functions[position("loose")];
            let idle = &mut forged.store.functions[position("idle")];
            (idle.contract, idle.checked_return_type) = (loose.contract, loose.checked_return_type);
        }),
    ];
    assert_eq!(refusals, [
        "value materialization has incomplete or inconsistent owned evidence",
        "value materialization has incomplete or inconsistent owned evidence",
        "ground producer value disagrees with its checked contract",
        "checked return type disagrees with the function signature",
        "value materialization has incomplete or inconsistent owned evidence",
    ]);
}

#[test]
fn an_unread_receiver_still_checks_the_static_module_it_declares() {
    let mut program = module_graph_fixture(
        "use plugin\ntype C = module { export pure value(payload: Str, number: Int) -> Int }\ntype D = module { export pure value(payload: Int, number: Int) -> Int }\npure text() -> Int { let held: List[C] = [plugin]\n 1 }\npure count() -> Int { let held: List[D] = [plugin]\n 2 }\npure texts(m: List[C] = [plugin]) -> Int { 3 }\npure counts(m: List[D] = [plugin]) -> Int { 4 }\npure loose(m: Any = 1) -> Int { 5 }\nassert text() + count() + texts() + counts() + loose() == 15\n",
        &[("plugin", STATIC_CONTRACT_MODULE)],
    );
    program.store.in_place.take();
    FullVerifier::verify(&program).unwrap();
    execute_both_routes(program.clone());
    assert_eq!(program.store.value_materializations.len(), 4);
    let refusal = |change: &dyn Fn(&mut FullProgram)| {
        let mut forged = program.clone();
        change(&mut forged);
        FullVerifier::verify(&forged).err().map_or_else(|| "verified".to_string(), |error| error.message.to_string())
    };
    let position = |name: &str| program.store.functions.iter()
        .position(|function| program.store.string(function.name).is_ok_and(|found| found == name)).unwrap();
    let plan = |name: &str| {
        let owner = program.store.function_instruction_range(position(name)).unwrap();
        program.store.value_materializations.iter().position(|plan| owner.contains(&(plan.instruction as usize))).unwrap()
    };
    let exchange = |first: &str, second: &str| {
        let (first, second) = (plan(first), plan(second));
        refusal(&|forged| {
            let plans = &mut forged.store.value_materializations;
            (plans[first].instruction, plans[second].instruction) = (plans[second].instruction, plans[first].instruction);
            plans.swap(first, second);
        })
    };
    let redeclare = |from: &str| refusal(&|forged| {
        forged.store.functions[position("texts")].contract = program.store.functions[position(from)].contract;
    });
    let disagrees = "ground producer value disagrees with its checked contract";
    assert_eq!([exchange("text", "count"), exchange("texts", "counts"), redeclare("counts")], [disagrees; 3]);
    assert_eq!(redeclare("loose"), "value materialization has incomplete or inconsistent owned evidence");
}

#[test]
fn a_static_module_bound_in_a_function_needs_the_contract_its_binding_declares() {
    let mut program = module_graph_fixture(
        "use plugin\nuse other\ntype C = module { export pure value(payload: Str, number: Int) -> Int }\ntype D = module { export pure value(payload: Int, number: Int) -> Int }\npure text() -> Int { let m: C = plugin\n m.value(\"note\", 41) }\nproc count() -> Int { let m: D = other\n m.value(7, 42) }\nassert text() == 41\nassert count() == 42\n",
        &[("plugin", STATIC_CONTRACT_MODULE), ("other", STATIC_CONTRACT_MODULE)],
    );
    program.store.in_place.take();
    FullVerifier::verify(&program).unwrap();
    execute_both_routes(program.clone());
    assert_eq!(program.store.value_materializations.len(), 2);
    let forge = |change: &dyn Fn(&mut FullProgram)| {
        let mut forged = program.clone();
        change(&mut forged);
        FullVerifier::verify(&forged).unwrap_err().message.clone()
    };
    let evidence = "value materialization has incomplete or inconsistent owned evidence";
    assert_eq!(forge(&|forged| {
        let [first, second] = forged.store.materialization_leaves.as_mut_slice() else { unreachable!() };
        std::mem::swap(&mut first.relationship, &mut second.relationship);
    }), evidence);
    assert_eq!(forge(&|forged| {
        let [first, second] = forged.store.value_materializations.as_mut_slice() else { unreachable!() };
        std::mem::swap(&mut first.destination, &mut second.destination);
    }), evidence);
    let words = |name: &str, tag: FullTag| {
        let owner = program.store.functions.iter()
            .position(|function| program.store.string(function.name).is_ok_and(|found| found == name)).unwrap();
        let instruction = program.store.function_instruction_range(owner).unwrap().find(|&instruction| {
            program.store.tags[instruction] == tag && (tag != FullTag::ExprCheckedValue
                || matches!(field_view(&program, instruction), schema::ExprView::CheckedValue { check: ValueCheckView::Ground(_), .. }))
        }).unwrap();
        program.store.data[instruction].range().bounds(program.store.extra.len()).unwrap()
    };
    let retype = |forged: &mut FullProgram, tag: FullTag, start: usize| {
        let (text, count) = (words("text", tag), words("count", tag));
        assert_eq!(text.len(), count.len());
        assert_ne!(program.store.extra[text.clone()][start..], program.store.extra[count.clone()][start..]);
        forged.store.extra[text.start + start..text.end].copy_from_slice(&program.store.extra[count.start + start..count.end]);
    };
    assert_eq!(forge(&|forged| retype(forged, FullTag::StmtLet, 2)), "local slot type fact disagrees with its declaration annotation");
    assert_eq!(forge(&|forged| retype(forged, FullTag::ExprCheckedValue, 1)), "ground producer value disagrees with its checked contract");
}

#[test]
fn a_static_module_plan_follows_a_copy_and_keeps_the_exports_own_parameters() {
    let narrow = "##! Narrow.\n## A record.\nexport type A = {a: Int}\n## Reads the record.\nexport pure mix(payload, r: A) -> Int { let _ = payload; r.a }\n";
    let wide = "##! Wide.\n## A record.\nexport type A = {a: Int, b: Int}\n## Reads the record.\nexport pure mix(payload, r: A) -> Int { let _ = payload; r.b }\n";
    let mut program = module_graph_fixture(
        "use plugin\nuse other\ntype Wide = {a: Int, b: Int}\ntype C = module { export pure mix(payload: Str, r: Wide) -> Int }\ntype O = module { export pure mix(payload: Any, r: Wide) -> Int }\ntype E = exact module { export pure mix(payload: Str, r: Wide) -> Int }\nlet first = plugin\nlet second = other\npure text() -> Int { let m: C = first\n m.mix(\"note\", {a: 1, b: 2}) }\npure count() -> Int { let m: C = second\n m.mix(\"note\", {a: 1, b: 2}) }\npure exact() -> E { second }\npure loose() -> Any { 1 }\npure plain() -> C { first }\npure open() -> O { first }\nassert text() == 1\nassert count() == 2\n",
        &[("plugin", narrow), ("other", wide)],
    );
    program.store.in_place.take();
    FullVerifier::verify(&program).unwrap();
    execute_both_routes(program.clone());
    assert_eq!(program.store.value_materializations.len(), 5);
    let refusal = |change: &dyn Fn(&mut FullProgram)| {
        let mut forged = program.clone();
        change(&mut forged);
        FullVerifier::verify(&forged).err().map_or_else(|| "verified".to_string(), |error| error.message.to_string())
    };
    let position = |name: &str| program.store.functions.iter()
        .position(|function| program.store.string(function.name).is_ok_and(|found| found == name)).unwrap();
    let plan = |name: &str| {
        let owner = program.store.function_instruction_range(position(name)).unwrap();
        program.store.value_materializations.iter().position(|plan| owner.contains(&(plan.instruction as usize))).unwrap()
    };
    let leaf = |plan: usize| {
        let root = program.store.materialization_nodes[program.store.value_materializations[plan].root as usize];
        let edge = root.children.bounds(program.store.materialization_edges.len()).unwrap().start;
        program.store.materialization_nodes[program.store.materialization_edges[edge].node as usize].leaf as usize
    };
    let (text, count) = (plan("text"), plan("count"));
    let returning = |function: &str, other: &str| refusal(&|forged| {
        let other = program.store.functions[position(other)];
        let function = &mut forged.store.functions[position(function)];
        (function.contract, function.checked_return_type) = (other.contract, other.checked_return_type);
    });
    let refusals = [
        refusal(&|forged| {
            let plans = &mut forged.store.value_materializations;
            (plans[text].destination, plans[count].destination) = (plans[count].destination, plans[text].destination);
        }),
        refusal(&|forged| forged.store.materialization_leaves[leaf(text)].relationship = program.store.materialization_leaves[leaf(count)].relationship),
        returning("exact", "loose"),
        returning("open", "plain"),
    ];
    let evidence = "value materialization has incomplete or inconsistent owned evidence";
    assert_eq!(refusals, ["callable reference disagrees with its actual scheme instance", evidence, evidence, evidence]);
}

#[test]
fn a_named_argument_call_through_a_record_field_authenticates_the_stored_generic() {
    let mut program = module_graph_fixture(
        "pure first(a, b) { a }\npure second(a, b) { b }\nlet r = {pick: first}\nlet spare = second\nassert r.pick(5, b: 2) == 5\nassert r.pick(\"x\", b: 2) == \"x\"\n",
        &[],
    );
    program.store.in_place.take();
    FullVerifier::verify(&program).unwrap();
    execute_both_routes(program.clone());
    let references = program.store.tags.iter().enumerate()
        .filter_map(|(instruction, tag)| (*tag == FullTag::ExprFunctionRef).then_some(instruction)).collect::<Vec<_>>();
    let [stored, spare] = references[..] else { panic!("the record field and the spare binding each read one function: {references:?}") };
    program.store.data[stored] = program.store.data[spare];
    let spare_target = program.store.checked_call_targets.iter().find(|target| target.instruction as usize == spare).map(|target| target.function);
    for target in &mut program.store.checked_call_targets {
        if target.instruction as usize == stored { target.function = spare_target.unwrap(); }
    }
    let error = FullVerifier::verify(&program).unwrap_err();
    assert!(error.message.contains("disagrees with its actual singleton producer"), "{}", error.message);
}

#[test]
fn a_call_on_a_member_of_an_empty_list_keeps_its_callable_contract() {
    let mut program = module_graph_fixture(
        "type Step = pure(value: Int) -> Int\nlet steps: List[Step] = []\nfor step in steps { assert step(1) == 1 }\n",
        &[],
    );
    program.store.in_place.take();
    FullVerifier::verify(&program).unwrap();
    execute_both_routes(program.clone());
    let call = program.store.tags.iter().position(|tag| *tag == FullTag::ExprTypedCall).unwrap();
    let start = program.store.data[call].range().bounds(program.store.extra.len()).unwrap().start;
    let step = TypeId::from_raw(program.store.extra[start + 2]).unwrap();
    let semantic = &program.store.semantic;
    let returned = semantic.signature_return_type(semantic.typed_callable_signature(step).unwrap()).unwrap();
    program.store.extra[start + 2] = returned.raw();
    let error = FullVerifier::verify(&program).unwrap_err();
    assert!(error.message.contains("typed call signature"), "{}", error.message);
}
