use super::noncompletion_tests::{checked_program, function_index};
use super::*;

fn ground_signature(program: &FullProgram, owner: usize) -> crate::sema::types::CallableType {
    let FullCallableContract::Ground(signature) = program.store.functions[owner].contract else { panic!("ground function") };
    program.store.semantic.to_signature_with_budget(
        signature,
        0,
        &mut crate::runtime::eval::indexed::semantic::TypeMaterializationBudget::default(),
    ).unwrap()
}

fn reissued(program: &FullProgram, owner: usize, edit: impl FnOnce(&mut crate::sema::types::CallableType)) -> FullProgram {
    let mut callable = ground_signature(program, owner);
    edit(&mut callable);
    let mut forged = program.clone();
    let mut pool = SemanticPoolBuilder::default();
    forged.store.functions[owner].contract = FullCallableContract::Ground(
        pool.intern_signature(&mut forged.store.semantic, &callable).unwrap(),
    );
    if forged.store.functions[owner].checked_return_type != IR_NONE {
        forged.store.functions[owner].checked_return_type = pool.intern_type(&mut forged.store.semantic, &callable.return_ty).unwrap().raw();
    }
    forged
}

// Naming the second parameter first keeps each argument in a slot of its own.
const OPTIONAL_LIST_ARGUMENT: &str = "pure first_word(words: List[Str]? = null, more: Int = 0) -> Bool { words != null and more > 0 }\n\
pure named() -> Bool { first_word(more: 1, words: []) }\n\
assert named()\n";

#[test]
fn empty_list_reaches_an_optional_list_parameter_only_through_a_list_contract() {
    let program = checked_program("optional-list-argument.xsh", OPTIONAL_LIST_ARGUMENT);
    FullVerifier::verify(&program).unwrap();
    let owner = function_index(&program, "first_word");
    let forged = reissued(&program, owner, |callable| {
        callable.params[0].ty = Type::Optional(Box::new(Type::Map(Box::new(Type::Str), Box::new(Type::Str))));
    });
    assert_eq!(
        FullVerifier::verify(&forged).unwrap_err().message,
        "contextual aggregate argument has an incompatible consumer contract",
    );
}

#[test]
fn empty_list_reaches_an_optional_record_field_only_through_a_record_contract() {
    let program = checked_program(
        "optional-record-argument.xsh",
        "type Holder = {words: List[Str]}\n\
         pure held(holder: Holder?, more: Int) -> Bool { holder != null and more > 0 }\n\
         pure named() -> Bool { held(more: 1, holder: {words: []}) }\n\
         assert named()\n",
    );
    FullVerifier::verify(&program).unwrap();
    let owner = function_index(&program, "held");
    let forged = reissued(&program, owner, |callable| {
        callable.params[0].ty = Type::Optional(Box::new(Type::List(Box::new(Type::Str))));
    });
    assert_eq!(
        FullVerifier::verify(&forged).unwrap_err().message,
        "contextual aggregate argument has an incompatible consumer contract",
    );
}

#[test]
fn a_named_argument_passed_without_a_slot_still_needs_its_contract() {
    let program = checked_program(
        "passed-list-argument.xsh",
        "pure first_word(words: List[Str]? = null) -> Bool { words != null }\n\
         pure named() -> Bool { first_word(words: []) }\n\
         assert named()\n",
    );
    FullVerifier::verify(&program).unwrap();
    let named = function_index(&program, "named");
    assert!(function_view_decoder(&program.store, named).instruction_range.clone().all(|site| program.store.tags[site] != FullTag::ExprMatch));
    let forged = reissued(&program, function_index(&program, "first_word"), |callable| {
        callable.params[0].ty = Type::Optional(Box::new(Type::Map(Box::new(Type::Str), Box::new(Type::Str))));
    });
    assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, "ground list producer has no item contract");
}

#[test]
fn json_write_lines_at_the_end_of_a_block_reads_a_typed_list_only() {
    let program = checked_program(
        "typed-lines-tail.xsh",
        "proc save(rows: List[Int]) {\n\
           tempdir work { json.write_lines(p\"/dev/null\", rows)? }\n\
         }\nsave([1, 2])\n",
    );
    FullVerifier::verify(&program).unwrap();
    let owner = function_index(&program, "save");
    for forged_type in [Type::Str, Type::Map(Box::new(Type::Str), Box::new(Type::Int))] {
        let forged = reissued(&program, owner, |callable| callable.params[0].ty = forged_type.clone());
        assert_eq!(
            FullVerifier::verify(&forged).unwrap_err().message,
            "ground native operation arguments have no matching contract",
            "{forged_type}",
        );
    }
}

fn instruction_with_tag(program: &FullProgram, owner: usize, tag: FullTag, nth: usize) -> usize {
    function_view_decoder(&program.store, owner)
        .instruction_range
        .clone()
        .filter(|&instruction| program.store.tags[instruction] == tag)
        .nth(nth)
        .expect("fixture has the instruction")
}

const NARROWED_ENUM_FIELD: &str = "enum Ordering: Str { Older = \"lt\", Same = \"eq\" }\n\
type Installed = {previous: Ordering?, ordering: Ordering?}\n\
pure earlier(installed: Installed) -> Bool { installed.previous == null }\n\
enum State { Gone, There(Installed) }\n\
pure holds(o: Ordering) -> Bool { o == .Same }\n\
pure classify(state: State) -> Bool {\n\
  match state {\n\
    Gone => false\n\
    There(installed) => {\n\
      if installed.ordering == null { false } else { holds(installed.ordering) }\n\
    }\n\
  }\n\
}\n\
assert classify(.Gone) == false\n";

#[test]
fn narrowed_enum_field_read_needs_its_dominating_null_test() {
    let program = checked_program("narrowed-enum-field.xsh", NARROWED_ENUM_FIELD);
    FullVerifier::verify(&program).unwrap();
    let owner = function_index(&program, "classify");
    let tested = instruction_with_tag(&program, owner, FullTag::ExprField, 0);
    let words = program.store.data[tested].range().bounds(program.store.extra.len()).unwrap();
    assert!(matches!(function_view_decoder(&program.store, owner).expression_view(tested).unwrap(),
        schema::ExprView::Field { name, .. } if name == "ordering"));
    let previous = owned_field_symbol(&program, "previous");
    assert_ne!(program.store.extra[words.start + 1], previous);
    let mut forged = program.clone();
    forged.store.extra[words.start + 1] = previous;
    assert!(matches!(function_view_decoder(&forged.store, owner).expression_view(tested).unwrap(),
        schema::ExprView::Field { name, .. } if name == "previous"));
    assert_eq!(
        FullVerifier::verify(&forged).unwrap_err().message,
        "ground producer value disagrees with its checked contract",
    );
}

const EMPTY_MAP_CONDITIONAL: &str = "pure pick(cond: Bool, table: Map[Str, Any]) -> Map[Str, Any] {\n\
  let chosen = if cond { table } else { {} }\n\
  chosen\n\
}\n\
assert pick(false, {}).len() == 0\n";

#[test]
fn conditional_with_an_empty_map_arm_keeps_dynamic_values_for_empty_maps_only() {
    let program = checked_program("empty-map-conditional.xsh", EMPTY_MAP_CONDITIONAL);
    FullVerifier::verify(&program).unwrap();
    let owner = function_index(&program, "pick");
    let empty = function_view_decoder(&program.store, owner)
        .instruction_range
        .clone()
        .find(|&instruction| matches!(program.store.tags[instruction], FullTag::ExprMapLiteral | FullTag::ExprEmptyMap))
        .expect("the else arm holds an empty map");
    let mut forged = program.clone();
    forged.store.tags[empty] = FullTag::ExprList;
    assert_eq!(
        FullVerifier::verify(&forged).unwrap_err().message,
        "generic call substitution contains dynamic type Map[Any]",
    );
}

#[test]
fn named_map_literals_take_a_dynamic_map_contract_like_positional_ones() {
    for (name, source) in [
        ("named-empty-map-argument.xsh", "pure size(vars: Map[Str, Any]) -> Int { vars.len() }\npure named() -> Int { size(vars: {}) }\nassert named() == 0\n"),
        ("named-populated-map-argument.xsh", "pure size(vars: Map[Str, Any]) -> Int { vars.len() }\npure named() -> Int { size(vars: {[\"k\"]: 1}) }\nassert named() == 1\n"),
        ("named-nested-dynamic-map-argument.xsh", "pure size(vars: Map[Str, List[Any]]) -> Int { vars.len() }\npure named() -> Int { size(vars: {[\"k\"]: []}) }\nassert named() == 1\n"),
        ("positional-populated-map-argument.xsh", "pure size(vars: Map[Str, Any]) -> Int { vars.len() }\npure named() -> Int { size({[\"k\"]: 1}) }\nassert named() == 1\n"),
    ] {
        FullVerifier::verify(&checked_program(name, source)).unwrap();
    }
}

const NAMED_POPULATED_MAP: &str = "pure size(vars: Map[Str, Any]) -> Int { vars.len() }\n\
pure named() -> Int { size(vars: {[\"k\"]: 1}) }\n\
assert named() == 1\n";

#[test]
fn named_populated_map_reaches_a_dynamic_map_only_through_a_map_contract() {
    let program = checked_program("named-populated-map.xsh", NAMED_POPULATED_MAP);
    FullVerifier::verify(&program).unwrap();
    let owner = function_index(&program, "size");
    let forged = reissued(&program, owner, |callable| {
        callable.params[0].ty = Type::List(Box::new(Type::Any));
    });
    assert_eq!(
        FullVerifier::verify(&forged).unwrap_err().message,
        "ground producer value disagrees with its checked contract",
    );
}

#[test]
fn a_map_literal_without_a_type_of_its_own_needs_a_map_contract() {
    for argument in ["vars: {[\"k\"]: []}", "{[\"k\"]: []}"] {
        let source = format!("pure size(vars: Map[Str, List[Any]]) -> Int {{ vars.len() }}\npure named() -> Int {{ size({argument}) }}\nassert named() == 1\n");
        let program = checked_program("untyped-map-literal.xsh", &source);
        FullVerifier::verify(&program).unwrap();
        let forged = reissued(&program, function_index(&program, "size"), |callable| {
            callable.params[0].ty = Type::List(Box::new(Type::Any));
        });
        assert_eq!(refusal(&forged), "ground map literal has no map contract", "{argument}");
    }
}

#[test]
fn populated_map_arguments_cannot_forge_key_or_value_types() {
    for argument in ["vars: {[\"k\"]: 1}", "{[\"k\"]: 1}"] {
        let source = format!("pure size(vars: Map[Str, Any]) -> Int {{ vars.len() }}\npure named() -> Int {{ size({argument}) }}\nassert named() == 1\n");
        let program = checked_program("forged-map-contents.xsh", &source);
        let owner = function_index(&program, "size");
        for (key, value) in [(Type::Int, Type::Any), (Type::Str, Type::Str)] {
            let forged = reissued(&program, owner, |callable| {
                callable.params[0].ty = Type::Map(Box::new(key), Box::new(value));
            });
            assert!(FullVerifier::verify(&forged).is_err());
        }
    }
}

#[test]
fn named_map_binding_cannot_forge_its_value_type() {
    let program = checked_program(
        "forged-map-binding.xsh",
        "pure size(vars: Map[Str, Any]) -> Int { vars.len() }\n\
         pure named() -> Int { let vars: Map[Str, Any] = {[\"k\"]: 1}; size(vars: vars) }\n\
         assert named() == 1\n",
    );
    FullVerifier::verify(&program).unwrap();
    let owner = function_index(&program, "size");
    let forged = reissued(&program, owner, |callable| {
        callable.params[0].ty = Type::Map(Box::new(Type::Str), Box::new(Type::Str));
    });
    assert!(FullVerifier::verify(&forged).is_err());
}

const FINISHING_ARMS: &str = "proc ready(x: Int) -> Result[Int, Error] { Ok(x) }\n\
proc finish(x: Int) -> Result[Unit, Error] {\n\
  match ready(x) {\n\
    Err(error) => Err(error)\n\
    Ok(value) => {\n\
      guard value > 0 else { return error.fail(\"not positive\") }\n\
    }\n\
  }\n\
}\n\
assert finish(2) is Ok(_)\n";

#[test]
fn match_arm_blocks_finish_a_unit_result_function() {
    let program = checked_program("finishing-arms.xsh", FINISHING_ARMS);
    FullVerifier::verify(&program).unwrap();
    let owner = function_index(&program, "finish");
    let mut forged = reissued(&program, owner, |callable| {
        *callable.return_ty = Type::Result(Box::new(Type::Int), Box::new(Type::Error));
    });
    let mut pool = SemanticPoolBuilder::default();
    let unit_result = pool.intern_type(&mut forged.store.semantic, &Type::Result(Box::new(Type::Unit), Box::new(Type::Error))).unwrap();
    let int_result = pool.intern_type(&mut forged.store.semantic, &Type::Result(Box::new(Type::Int), Box::new(Type::Error))).unwrap();
    for fact in &mut forged.store.checked_expr_types {
        if fact.type_id == unit_result {
            fact.type_id = int_result;
        }
    }
    assert_eq!(
        FullVerifier::verify(&forged).unwrap_err().message,
        "ground producer value disagrees with its checked contract",
    );
}

fn loaded_module_program(source: &str) -> FullProgram {
    let path = "loaded-deployment.xsh";
    let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only_with_linkage(
        path,
        crate::loader::entry_source_from_text(path, source.to_owned()),
        Vec::new(),
        crate::loader::StdlibLinkage::LinkToPrepared,
    );
    let source_id = sources.files().first().map(crate::source::SourceFile::id).expect("entry source is present");
    let file = crate::loader::CompactFileUnit::new(path, source_id, parsed);
    assert!(file.parse_diagnostics().is_empty(), "{:?}", file.parse_diagnostics());
    let declarations = crate::sema::check::Checker::check_compact_declarations(file.program(), &sources, source_id);
    assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
    let graph = crate::loader::CompactModuleGraph::from_file_unit(&file, &declarations);
    FullBuilder::build_compact_external_stdlib(file.program(), &declarations, &graph, source, Arc::new(sources), source_id)
        .expect("loaded module should pass full IR verification")
}

const RENDERED_PAGE: &str = "##! A loaded module that renders before it uses the page.\n\
pure keep(text: Str) -> Str { text }\n\
## Renders one page.\n\
export proc page() [error] -> Result[Str, Error] {\n\
  let rendered = template.render(\"a\", 1)?\n\
  Ok(keep(rendered))\n\
}\n";

#[test]
fn external_script_call_is_typed_by_the_registry_contract() {
    let program = loaded_module_program(RENDERED_PAGE);
    FullVerifier::verify(&program).unwrap();
    let owner = function_index(&program, "keep");
    let forged = reissued(&program, owner, |callable| callable.params[0].ty = Type::Int);
    assert_eq!(
        FullVerifier::verify(&forged).unwrap_err().message,
        "ground producer value disagrees with its checked contract",
    );
}

const TESTED_ERROR_PARAMETER: &str = "error BuildError = Missing(message: Str) : NotFound\n\
pure error_message(failure: Error) -> Str { failure.message }\n\
pure describe(value: Any) -> Str { if value is NotFound { error_message(value) } else { \"other\" } }\n\
assert describe(BuildError.Missing(message: \"absent\")) == \"absent\"\n";

const TESTED_ERROR_DRIVER: &str = "error BuildError = Missing(message: Str) : NotFound\n\
pure dynamic_failure() -> Any { BuildError.Missing(message: \"absent\") }\n\
pure error_message(failure: Error) -> Str { failure.message }\n\
let failure = dynamic_failure()\n\
if failure is NotFound {\n  print ${error_message(failure)}\n}\n";

const TESTED_ERROR_FAMILY: &str = "error BuildError = Missing(message: Str) : NotFound\n\
pure family_message(failure: BuildError) -> Str { failure.message }\n\
pure describe(value: Any) -> Str { if value is BuildError { family_message(value) } else { \"other\" } }\n\
assert describe(BuildError.Missing(message: \"absent\")) == \"absent\"\n";

#[test]
fn type_tested_error_facet_reaches_an_error_parameter() {
    FullVerifier::verify(&checked_program("tested-error-facet.xsh", TESTED_ERROR_PARAMETER)).unwrap();
}

#[test]
fn type_tested_error_facet_of_an_immutable_driver_binding_reaches_an_error_parameter() {
    FullVerifier::verify(&checked_program("tested-error-driver.xsh", TESTED_ERROR_DRIVER)).unwrap();
}

#[test]
fn type_tested_error_family_reaches_a_family_parameter() {
    FullVerifier::verify(&checked_program("tested-error-family.xsh", TESTED_ERROR_FAMILY)).unwrap();
}

#[test]
fn type_tested_error_reaches_only_the_error_types_it_satisfies() {
    for (name, source, narrower) in [
        ("tested-error-facet-forged.xsh", TESTED_ERROR_PARAMETER, "error_message"),
        ("tested-error-family-forged.xsh", TESTED_ERROR_FAMILY, "family_message"),
    ] {
        let program = checked_program(name, source);
        FullVerifier::verify(&program).unwrap();
        let _symbols = program.symbol_owner().enter();
        let owner = function_index(&program, narrower);
        for forged_parameter in [Type::Str, Type::Int, Type::ErrorFacet(Name::intern("Unrelated")), Type::ErrorFamily(Name::intern("Unrelated"))] {
            let forged = reissued(&program, owner, |callable| callable.params[0].ty = forged_parameter.clone());
            assert_eq!(
                FullVerifier::verify(&forged).unwrap_err().message,
                "ground producer value disagrees with its checked contract",
                "{name}: {forged_parameter:?}",
            );
        }
    }
}

const TESTED_VARIANT: &str = "error E = Bad(m: Str) : NotFound | Other(m: Str)\n\
pure returned(e: E) -> Result[Int, E] { if let E.Bad {m} = e { return Err(e) }; Ok(1) }\n\
pure tested(e: E) -> Result[Int, E] { if e is E.Bad { return Err(e) }; Ok(1) }\n\
pure literal(e: E) -> Result[Int, E] { if let E.Bad {m: \"a\"} = e { return Err(e) }; Ok(1) }\n\
assert returned(E.Other(\"x\"))? + tested(E.Other(\"x\"))? + literal(E.Bad(\"x\"))? == 3\n";

#[test]
fn a_variant_test_narrows_a_read_typed_by_its_family() {
    FullVerifier::verify(&checked_program("tested-variant.xsh", TESTED_VARIANT)).unwrap();
}

#[test]
fn a_read_typed_by_its_family_claims_only_the_tested_variant() {
    let program = checked_program("tested-variant-forged.xsh", TESTED_VARIANT);
    FullVerifier::verify(&program).unwrap();
    let _symbols = program.symbol_owner().enter();
    let variant_of = |name: &str| Type::ErrorVariant { family: Name::intern("E"), variant: Name::intern(name) };
    for (function, refusal) in [
        ("returned", "pattern condition holds on an arm that does not capture its slots"),
        ("tested", "ground producer value disagrees with its checked contract"),
        ("literal", "ground producer value disagrees with its checked contract"),
    ] {
        let owner = function_index(&program, function);
        let range = program.store.function_instruction_range(owner).unwrap();
        let mut forged = program.clone();
        let mut pool = SemanticPoolBuilder::default();
        let mut claims = 0;
        for index in 0..forged.store.checked_expr_types.len() {
            let fact = forged.store.checked_expr_types[index];
            if !range.contains(&(fact.instruction as usize)) { continue; }
            let Type::Result(ok, error) = forged.store.semantic.to_type(fact.type_id).unwrap() else { continue };
            if *error != variant_of("Bad") { continue; }
            forged.store.checked_expr_types[index].type_id = pool.intern_type(&mut forged.store.semantic, &Type::Result(ok, Box::new(variant_of("Other")))).unwrap();
            claims += 1;
        }
        assert!(claims > 0, "the error result claims the tested variant");
        assert_eq!(
            FullVerifier::verify(&forged).unwrap_err().message,
            "ground producer value disagrees with its checked contract",
        );

        let mut inverted = program.clone();
        let arms = range.filter(|&instruction| program.store.tags[instruction] == FullTag::ExprBool).collect::<Vec<_>>();
        assert_eq!(arms.len(), 2, "one arm accepts the variant and the other refuses it");
        inverted.store.data.swap(arms[0], arms[1]);
        assert_eq!(FullVerifier::verify(&inverted).unwrap_err().message, refusal, "{function}: a refused pattern does not name the variant");
    }
}

const TESTED_ERROR_DRIVER_VAR: &str = "error BuildError = Missing(message: Str) : NotFound\n\
pure dynamic_failure() -> Any { BuildError.Missing(message: \"absent\") }\n\
pure seen(failure: Error) -> Str { \"seen\" }\n\
var failure = dynamic_failure()\n\
if failure is NotFound {\n  assert seen(failure) == \"seen\"\n}\n\
failure = 1\n";

const TESTED_ERROR_DRIVER_VAR_LOOP: &str = "error BuildError = Missing(message: Str) : NotFound\n\
pure dynamic_failure() -> Any { BuildError.Missing(message: \"absent\") }\n\
pure seen(failure: Error) -> Str { \"seen\" }\n\
var failure = dynamic_failure()\n\
var rounds = 0\n\
while rounds < 2 {\n  if failure is NotFound {\n    assert seen(failure) == \"seen\"\n  }\n  failure = dynamic_failure()\n  rounds += 1\n}\n";

#[test]
fn type_tested_error_of_a_driver_var_reaches_an_error_parameter() {
    FullVerifier::verify(&checked_program("tested-error-driver-var.xsh", TESTED_ERROR_DRIVER_VAR)).unwrap();
    FullVerifier::verify(&checked_program("tested-error-driver-var-loop.xsh", TESTED_ERROR_DRIVER_VAR_LOOP)).unwrap();
}

#[test]
fn type_tested_error_of_a_driver_var_reaches_only_the_error_types_it_satisfies() {
    let program = checked_program("tested-error-driver-var-forged.xsh", TESTED_ERROR_DRIVER_VAR);
    FullVerifier::verify(&program).unwrap();
    let _symbols = program.symbol_owner().enter();
    let owner = function_index(&program, "seen");
    for forged_parameter in [Type::Str, Type::Int, Type::ErrorFacet(Name::intern("Unrelated")), Type::ErrorFamily(Name::intern("Unrelated"))] {
        let forged = reissued(&program, owner, |callable| callable.params[0].ty = forged_parameter.clone());
        assert_eq!(
            FullVerifier::verify(&forged).unwrap_err().message,
            "ground producer value disagrees with its checked contract",
            "{forged_parameter:?}",
        );
    }
}

const TESTED_ERROR_DRIVER_VAR_REWRITTEN_AFTER_USE: &str = "error BuildError = Missing(message: Str) : NotFound\n\
pure dynamic_failure() -> Any { BuildError.Missing(message: \"absent\") }\n\
pure seen(failure: Error) -> Str { \"seen\" }\n\
var failure = dynamic_failure()\n\
if failure is NotFound {\n  assert seen(failure) == \"seen\"\n  failure = 1\n}\n";

#[test]
fn a_driver_var_rewritten_before_its_use_loses_its_type_test_narrowing() {
    let program = checked_program("tested-error-driver-var-rewrite.xsh", TESTED_ERROR_DRIVER_VAR_REWRITTEN_AFTER_USE);
    FullVerifier::verify(&program).unwrap();
    let assertion = program.store.tags.iter().position(|tag| *tag == FullTag::StmtAssert).expect("the branch asserts");
    let write = program.store.tags.iter().position(|tag| format!("{tag:?}").starts_with("StmtAssign")).expect("the branch rewrites the var");
    let block = program.store.blocks.iter().find(|block| {
        let Some(words) = block.instructions.bounds(program.store.extra.len()) else { return false };
        block.flags & BLOCK_STATEMENTS != 0 && program.store.extra[words.start + 1..words.end].contains(&(assertion as u32))
    }).expect("the assertion sits in a statement block");
    let words = block.instructions.bounds(program.store.extra.len()).unwrap();
    let position = |instruction: usize| (words.start + 1..words.end).find(|&at| program.store.extra[at] == instruction as u32).expect("the statement is in the block");
    let mut forged = program.clone();
    forged.store.extra.swap(position(assertion), position(write));
    assert_eq!(
        FullVerifier::verify(&forged).unwrap_err().message,
        "ground producer value disagrees with its checked contract",
    );
}

const TESTED_ERROR_VARIANT: &str = "error BuildError = Missing(message: Str) : NotFound\n\
pure variant_seen(failure: BuildError) -> Str { \"seen\" }\n\
pure error_seen(failure: Error) -> Str { \"seen\" }\n\
pure describe(value: Any) -> Str { if value is BuildError.Missing { variant_seen(value) + error_seen(value) } else { \"other\" } }\n\
assert describe(BuildError.Missing(message: \"absent\")) == \"seenseen\"\n";

const TESTED_ERROR_VARIANT_DRIVER_VAR: &str = "error BuildError = Missing(message: Str) : NotFound\n\
pure dynamic_failure() -> Any { BuildError.Missing(message: \"absent\") }\n\
pure variant_seen(failure: BuildError) -> Str { \"seen\" }\n\
var failure = dynamic_failure()\n\
if failure is BuildError.Missing {\n  assert variant_seen(failure) == \"seen\"\n}\n";

#[test]
fn type_tested_error_variant_reaches_family_and_error_parameters() {
    FullVerifier::verify(&checked_program("tested-error-variant.xsh", TESTED_ERROR_VARIANT)).unwrap();
    FullVerifier::verify(&checked_program("tested-error-variant-driver-var.xsh", TESTED_ERROR_VARIANT_DRIVER_VAR)).unwrap();
}

#[test]
fn type_tested_error_variant_reaches_only_the_error_types_it_satisfies() {
    let program = checked_program("tested-error-variant-forged.xsh", TESTED_ERROR_VARIANT);
    FullVerifier::verify(&program).unwrap();
    let _symbols = program.symbol_owner().enter();
    for (callee, forged_parameters) in [
        ("variant_seen", vec![Type::Str, Type::Int, Type::ErrorFamily(Name::intern("Unrelated")), Type::ErrorFacet(Name::intern("Unrelated")),
            Type::ErrorVariant { family: Name::intern("BuildError"), variant: Name::intern("Unrelated") }]),
        ("error_seen", vec![Type::Str, Type::Int, Type::ErrorFacet(Name::intern("Unrelated")),
            Type::ErrorVariant { family: Name::intern("BuildError"), variant: Name::intern("Unrelated") }]),
    ] {
        let owner = function_index(&program, callee);
        for forged_parameter in forged_parameters {
            let forged = reissued(&program, owner, |callable| callable.params[0].ty = forged_parameter.clone());
            assert_eq!(
                FullVerifier::verify(&forged).unwrap_err().message,
                "ground producer value disagrees with its checked contract",
                "{callee}: {forged_parameter:?}",
            );
        }
    }
}

const DYNAMIC_SUCCESS_PAYLOAD: &str = "proc rows(fail: Bool) [error] -> Result[List[Any]] {\n  if fail { error.fail(\"failed\")? }\n  Ok([7])\n}\n\
assert rows(false) is Ok(_)\n";

const STORED_SUCCESS_PAYLOAD: &str = "pure wrap(xs: List[Int]) -> Result[List[Int]] { Ok(xs) }\n\
assert wrap([7]) is Ok(_)\n";

const DYNAMIC_SUCCESS_BRANCHES: &str = "proc rows(fail: Bool) -> Result[List[Any]] {\n  match fail { true => Ok([7]), false => Ok([8, 9]) }\n}\n\
assert rows(false) is Ok(_)\n";

#[test]
fn dynamic_success_constructor_is_proved_by_its_payload() {
    for (name, source) in [
        ("dynamic-success-payload.xsh", DYNAMIC_SUCCESS_PAYLOAD),
        ("dynamic-success-branches.xsh", DYNAMIC_SUCCESS_BRANCHES),
    ] {
        let program = checked_program(name, source);
        FullVerifier::verify(&program).unwrap();
        let _symbols = program.symbol_owner().enter();
        let owner = function_index(&program, "rows");
        let forged = reissued(&program, owner, |callable| {
            *callable.return_ty = Type::Result(Box::new(Type::List(Box::new(Type::Str))), Box::new(Type::Error));
        });
        assert_eq!(
            FullVerifier::verify(&forged).unwrap_err().message,
            "ground producer value disagrees with its checked contract",
            "{name}",
        );
    }
}

#[test]
fn dynamic_success_constructor_carries_its_checked_type() {
    for (name, source) in [
        ("dynamic-success-payload.xsh", DYNAMIC_SUCCESS_PAYLOAD),
        ("dynamic-success-branches.xsh", DYNAMIC_SUCCESS_BRANCHES),
    ] {
        let program = checked_program(name, source);
        FullVerifier::verify(&program).unwrap();
        let _symbols = program.symbol_owner().enter();
        let range = program.store.function_instruction_range(function_index(&program, "rows")).unwrap();
        let constructor = |fact: &FullCheckedExprType| {
            fact.is_contract() && range.contains(&(fact.instruction as usize)) && program.store.tags[fact.instruction as usize] == FullTag::ExprOk
        };
        let constructors = range.clone().filter(|&instruction| program.store.tags[instruction] == FullTag::ExprOk).count();
        assert_eq!(program.store.checked_expr_types.iter().filter(|fact| constructor(fact)).count(), constructors, "{name}");
        let mut forged = program.clone();
        forged.store.checked_expr_types.retain(|fact| !constructor(fact));
        assert_eq!(refusal(&forged), "ground producer value disagrees with its checked contract", "{name}");
    }
}

#[test]
fn uncontracted_success_constructor_keeps_its_stored_payload_type() {
    let program = checked_program("stored-success-payload.xsh", STORED_SUCCESS_PAYLOAD);
    FullVerifier::verify(&program).unwrap();
    let _symbols = program.symbol_owner().enter();
    let owner = function_index(&program, "wrap");
    let constructor = instruction_with_tag(&program, owner, FullTag::ExprOk, 0);
    let mut forged = reissued(&program, owner, |callable| {
        *callable.return_ty = Type::Result(Box::new(Type::List(Box::new(Type::Any))), Box::new(Type::Error));
    });
    assert!(forged.store.checked_expr_types.iter().any(|fact| fact.instruction as usize == constructor));
    forged.store.checked_expr_types.retain(|fact| fact.instruction as usize != constructor);
    assert_eq!(
        FullVerifier::verify(&forged).unwrap_err().message,
        "ground producer value disagrees with its checked contract",
    );
}

const DRIVER_EARLY_EXIT_OPTIONAL: &str = "var label: Str? = null\n\
label = \"kept\"\n\
var other: Str? = \"spare\"\n\
if label == null {\n  exit 2\n}\n\
let shown = label ?? \"none\"\n\
assert shown.trim() == \"kept\"\n\
assert other != null\n";

fn driver_guard_comparison(program: &FullProgram) -> (usize, usize) {
    let comparison = program.store.tags.iter().position(|tag| *tag == FullTag::BoolLiteralCompareSlot).expect("the guard compares a slot with null");
    (comparison, program.store.data[comparison].range().bounds(program.store.extra.len()).unwrap().start)
}

#[test]
fn a_driver_optional_read_after_an_early_exit_step_needs_the_guard_to_prove_non_null() {
    let program = checked_program("driver-early-exit-optional.xsh", DRIVER_EARLY_EXIT_OPTIONAL);
    FullVerifier::verify(&program).unwrap();
    let (_, op) = driver_guard_comparison(&program);
    let not_equal = program.store.binary_ops.iter().position(|operation| *operation == crate::syntax::node::BinaryOp::Ne).unwrap();
    assert_ne!(program.store.extra[op] as usize, not_equal);
    let mut flipped = program.clone();
    flipped.store.extra[op] = not_equal as u32;
    assert_eq!(
        FullVerifier::verify(&flipped).unwrap_err().message,
        "checked optional field receiver has no non-null branch proof",
    );
}

#[test]
fn a_driver_optional_read_after_an_early_exit_step_needs_the_guard_to_test_its_slot() {
    let program = checked_program("driver-early-exit-slot.xsh", DRIVER_EARLY_EXIT_OPTIONAL);
    FullVerifier::verify(&program).unwrap();
    let (_, op) = driver_guard_comparison(&program);
    let guarded = program.store.extra[op + 1];
    let other = program.store.driver_slots.iter().filter(|slot| slot.slot != guarded).map(|slot| slot.slot).max().expect("the program declares another slot");
    let mut forged = program.clone();
    forged.store.extra[op + 1] = other;
    assert!(FullVerifier::verify(&forged).is_err());
}

const DRIVER_EARLY_EXIT_THEN_BLOCK_READ: &str = "var label: Str? = \"kept\"\n\
if label == null {\n  exit 2\n}\n\
let held = {\n  let shown = label.upper()\n  label = \"again\"\n  shown\n}\n\
assert held == \"KEPT\"\n";

#[test]
fn a_driver_optional_read_after_a_writer_in_its_root_block_loses_the_early_exit_narrowing() {
    let program = checked_program("driver-early-exit-block-writer.xsh", DRIVER_EARLY_EXIT_THEN_BLOCK_READ);
    FullVerifier::verify(&program).unwrap();
    let write = program.store.tags.iter().position(|tag| format!("{tag:?}").starts_with("StmtAssign")).expect("the block rewrites the var");
    let block = program.store.blocks.iter().find(|block| {
        let Some(words) = block.instructions.bounds(program.store.extra.len()) else { return false };
        block.flags & BLOCK_STATEMENTS != 0 && program.store.extra[words.start + 1..words.end].contains(&(write as u32))
    }).expect("the writer sits in a statement block");
    let words = block.instructions.bounds(program.store.extra.len()).unwrap();
    let position = |instruction: usize| (words.start + 1..words.end).find(|&at| program.store.extra[at] == instruction as u32).expect("the statement is in the block");
    let read = (words.start + 1..words.end).find(|&at| program.store.extra[at] != write as u32).expect("the block reads the var before writing it");
    assert!(read < position(write));
    let mut forged = program.clone();
    forged.store.extra.swap(read, position(write));
    assert_eq!(
        FullVerifier::verify(&forged).unwrap_err().message,
        "checked optional field receiver has no non-null branch proof",
    );
}

const DYNAMIC_CONTAINER_NARROWING: &str = "pure pick(flag: Bool) -> Any { if flag { [\"a\"] } else { 2 } }\n\
pure size(flag: Bool) -> Int {\n\
  var total = 0\n\
  for _ in range(1) {\n\
    let doc = pick(flag)\n\
    if doc is List[Any] { total += doc.len() } else if doc is Map[Any] { total += doc.len() }\n\
  }\n\
  total\n\
}\n\
assert size(true) == 1\n";

#[test]
fn dynamic_container_narrowing_needs_a_bare_binding_read_as_any() {
    let program = checked_program("dynamic-container-narrowing.xsh", DYNAMIC_CONTAINER_NARROWING);
    FullVerifier::verify(&program).unwrap();
    let owner = function_index(&program, "pick");
    for forged_return in [
        Type::Union(vec![Type::List(Box::new(Type::Str)), Type::Int]),
        Type::Union(vec![Type::Map(Box::new(Type::Str), Box::new(Type::Str)), Type::List(Box::new(Type::Str)), Type::Int]),
    ] {
        let forged = reissued(&program, owner, |callable| *callable.return_ty = forged_return.clone());
        assert_eq!(
            FullVerifier::verify(&forged).unwrap_err().message,
            "ground method has no registered parameter contract",
            "{forged_return:?}",
        );
    }
}

const BLOCK_LOCAL_RESULT_RETRY: &str = "pure transient(e: Error) -> Bool { e.message == \"busy\" }\n\
pure fetch(n: Int) -> Result[Int] { Ok(n) }\n\
if true {\n\
  var result = fetch(1)\n\
  match result {\n\
    Err(e) => { if transient(e) { result = fetch(2) } }\n\
    else => {}\n\
  }\n\
}\n";

#[test]
fn a_block_local_checked_type_is_only_a_hypothesis_its_writers_prove() {
    let program = checked_program("block-local-result-retry.xsh", BLOCK_LOCAL_RESULT_RETRY);
    FullVerifier::verify(&program).unwrap();
    let stored = Type::Result(Box::new(Type::Int), Box::new(Type::Error));
    let forged_type = Type::Result(Box::new(Type::Str), Box::new(Type::Error));
    let mut forged = program.clone();
    let mut pool = SemanticPoolBuilder::default();
    let forged_id = pool.intern_type(&mut forged.store.semantic, &forged_type).unwrap();
    let mut rewritten = 0;
    for slot in 0..forged.store.driver_slots.len() {
        let binding = forged.store.driver_slots[slot];
        if binding.flags & DRIVER_SLOT_TEMPORARY != 0 && program.store.semantic.to_type(binding.type_id).unwrap() == stored {
            forged.store.driver_slots[slot].type_id = forged_id;
            rewritten += 1;
        }
    }
    assert_eq!(rewritten, 1);
    assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, "ground producer value disagrees with its checked contract");
}

const MATCH_STATEMENT_GENERIC_ARGUMENT: &str = "pure identity(value) { value }\n\
pure fetch() -> Result[Int] { Ok(2) }\n\
if true {\n\
  match fetch() {\n\
    Ok(v) => print f\"{identity(v)}\"\n\
    Err(e) => print $e.message\n\
  }\n\
}\n";

#[test]
fn a_driver_match_statement_binding_reaches_a_generic_call_only_through_its_pattern() {
    let program = checked_program("match-statement-generic-argument.xsh", MATCH_STATEMENT_GENERIC_ARGUMENT);
    FullVerifier::verify(&program).unwrap();
    let patterns = program.store.patterns.iter().enumerate()
        .filter_map(|(index, tag)| (*tag == FullPatternTag::ResultOk).then_some(index))
        .collect::<Vec<_>>();
    let [pattern] = patterns.as_slice() else { panic!("one success pattern: {patterns:?}") };
    let mut forged = program.clone();
    forged.store.patterns[*pattern] = FullPatternTag::ResultErr;
    assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, "generic call argument does not match its checked parameter slot");
}

const DRIVER_MATCH: &str = "error Fetch = Busy
pure fetch(n: Int) -> Result[Str, Error] {
  if n < 1 { Err(Fetch.Busy(\"busy\")) } else { Ok(\"ready\") }
}
if true {
  match fetch(0) {
    Ok(v) => print f\"{v}\"
    Err(e) => print $e.message
  }
}
";

fn only(program: &FullProgram, tag: FullTag) -> usize {
    let sites = (0..program.store.tags.len()).filter(|&site| program.store.tags[site] == tag).collect::<Vec<_>>();
    let [site] = sites.as_slice() else { panic!("one {tag:?}: {sites:?}") };
    *site
}

fn first_word(program: &FullProgram, instruction: usize) -> usize {
    program.store.data[instruction].range().start as usize
}

fn refusal(forged: &FullProgram) -> String {
    FullVerifier::verify(forged).expect_err("the forged program is refused").message.clone()
}

#[test]
fn a_driver_match_binding_has_the_type_its_pattern_projects() {
    let program = checked_program("driver-match-binding.xsh", DRIVER_MATCH);
    FullVerifier::verify(&program).unwrap();
    for (from, to) in [(FullPatternTag::ResultErr, FullPatternTag::ResultOk), (FullPatternTag::ResultOk, FullPatternTag::ResultErr)] {
        let pattern = program.store.patterns.iter().position(|tag| *tag == from).unwrap();
        let mut forged = program.clone();
        forged.store.patterns[pattern] = to;
        assert_eq!(refusal(&forged), "driver pattern binding disagrees with the type of its slot");
    }
}

#[test]
fn driver_reads_accept_only_the_slot_types_they_consume() {
    let program = checked_program("driver-slot-consumers.xsh", "error Fetch = Busy
pure fetch(n: Int) -> Result[Str, Error] {
  if n < 1 { Err(Fetch.Busy(\"busy\")) } else { Ok(\"ready\") }
}
let count = 3
let held = [1, 2]
if true {
  match fetch(0) {
    Ok(v) => print f\"{v} {count}\"
    Err(e) => print f\"{e.message} {held.len()}\"
  }
}
");
    FullVerifier::verify(&program).unwrap();
    let step = program.store.driver_steps.iter().find(|step| step.tag == FullDriverTag::Stmt).unwrap();
    let step_params = (step.instruction_start as usize..program.store.tags.len())
        .filter(|&site| program.store.tags[site] == FullTag::ExprParam).collect::<Vec<_>>();
    let slot = |param: usize| program.store.extra[first_word(&program, param)];
    let caught = program.store.extra[first_word(&program, only(&program, FullTag::ExprField))] as usize;
    let held = program.store.extra[first_word(&program, only(&program, FullTag::ExprMethod))] as usize;
    let declared = |param: usize| program.store.driver_slots[step.slots.bounds(program.store.driver_slots.len()).unwrap()].iter()
        .find(|row| row.slot == slot(param)).map(|row| program.store.semantic.to_type(row.type_id).unwrap());
    let shown = |ty: Type| *step_params.iter().find(|&&param| declared(param) == Some(ty.clone())).unwrap();
    let (value, count) = (shown(Type::Str), shown(Type::Int));
    let outside = "driver pattern binding is read outside the arms that bind it";
    let no_field = "driver field read is absent from its slot type";
    let no_text = "driver interpolation or print reads a slot whose type has no text";
    for (read, from, expected) in [
        (caught, value, outside), (caught, count, no_field), (caught, held, no_field),
        (value, caught, outside), (value, held, no_text), (count, held, no_text), (count, caught, outside),
    ] {
        let mut forged = program.clone();
        forged.store.extra[first_word(&program, read)] = slot(from);
        assert_eq!(refusal(&forged), expected, "read {read} of the slot of {from}");
    }
}

#[test]
fn a_payload_is_read_from_its_own_program_under_any_execution() {
    let held = checked_program("payload-store.xsh", "let greeting = \"held\"\n");
    let other = checked_program("payload-store.xsh", "let farewell = \"other\"\n");
    let literal = only(&held, FullTag::ExprStr) as u32;
    let (step, foreign_step) = (held.driver_step_view(0).unwrap(), other.driver_step_view(0).unwrap());
    let (execution, foreign) = (step.execution().unwrap(), foreign_step.execution().unwrap());

    let (tag, payload) = execution.instruction_id(literal).unwrap();
    let schema::ExprView::Str(text) = schema::ExprView::decode(&foreign, tag, payload).unwrap() else { panic!("string literal") };
    assert_eq!(text, "held");
    let schema::DriverPayloadView::Let { target, .. } = step.decode_payload(&foreign, step.payload().unwrap()).unwrap() else { panic!("let step") };
    assert_eq!(target.as_str(), "greeting");

    let unproved = FullPayload { store: &held.store, cursor: FullCursor::new(&[u32::MAX]) };
    assert!(schema::ExprView::decode(&execution, FullTag::ExprStr, unproved).is_err(), "a payload no proof covers stays checked");
}

const RECURSIVE_STEP: &str = "enum Step { Next(pure(x: Int) -> Step), Done }
pure stop(x: Int) -> Step { Done }
pure middle(x: Int) -> Step { Next(stop) }
pure wrong(x: Int) -> Int { x }
pure text(x: Str) -> Step { Done }
pure depth(cur: Step) -> Int {
  match cur {
    Next(f) => 1 + depth(f(1))
    Done => 0
  }
}
assert depth(Next(middle)) == 2
assert wrong(1) == 1
assert depth(text(\"\")) == 0
";

#[test]
fn a_recursive_callable_result_refuses_a_cycle_whose_producer_breaks_its_declaration() {
    let mut program = checked_program("recursive-step.xsh", RECURSIVE_STEP);
    let references = (0..program.store.tags.len()).filter(|&site| program.store.tags[site] == FullTag::ExprFunctionRef).collect::<Vec<_>>();
    assert_eq!(references.len(), 2, "one producer outside the cycle and one inside it");
    program.store.in_place.take();
    program.store.checked_expr_types.retain(|fact| fact.is_contract() && !references.contains(&(fact.instruction as usize)));
    FullVerifier::verify(&program).unwrap();
    program.store.in_place.take();
    for &reference in &references {
        let forge = |other| {
            let mut forged = program.clone();
            forged.store.extra[first_word(&program, reference) + 1] = owned_field_symbol(&program, other);
            refusal(&forged)
        };
        assert_eq!(forge("wrong"), "ground callable has no resolved lexical function identity for ExprInt");
        assert_eq!(forge("text"), "ground producer value disagrees with its checked contract");
    }
    let reissue = |target| refusal(&reissued(&program, function_index(&program, target), |callable| *callable.return_ty = Type::Int));
    assert_eq!([reissue("stop"), reissue("middle")], ["ground callable producer disagrees with its executable signature"; 2]);
}

#[test]
fn a_recursive_callable_payload_needs_no_function_in_the_program_that_only_declares_it() {
    for (name, result, tail) in [("flat-payload.xsh", "Int", "f(1)"), ("recursive-payload.xsh", "Step", "depth(f(1))")] {
        let source = format!("enum Step {{ Next(pure(x: Int) -> {result}), Done }}
pure depth(cur: Step) -> Int {{
  match cur {{
    Next(f) => {tail}
    Done => 0
  }}
}}
assert depth(Done) == 0
");
        FullVerifier::verify(&checked_program(name, &source)).unwrap();
    }
}

const NARROWED_PROC_FIELD: &str = "type Watcher = proc(since: Str) [error] -> Result[Int, Error]\n\
type Registry = {watch: Watcher?, offered: Map[Any]}\n\
proc tick(since: Str) -> Result[Int, Error] { Ok(7) }\n\
pure offers(registry: Registry) -> Int { registry.offered.len() }\n\
var shared = Registry(watch: tick, offered: {})\n\
proc wipe() { shared = Registry(watch: null, offered: {}) }\n";

fn narrowed_proc_field_program(name: &str, body: &str) -> FullProgram {
    let program = checked_program(name, &format!("{NARROWED_PROC_FIELD}{body}"));
    FullVerifier::verify(&program).unwrap();
    program
}

fn body_statement_words(program: &FullProgram, owner: usize) -> Vec<usize> {
    let body = IrBlockId::from_raw(program.store.functions[owner].body).unwrap();
    let words = program.store.blocks[body.index()].instructions.bounds(program.store.extra.len()).unwrap();
    (words.start + 1..words.end).collect()
}

fn swap_body_statements(program: &FullProgram, owner: usize, first: usize, second: usize) -> String {
    let words = body_statement_words(program, owner);
    let mut forged = program.clone();
    forged.store.extra.swap(words[first], words[second]);
    FullVerifier::verify(&forged).unwrap_err().message.clone()
}

const NARROWED_READ_REFUSED: &str = "checked expression fact disagrees with its structural producer";

#[test]
fn a_proc_field_read_after_an_early_exit_needs_the_record_unchanged_in_between() {
    let program = narrowed_proc_field_program("early-exit-writer.xsh", "proc go(first: Registry) [error] -> Result[Int, Error] {\n\
  var registry = first\n\
  if registry.watch == null { return Ok(9) }\n\
  let offered = offers(registry)\n\
  registry = first\n\
  Ok(offered)\n\
}\nassert go(shared)? == 0\n");
    let owner = function_index(&program, "go");
    assert_eq!(swap_body_statements(&program, owner, 2, 3), NARROWED_READ_REFUSED);
    assert_eq!(swap_body_statements(&program, owner, 1, 2), NARROWED_READ_REFUSED);
}

#[test]
fn a_proc_field_read_after_an_early_exit_needs_no_call_that_could_rewrite_the_record() {
    let program = narrowed_proc_field_program("early-exit-call.xsh", "proc go() [error] -> Result[Int, Error] {\n\
  if shared.watch == null { return Ok(9) }\n\
  let offered = offers(shared)\n\
  wipe()\n\
  Ok(offered)\n\
}\nassert go()? == 0\n");
    let owner = function_index(&program, "go");
    assert_eq!(swap_body_statements(&program, owner, 1, 2), NARROWED_READ_REFUSED);
}

#[test]
fn a_proc_field_read_after_an_early_exit_needs_an_arm_that_cannot_complete() {
    let program = narrowed_proc_field_program("early-exit-arm.xsh", "proc go(registry: Registry, stop: Bool) [error] -> Result[Int, Error] {\n\
  if stop { let unused = 1 }\n\
  if registry.watch == null { return Ok(9) }\n\
  Ok(offers(registry))\n\
}\nassert go(shared, false)? == 0\n");
    let owner = function_index(&program, "go");
    let word_of = |statement: usize| program.store.blocks.iter().find_map(|block| {
        if block.flags & BLOCK_STATEMENTS == 0 { return None; }
        let words = block.instructions.bounds(program.store.extra.len())?;
        (words.start + 1..words.end).find(|&word| program.store.extra[word] as usize == statement)
    }).expect("the statement sits in a block");
    let exit = word_of(instruction_with_tag(&program, owner, FullTag::StmtReturn, 0));
    let unused = program.store.function_instruction_range(owner).unwrap()
        .find(|&instruction| matches!(program.store.tags[instruction], FullTag::StmtLet | FullTag::StmtLetInt))
        .expect("the other arm declares a local");
    let mut forged = program.clone();
    forged.store.extra.swap(exit, word_of(unused));
    assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, NARROWED_READ_REFUSED);
}

#[test]
fn a_proc_field_read_in_a_pipeline_stage_needs_every_stage_to_leave_the_record_unchanged() {
    let pipeline = "[1, 2] |> map { |i| offers(registry) + i } |> each { |i| other = second }";
    for (name, body) in [
        ("pipeline-stage-writer.xsh", format!("if registry.watch != null {{ {pipeline} }}")),
        ("guard-around-loop.xsh", format!("if registry.watch != null {{ for n in [1, 2] {{ {pipeline} }} }}")),
        ("guard-inside-loop.xsh", format!("for n in [1, 2] {{ if registry.watch != null {{ {pipeline} }} }}")),
    ] {
        let program = narrowed_proc_field_program(name, &format!("proc go(registry: Registry, second: Registry) -> Int {{\n\
  var other = second\n\
  {body}\n\
  offers(other)\n\
}}\nassert go(shared, shared) == 0\n"));
        let owner = function_index(&program, "go");
        let assignment = instruction_with_tag(&program, owner, FullTag::StmtAssign, 0);
        let slot = program.store.data[assignment].range().bounds(program.store.extra.len()).unwrap().start;
        let registry = 0;
        assert_ne!(program.store.extra[slot], registry);
        let mut forged = program.clone();
        forged.store.extra[slot] = registry;
        assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, NARROWED_READ_REFUSED, "{name}");
    }
}

#[test]
fn a_pipeline_input_cannot_prove_the_slot_its_own_result_declares() {
    let program = checked_program("own-slot-input.xsh", "pure identity(value) { value }\n\
for k in [0, 1] { let m = k |> identity(_); print f\"{m + 1}\" }\n");
    FullVerifier::verify(&program).unwrap();
    let driver = (0..program.store.driver_steps.len())
        .map(|step| program.store.driver_instruction_range(step).unwrap())
        .find(|range| program.store.tags[range.clone()].contains(&FullTag::StmtFor))
        .expect("the loop is a driver step");
    let words = |tag| driver.clone().filter(|&site| program.store.tags[site] == tag)
        .map(|site| program.store.data[site].range().bounds(program.store.extra.len()).unwrap().start).collect::<Vec<_>>();
    let item = program.store.extra[words(FullTag::StmtFor)[0]];
    let own = program.store.extra[words(FullTag::StmtLet)[0]];
    let reads = words(FullTag::ExprParam).into_iter().filter(|&word| program.store.extra[word] == item).collect::<Vec<_>>();
    let [input] = reads.as_slice() else { panic!("the pipeline reads the loop item once: {reads:?}") };
    let mut forged = program.clone();
    forged.store.in_place.take();
    forged.store.extra[*input] = own;
    assert_eq!(refusal(&forged), "local slot type depends on its own initializer");
}

#[test]
fn null_fallback_is_optional_in_the_verified_contract() {
    let program = checked_program(
        "null-fallback.xsh",
        "pure port(ports: Map[Int], name: Str) -> Int? { ports.get(name) ?? null }\n\
         let ports: Map[Int] = {web: 80}\n\
         assert port(ports, \"web\") == 80\n",
    );
    FullVerifier::verify(&program).unwrap();
    let owner = function_index(&program, "port");
    let forged = reissued(&program, owner, |callable| *callable.return_ty = Type::Int);
    assert!(FullVerifier::verify(&forged).is_err());
}

#[test]
fn a_value_loop_has_no_bare_exit() {
    let program = checked_program(
        "value-loop-exit.xsh",
        "pure search(limit: Int) -> Int { let found: Int = loop { if limit > 3 { continue }; break 7 }; found }\n\
         assert search(1) == 7\n",
    );
    FullVerifier::verify(&program).unwrap();
    let owner = function_index(&program, "search");
    let mut forged = program.clone();
    forged.store.in_place.take();
    forged.store.tags[instruction_with_tag(&program, owner, FullTag::StmtContinue, 0)] = FullTag::StmtBreak;
    assert_eq!(refusal(&forged), "ground value loop has a bare exit incompatible with its result");
}

#[test]
fn a_temporary_slot_that_holds_a_module_agrees_with_its_writer() {
    let mut accepted = Vec::new();
    for (name, boxed, other) in [
        ("boxed-module.xsh", "let box = {m: a}", "let other = {m: xm}"),
        ("boxed-module-variable.xsh", "var box = {m: a}\n  box = {m: a}", "let other = {m: xm}"),
        ("boxed-module-list.xsh", "let box = [{m: a}]", "let other = [{m: xm}]"),
        ("boxed-module-map.xsh", "let box = {[\"m\"]: a}", "let other = {[\"m\"]: xm}"),
        ("boxed-module-item.xsh", "for box in [{m: a}] {}", "for other in [{m: xm}] {}"),
        ("boxed-module-stage.xsh", "[{m: a}] |> each { |box| }", "[{m: xm}] |> each { |other| }"),
    ] {
        let program = checked_program(name, &format!("type A = module {{\n  export pure plain(n: Int) -> Int\n}}\n\
            type X = module {{\n  export pure plain(n: Int) -> Str\n}}\ntype BoxA = {{m: A}}\ntype BoxX = {{m: X}}\n\
            let a = module.load(Path(args[0]))?.require(A)?\nlet xm = module.load(Path(args[1]))?.require(X)?\n\
            if args.len() == 2 {{\n  {boxed}\n  {other}\n}}\n"));
        FullVerifier::verify(&program).unwrap_or_else(|error| panic!("{name}: {}", error.message));
        let _symbols = program.symbol_owner().enter();
        let boxes = program.store.driver_slots.iter().enumerate()
            .filter(|(_, slot)| slot.flags & DRIVER_SLOT_TEMPORARY != 0
                && program.store.semantic.to_type(slot.type_id).unwrap().reaches_module_callable_export())
            .map(|(index, slot)| (index, slot.type_id)).collect::<Vec<_>>();
        let &(held, first) = boxes.first().unwrap_or_else(|| panic!("{name} has a boxed module"));
        let foreign = boxes.iter().find(|(_, ty)| *ty != first).unwrap_or_else(|| panic!("{name} has two contracts")).1;
        let mut forged = program.clone();
        forged.store.driver_slots[held].type_id = foreign;
        if FullVerifier::verify(&forged).is_ok() { accepted.push(name); }
    }
    assert!(accepted.is_empty(), "forged slot types pass: {accepted:?}");
}

#[test]
fn a_plain_slot_fact_describes_its_writer() {
    let source = "stream values(count: Int) -> Stream[Int] { for n in range(count) { yield n } }\n\
        proc held() -> Int { let produced = values(2); let words = [\"a\"]; words.len() }\n\
        if args.len() == 2 {\n  let produced = values(2)\n  let words = [\"a\"]\n  print ${words.len()}\n}\n\
        print ${held()}\n";
    let program = checked_program("plain-slot-facts.xsh", source);
    FullVerifier::verify(&program).unwrap();
    let _symbols = program.symbol_owner().enter();
    let slot = |wanted: fn(&Type) -> bool| program.store.driver_slots.iter().position(|slot| slot.flags & DRIVER_SLOT_TEMPORARY != 0
        && wanted(&program.store.semantic.to_type(slot.type_id).unwrap())).unwrap();
    let (produced, words) = (slot(|ty| matches!(ty, Type::Stream(_))), slot(|ty| matches!(ty, Type::List(_))));
    let mut forged = program.clone();
    forged.store.driver_slots[produced].type_id = program.store.driver_slots[words].type_id;
    assert_eq!(refusal(&forged), "local slot type fact disagrees with its writer");
    let owner = function_index(&program, "held");
    let facts = program.store.functions[owner].slot_type_facts.bounds(program.store.slot_type_facts.len()).unwrap();
    let fact = |wanted: fn(&Type) -> bool| facts.clone().find(|&fact| TypeId::from_raw(program.store.slot_type_facts[fact])
        .is_some_and(|ty| wanted(&program.store.semantic.to_type(ty).unwrap()))).unwrap();
    let mut forged = program.clone();
    forged.store.slot_type_facts[fact(|ty| matches!(ty, Type::Stream(_)))] = program.store.slot_type_facts[fact(|ty| matches!(ty, Type::List(_)))];
    assert_eq!(refusal(&forged), "local slot type fact disagrees with its writer");
}

#[test]
fn a_driver_local_is_written_only_inside_its_declaring_block() {
    let program = checked_program(
        "driver-local-scope.xsh",
        "if args.len() == 2 {\n  var outer = \"a\"\n  if args.len() == 2 {\n    var inner = \"b\"\n    inner = \"c\"\n    print $inner\n  }\n  outer = \"d\"\n  print $outer\n}\n",
    );
    FullVerifier::verify(&program).unwrap();
    let words = |tag: FullTag| program.store.tags.iter().enumerate().filter(|&(_, &found)| found == tag)
        .map(|(instruction, _)| program.store.data[instruction].range().bounds(program.store.extra.len()).unwrap().start).collect::<Vec<_>>();
    let lets = words(FullTag::StmtLet).into_iter().map(|word| program.store.extra[word]).collect::<BTreeSet<_>>();
    let assigns = words(FullTag::StmtAssign);
    assert_eq!((lets.len(), assigns.len()), (2, 2));
    let (outer, inner) = (*lets.first().unwrap(), *lets.last().unwrap());
    let site = assigns.into_iter().find(|&word| program.store.extra[word] == outer).unwrap();
    let mut forged = program.clone();
    forged.store.in_place.take();
    forged.store.extra[site] = inner;
    assert_eq!(refusal(&forged), "driver local is written outside its declaring block");
}

#[test]
fn every_block_of_a_driver_step_keeps_its_locals() {
    let program = checked_program(
        "driver-loop-scope.xsh",
        "for a in [1] {\n  var outer = \"a\"\n  for b in [2] {\n    var inner = \"b\"\n    inner = \"c\"\n    print $inner\n  }\n  outer = \"d\"\n  print $outer\n}\n",
    );
    FullVerifier::verify(&program).unwrap();
    let words = |tag: FullTag| program.store.tags.iter().enumerate().filter(|&(_, &found)| found == tag)
        .map(|(instruction, _)| program.store.data[instruction].range().bounds(program.store.extra.len()).unwrap().start).collect::<Vec<_>>();
    let lets = words(FullTag::StmtLet).into_iter().map(|word| program.store.extra[word]).collect::<BTreeSet<_>>();
    let assigns = words(FullTag::StmtAssign);
    assert_eq!((lets.len(), assigns.len()), (2, 2));
    let (outer, inner) = (*lets.first().unwrap(), *lets.last().unwrap());
    let site = assigns.into_iter().find(|&word| program.store.extra[word] == outer).unwrap();
    let mut forged = program.clone();
    forged.store.in_place.take();
    forged.store.extra[site] = inner;
    assert_eq!(refusal(&forged), "driver local is written outside its declaring block");
}

#[test]
fn a_path_literal_argument_fits_its_parameter_whether_or_not_the_result_is_read() {
    let mut accepted = Vec::new();
    for (name, source) in [
        ("read-result.xsh", "pure kept(file: RelPath) -> RelPath { file }\nassert kept(p\"relative\") == p\"other\"\n"),
        ("unread-binding.xsh", "pure kept(file: RelPath) -> RelPath { file }\nlet unread = kept(p\"relative\")\nassert args.len() == 0\n"),
        ("no-operation.xsh", "pure kept(file: RelPath) -> RelPath { file }\nlet unread = kept(p\"relative\")\n"),
        ("statement.xsh", "proc shown(file: RelPath) { print $file }\nshown(p\"relative\")\n"),
        ("beside-an-operation.xsh", "proc shown(file: RelPath) { print $file }\nshown(p\"relative\")\nassert args.len() == 0\n"),
        ("rest.xsh", "proc shown(...files: List[RelPath]) { print ${files.len()} }\nshown(p\"relative\")\n"),
        ("inside-body.xsh", "proc shown(file: RelPath) { print $file }\nproc outer() { shown(p\"relative\") }\nouter()\n"),
        ("inside-self-call.xsh", "proc shown(count: Int, file: RelPath) { print $file; shown(count, p\"relative\") }\n"),
    ] {
        let program = checked_program(name, source);
        FullVerifier::verify(&program).unwrap_or_else(|error| panic!("{name}: {}", error.message));
        let literal = (0..program.store.tags.len()).filter(|&instruction| program.store.tags[instruction] == FullTag::ExprPath)
            .map(|instruction| program.store.payload(program.store.data[instruction].range()).unwrap()[0])
            .map(|bytes| program.store.bytes[super::super::IrBytesId::from_raw(bytes).unwrap().index()])
            .find(|range| program.store.byte_data[range.start as usize..].starts_with(b"relative")).unwrap();
        let mut forged = program.clone();
        forged.store.byte_data[literal.start as usize] = b'/';
        if FullVerifier::verify(&forged).is_ok() { accepted.push(name); }
    }
    assert!(accepted.is_empty(), "forged arguments pass: {accepted:?}");
}

#[test]
#[ignore = "XSH-313: a writer whose type the verifier does not derive still passes"]
fn a_plain_slot_fact_never_describes_a_handle() {
    let program = checked_program("plain-handle-slots.xsh", "type Held = {child: ProcessHandle}\nproc opened() -> Result[ProcessHandle] { return spawn run true }\n\
        proc listed() -> Result[List[ProcessHandle]] { return [opened()?] }\n\
        proc held(flag: Bool, many: List[ProcessHandle], row: Held, named: Map[ProcessHandle]) -> Str {\n  let word = \"a\"\n  for n in [1, 2] {\n    if flag {\n\
              let spawned = spawn run true ?\n      let returned = opened()?\n      let indexed = many[0]\n      let field = row.child\n\
              let chosen = if n == 1 { many[1] } else { row.child }\n      let matched = match n { 1 => many[1], else => row.child }\n\
              let looked = named.get(\"a\")\n      let tried = try { opened()? }\n      let copy = spawned\n      for child in listed()? { let same = child }\n\
              let rows = [{child: many[0]}]\n    }\n  }\n  word\n}\n");
    FullVerifier::verify(&program).unwrap();
    let _symbols = program.symbol_owner().enter();
    let owner = function_index(&program, "held");
    let facts = program.store.functions[owner].slot_type_facts.bounds(program.store.slot_type_facts.len()).unwrap();
    let type_of = |fact: usize| TypeId::from_raw(program.store.slot_type_facts[fact]).map(|ty| program.store.semantic.to_type(ty).unwrap());
    let word = facts.clone().find(|&fact| type_of(fact) == Some(Type::Str)).unwrap();
    let handles = facts.clone().filter(|&fact| type_of(fact).is_some_and(|ty| format!("{ty:?}").contains("ProcessHandle"))).collect::<Vec<_>>();
    let accepted = handles.iter().filter(|&&fact| {
        let mut forged = program.clone();
        forged.store.in_place.take();
        forged.store.slot_type_facts[fact] = program.store.slot_type_facts[word];
        FullVerifier::verify(&forged).is_ok()
    }).map(|&fact| (fact - facts.start, type_of(fact))).collect::<Vec<_>>();
    assert!(accepted.is_empty() && handles.len() >= 12, "{} handle slots, accepted as text: {accepted:?}", handles.len());
}

const TESTED_READ_AS_OPTIONAL: &str = "type Port = Int range 1..=65535\n\
pure port() -> Port { 80 }\n\
pure returned(v: Any) -> Int? { if v is Int { v } else { null } }\n\
pure nothing(v: Any) -> Any { if v is null { v } else { 1 } }\n\
pure wanted(v: Int?) -> Int { v ?? 0 }\n\
pure rewritten(start: Any) -> Int {\n\
  var v = start\n\
  if v is Int {\n    assert wanted(v) == 1\n    v = \"text\"\n  }\n  0\n}\n\
assert rewritten(1) == 0\n\
assert port() == 80\n";

#[test]
fn a_type_tested_read_reaches_the_optional_of_the_tested_type_only() {
    let program = checked_program("tested-read-as-optional.xsh", TESTED_READ_AS_OPTIONAL);
    FullVerifier::verify(&program).unwrap();
    let _symbols = program.symbol_owner().enter();
    let optional = |ty: Type| Type::Optional(Box::new(ty));
    let port = *ground_signature(&program, function_index(&program, "port")).return_ty;
    assert!(matches!(port, Type::Validated(_)));
    for (function, forged) in [
        ("returned", optional(Type::Str)),
        ("returned", optional(Type::UInt)),
        ("returned", optional(port)),
        ("returned", optional(optional(Type::Int))),
        ("nothing", optional(Type::Int)),
    ] {
        let forged_program = reissued(&program, function_index(&program, function), |callable| *callable.return_ty = forged.clone());
        assert_eq!(refusal(&forged_program), "ground producer value disagrees with its checked contract", "{function} as {forged:?}");
    }
}

#[test]
fn a_type_tested_read_reaches_the_optional_only_where_the_test_holds() {
    let program = checked_program("tested-read-as-optional-moved.xsh", TESTED_READ_AS_OPTIONAL);
    FullVerifier::verify(&program).unwrap();

    let returned = program.store.function_instruction_range(function_index(&program, "returned")).unwrap();
    let answers = returned.filter(|&instruction| program.store.tags[instruction] == FullTag::ExprBool).collect::<Vec<_>>();
    assert_eq!(answers.len(), 2, "one arm accepts the type and the other refuses it");
    let mut outside = program.clone();
    outside.store.data.swap(answers[0], answers[1]);
    assert_eq!(refusal(&outside), "ground producer value disagrees with its checked contract");

    let rewritten = program.store.function_instruction_range(function_index(&program, "rewritten")).unwrap();
    let write = rewritten.clone().find(|&instruction| format!("{:?}", program.store.tags[instruction]).starts_with("StmtAssign")).expect("the branch rewrites the var");
    let words = program.store.blocks.iter().filter_map(|block| {
        let words = block.instructions.bounds(program.store.extra.len())?;
        (block.flags & BLOCK_STATEMENTS != 0 && words.len() == 3 && program.store.extra[words.end - 1] == write as u32).then_some(words)
    }).next().expect("the branch reads the var and then rewrites it");
    let mut moved = program.clone();
    moved.store.extra.swap(words.start + 1, words.start + 2);
    assert_eq!(refusal(&moved), "ground producer value disagrees with its checked contract");
}

const TESTED_UNION_AS_OPTIONAL: &str = "type Port = Int range 1..=65535\n\
pure port() -> Port { 80 }\n\
pure returned(v: Union[Int, Str]) -> Int? { if v is Int { v } else { null } }\n\
pure rest(v: Union[Int, Str, Bool]) -> Union[Int, Str]? { if v is Bool { null } else { v } }\n\
pure either() -> Union[Int, Bool]? { null }\n\
assert port() == 80\n";

#[test]
fn a_type_tested_union_read_reaches_the_optional_of_the_surviving_members_only() {
    let program = checked_program("tested-union-as-optional.xsh", TESTED_UNION_AS_OPTIONAL);
    FullVerifier::verify(&program).unwrap();
    let _symbols = program.symbol_owner().enter();
    let optional = |ty: Type| Type::Optional(Box::new(ty));
    let returns = |function: &str| *ground_signature(&program, function_index(&program, function)).return_ty;
    for (function, forged) in [
        ("returned", optional(Type::Str)),
        ("returned", optional(Type::UInt)),
        ("returned", optional(returns("port"))),
        ("returned", optional(optional(Type::Int))),
        ("rest", returns("either")),
    ] {
        let forged_program = reissued(&program, function_index(&program, function), |callable| *callable.return_ty = forged.clone());
        assert_eq!(refusal(&forged_program), "ground producer value disagrees with its checked contract", "{function} as {forged:?}");
    }

    let range = program.store.function_instruction_range(function_index(&program, "returned")).unwrap();
    let answers = range.filter(|&instruction| program.store.tags[instruction] == FullTag::ExprBool).collect::<Vec<_>>();
    assert_eq!(answers.len(), 2, "one arm accepts the type and the other refuses it");
    let mut outside = program.clone();
    outside.store.data.swap(answers[0], answers[1]);
    assert_eq!(refusal(&outside), "ground producer value disagrees with its checked contract");
}

const TESTED_READS_IN_A_GENERIC_BODY: &str = "type Row = {field: Any, count: Int?}\n\
pure any(v: Any, w) -> Int { let _ = w\n if v is Int { v } else { 0 } }\n\
pure member(v: Union[Int, Str], w) -> Int { let _ = w\n if v is Int { v } else { 0 } }\n\
pure field(r: Row, w) -> Int { let _ = w\n if r.field is Int and r.count != null { r.field + r.count } else { 0 } }\n\
proc rewritten(start: Any, w) [error] -> Int {\n  let _ = w\n  var v = start\n  if v is Int {\n    assert v == 1\n    v = \"text\"\n  }\n  0\n}\n\
assert any(1, 1) == 1\n\
assert member(1, 1) == 1\n\
assert field({field: 1, count: 1}, 1) == 2\n\
assert rewritten(1, 1) == 0\n";

#[test]
fn a_type_test_proves_a_generic_read_only_where_it_holds() {
    let program = checked_program("tested-reads-in-a-generic-body.xsh", TESTED_READS_IN_A_GENERIC_BODY);
    FullVerifier::verify(&program).unwrap();
    for function in ["any", "member", "field", "rewritten"] {
        let owner = function_index(&program, function);
        assert!(matches!(program.store.functions[owner].contract, FullCallableContract::Scheme(_)));
        let decoder = function_view_decoder(&program.store, owner);
        let (accepted, rejected) = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| {
            let Ok(schema::ExprView::MatchExpr { mut arms, .. }) = decoder.expression_view(instruction) else { return None };
            let (_, _, accepted) = arms.next()?.unwrap();
            let (_, _, rejected) = arms.next()?.unwrap();
            Some((accepted.raw() as usize, rejected.raw() as usize))
        }).expect("the body tests a type");
        let mut outside = program.clone();
        outside.store.data.swap(accepted, rejected);
        assert_eq!(refusal(&outside), "generic body expression disagrees with its checked type", "{function}");
    }
}

#[test]
fn a_type_test_does_not_prove_a_generic_read_after_a_write() {
    let program = checked_program("tested-reads-in-a-generic-body-moved.xsh", TESTED_READS_IN_A_GENERIC_BODY);
    let range = program.store.function_instruction_range(function_index(&program, "rewritten")).unwrap();
    let write = range.clone().find(|&instruction| format!("{:?}", program.store.tags[instruction]).starts_with("StmtAssign")).expect("the branch rewrites the var");
    let words = program.store.blocks.iter().filter_map(|block| {
        let words = block.instructions.bounds(program.store.extra.len())?;
        (block.flags & BLOCK_STATEMENTS != 0 && words.len() > 1 && program.store.extra[words.clone()].contains(&(write as u32))).then_some(words)
    }).next().expect("the branch holds the write");
    let mut moved = program.clone();
    moved.store.extra[words.start + 1..words.end].sort_by_key(|&statement| statement != write as u32);
    assert_eq!(refusal(&moved), "generic body expression disagrees with its checked type");
}

const TESTED_READ_IN_A_COMPREHENSION: &str = "proc ground(start: Any) [] -> Int {\n\
  var kept = start\n\
  if kept is Int { [{ let read: Int = if kept is Int { kept } else { 0 }; kept = \"text\"; read } for _ in range(2)].len() } else { 0 }\n}\n\
proc generic(start: Any, w) [] -> Int {\n\
  let _ = w\n  var kept = start\n\
  if kept is Int { [{ let read: Int = if kept is Int { kept } else { 0 }; kept = \"text\"; read } for _ in range(2)].len() } else { 0 }\n}\n\
assert ground(1) == 2\n\
assert generic(1, 1) == 2\n";

#[test]
fn a_type_test_does_not_prove_a_read_the_comprehension_overwrites() {
    let program = checked_program("tested-read-in-a-comprehension.xsh", TESTED_READ_IN_A_COMPREHENSION);
    FullVerifier::verify(&program).unwrap();
    for (function, message) in [
        ("ground", "ground producer value disagrees with its checked contract"),
        ("generic", "generic body expression disagrees with its checked type"),
    ] {
        let owner = function_index(&program, function);
        let decoder = function_view_decoder(&program.store, owner);
        let tests = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| {
            let Ok(schema::ExprView::MatchExpr { mut arms, .. }) = decoder.expression_view(instruction) else { return None };
            let (_, _, accepted) = arms.next()?.unwrap();
            let (_, _, rejected) = arms.next()?.unwrap();
            Some((accepted.raw() as usize, rejected.raw() as usize))
        }).collect::<Vec<_>>();
        let verdicts = tests.into_iter().map(|(accepted, rejected)| {
            let mut forged = program.clone();
            forged.store.data.swap(accepted, rejected);
            FullVerifier::verify(&forged).err().map(|error| error.message.clone())
        }).collect::<Vec<_>>();
        assert_eq!(verdicts.len(), 2, "{function} tests the value outside and inside the comprehension");
        assert_eq!(verdicts.iter().flatten().collect::<Vec<_>>(), [message], "{function}: only the inner test proves the read");
    }
}

const TWO_TESTS_IN_A_CONDITION: &str = "pure both(v: Any) -> Int { if !(v is Str) and v is Int { v } else { 0 } }\n\
pure neither(v: Any) -> Int { if v is Str or !(v is Int) { 0 } else { v } }\n\
assert both(1) == 1\n\
assert neither(1) == 1\n";

#[test]
fn a_condition_with_two_type_tests_proves_the_read_by_the_one_that_holds() {
    let program = checked_program("two-tests-in-a-condition.xsh", TWO_TESTS_IN_A_CONDITION);
    FullVerifier::verify(&program).unwrap();
    for function in ["both", "neither"] {
        let owner = function_index(&program, function);
        let decoder = function_view_decoder(&program.store, owner);
        let tests = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| {
            let Ok(schema::ExprView::MatchExpr { mut arms, .. }) = decoder.expression_view(instruction) else { return None };
            let (_, _, accepted) = arms.next()?.unwrap();
            let (_, _, rejected) = arms.next()?.unwrap();
            Some((accepted.raw() as usize, rejected.raw() as usize))
        }).collect::<Vec<_>>();
        assert_eq!(tests.len(), 2, "{function} tests the value for Str and for Int");
        for (accepted, rejected) in tests {
            let mut forged = program.clone();
            forged.store.data.swap(accepted, rejected);
            assert_eq!(refusal(&forged), "ground producer value disagrees with its checked contract", "{function}");
        }
    }
}

const COMPREHENSION_TO_A_NATIVE: &str = "proc inline(db: SqliteDb, item: Union[Int, Float, Str, Bytes, Bool]?, wrong: Path) -> Int {\n\
  let _ = wrong\n\
  db.query(\"SELECT ?\", [if n == 0 { null } else { item } for n in range(2)])?.rows.len()\n}\n\
proc named(db: SqliteDb, item: Union[Int, Float, Str, Bytes, Bool]?, wrong: Path) -> Int {\n\
  let _ = wrong\n\
  db.query(params: [if n == 0 { null } else { item } for n in range(2)], sql: \"SELECT ?\")?.rows.len()\n}\n\
proc nulls(db: SqliteDb) -> Int {\n\
  db.query(params: [null for _ in range(1)], sql: \"SELECT ?\")?.rows.len()\n}\n\
let db = sqlite.memory()?\n\
assert nulls(db) == 1\n";

#[test]
fn a_comprehension_passed_to_a_native_call_answers_for_every_item() {
    let program = checked_program("comprehension-to-native.xsh", COMPREHENSION_TO_A_NATIVE);
    FullVerifier::verify(&program).unwrap();
    for function in ["inline", "named"] {
        let owner = function_index(&program, function);
        let decoder = function_view_decoder(&program.store, owner);
        let read = |slot: usize| program.store.function_instruction_range(owner).unwrap().filter(|&instruction| {
            matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(read)) if read == slot)
        }).collect::<Vec<_>>();
        let (items, wrong) = (read(1), read(2));
        assert_eq!((items.len(), wrong.len()), (1, 1));
        let mut forged = program.clone();
        forged.store.data[items[0]] = program.store.data[wrong[0]];
        assert_eq!(refusal(&forged), "ground producer value disagrees with its checked contract", "{function}");
    }
}

const CAPTURED_PULLS: &str = "error Narrow = Late\n\
stream late() [error] -> Stream[Int] {\n  yield 1\n  let _ = \"late\".parse_int()?\n}\n\
stream chunks() [error] -> Stream[Bytes] {\n  yield b\"\"\n  let _ = \"late\".parse_int()?\n}\n\
proc collected() -> Result[List[Int], Error] { try { late().collect() } }\n\
proc flattened() -> Result[List[Int], Error] { try { [1] |> flat-map { |value| late() } |> collect() } }\n\
proc listed() -> Result[Int, Error] { try { let _ = archive.list(chunks(), .Tar)?\n1 } }\n\
proc either(empty: Bool) -> Result[Int, Error] { try { let _ = archive.list(if empty { b\"\" } else { chunks() }, .Tar)?\n1 } }\n\
proc narrow() -> Result[Int, Narrow] { Ok(1) }\n\
proc archived() -> Result[Int, ArchiveError] { Ok(1) }\n\
assert collected() is Err(_)\n\
assert flattened() is Err(_)\n\
assert listed() is Err(_)\n\
assert either(false) is Err(_)\n\
assert narrow() == Ok(1)\n\
assert archived() == Ok(1)\n";

#[test]
fn a_capture_answers_for_every_stream_it_pulls() {
    let program = checked_program("captured-pulls.xsh", CAPTURED_PULLS);
    FullVerifier::verify(&program).unwrap();
    let _symbols = program.symbol_owner().enter();
    for (function, declared) in [("collected", "narrow"), ("flattened", "narrow"), ("listed", "archived"), ("either", "archived")] {
        let Type::Result(_, error) = *ground_signature(&program, function_index(&program, declared)).return_ty else { panic!("a declared result") };
        let owner = function_index(&program, function);
        let range = program.store.function_instruction_range(owner).unwrap();
        let mut forged = reissued(&program, owner, |callable| {
            let Type::Result(ok, _) = callable.return_ty.as_ref().clone() else { panic!("a declared result") };
            *callable.return_ty = Type::Result(ok, error.clone());
        });
        let mut pool = SemanticPoolBuilder::default();
        for index in 0..forged.store.checked_expr_types.len() {
            let fact = forged.store.checked_expr_types[index];
            if !range.contains(&(fact.instruction as usize)) { continue; }
            let Type::Result(ok, claimed) = forged.store.semantic.to_type(fact.type_id).unwrap() else { continue };
            if *claimed != Type::Error { continue; }
            forged.store.checked_expr_types[index].type_id = pool.intern_type(&mut forged.store.semantic, &Type::Result(ok, error.clone())).unwrap();
        }
        assert_eq!(refusal(&forged), "captured error producer disagrees with its nominal error contract", "{function}");
    }
}

const TESTED_OPERANDS: &str = "pure text() -> Any { \"text\" }\n\
pure either() -> Union[Int, Str] { \"text\" }\n\
pure any(v: Any) -> Int { let w = 1\n if v is Int { w + v } else { 0 } }\n\
pure member(v: Union[Int, Str]) -> Int { let w = 1\n if v is Int { w + v } else { 0 } }\n\
pure any_var(start: Any) -> Int {\n\
  var v = start\n  var w = 1\n\
  if v is Int {\n    w = w + v\n    v = text()\n  }\n  w\n}\n\
pure member_var(start: Union[Int, Str]) -> Int {\n\
  var v = start\n  var w = 1\n\
  if v is Int {\n    w = w + v\n    v = either()\n  }\n  w\n}\n\
assert any(1) == 2\n\
assert member(1) == 2\n\
assert any_var(1) == 2\n\
assert member_var(1) == 2\n";

fn answers_swapped(program: &FullProgram, instructions: impl Iterator<Item = usize>) -> FullProgram {
    let answers = instructions.filter(|&instruction| program.store.tags[instruction] == FullTag::ExprBool).collect::<Vec<_>>();
    let mut forged = program.clone();
    forged.store.data.swap(answers[0], answers[1]);
    forged
}

fn assert_operand_refused(forged: &FullProgram, context: &str) {
    let message = refusal(forged);
    assert!(message.starts_with("ground producer form has no executable type proof: ExprBinary"), "{context}: {message}");
}

fn block_writing_first(program: &FullProgram, write: usize) -> FullProgram {
    let words = program.store.blocks.iter().filter_map(|block| {
        let words = block.instructions.bounds(program.store.extra.len())?;
        (block.flags & BLOCK_STATEMENTS != 0 && words.len() == 3 && program.store.extra[words.end - 1] == write as u32).then_some(words)
    }).next().expect("the branch reads the var and then rewrites it");
    let mut moved = program.clone();
    moved.store.extra.swap(words.start + 1, words.start + 2);
    moved
}

#[test]
fn a_type_test_proves_an_operand_only_where_it_holds() {
    let program = checked_program("tested-operands.xsh", TESTED_OPERANDS);
    FullVerifier::verify(&program).unwrap();
    for function in ["any", "member", "any_var", "member_var"] {
        let range = program.store.function_instruction_range(function_index(&program, function)).unwrap();
        assert_operand_refused(&answers_swapped(&program, range), function);
    }
}

#[test]
fn a_type_test_does_not_prove_an_operand_after_a_write() {
    let program = checked_program("tested-operands-moved.xsh", TESTED_OPERANDS);
    FullVerifier::verify(&program).unwrap();
    for function in ["any_var", "member_var"] {
        let range = program.store.function_instruction_range(function_index(&program, function)).unwrap();
        let write = range.filter(|&instruction| format!("{:?}", program.store.tags[instruction]).starts_with("StmtAssign")).last().expect("the branch rewrites the var");
        assert_operand_refused(&block_writing_first(&program, write), function);
    }
}

#[test]
fn a_driver_type_test_proves_an_operand_only_where_it_holds_and_before_a_write() {
    for stored in ["Any", "Union[Int, Str]"] {
        for (form, steps) in [
            ("guard", "if !(v is Int) { exit 1 }\nif w == 1 { other = held() }\nw = w + v\n"),
            ("condition", "let ok = v is Int\nif w == 1 { other = held() }\nif ok { w = w + v }\n"),
            ("block", "if v is Int {\n  if w == 1 { other = held() }\n  w = w + v\n}\n"),
        ] {
            let program = checked_program(
                &format!("tested-driver-operand-{form}.xsh"),
                &format!("pure held() -> {stored} {{ 1 }}\npure same(x) {{ x }}\nvar v = held()\nvar other = held()\nvar w = same(1)\n{steps}v = other\nprint $w\n"),
            );
            FullVerifier::verify(&program).unwrap();
            let context = format!("{form} over {stored}");
            assert_operand_refused(&answers_swapped(&program, 0..program.store.tags.len()), &context);
            let word = |instruction: usize| program.store.data[instruction].range().bounds(program.store.extra.len()).unwrap().start;
            let test = program.store.tags.iter().position(|&tag| tag == FullTag::ExprMatch).expect("the program tests the var");
            let tested = word(program.store.tags[..test].iter().rposition(|&tag| tag == FullTag::ExprParam).expect("the test reads the var"));
            let between = word(program.store.tags.iter().position(|&tag| tag == FullTag::StmtAssign).expect("the program writes the other var"));
            assert_ne!(program.store.extra[between], program.store.extra[tested]);
            let mut rewritten = program.clone();
            rewritten.store.in_place.take();
            rewritten.store.extra[between] = program.store.extra[tested];
            assert_operand_refused(&rewritten, &context);
        }
    }
}

// Each function holds the literal 5, which the bounds admit, the literal 0,
// which they do not, and a text.
const BOUNDED_LITERALS: &str = "type Port = Int range 1..=65535\n\
type Byte = UInt range 1..=255\n\
type Server = {port: Port}\n\
pure slot(x) -> Int { let _ = x\n let _ = \"\"\n let port: Port = 5\n if port == 9 { 0 } else { 1 } }\n\
pure optional(x) -> Int { let _ = x\n let _ = \"\"\n let port: Port? = 5\n if port == 9 { 0 } else { 1 } }\n\
pure unsigned(x) -> Int { let _ = x\n let _ = \"\"\n let byte: Byte = 5\n if byte == 9 { 0 } else { 1 } }\n\
pure whole(port: Port, x) -> Int { let _ = x\n port }\n\
pure listed(ports: List[Port], x) -> Int { let _ = x\n ports.len() }\n\
pure field(server: Server, x) -> Int { let _ = x\n server.port }\n\
pure named(ports: Map[Str, Port], x) -> Int { let _ = x\n ports.len() }\n\
pure passes() -> Int { whole(5, \"\") + 0 }\n\
pure passes_item() -> Int { listed([5], \"\") + 0 }\n\
pure passes_field() -> Int { field({port: 5}, \"\") + 0 }\n\
pure passes_value() -> Int { named({a: 5}, \"\") + 0 }\n\
pure passes_branch(first: Bool) -> Int { whole(if first { 5 } else { 6 }, \"\") + 0 }\n\
pure passes_below(x) -> Int { let _ = x\n let _ = \"\"\n whole(5, x) + 0 }\n\
pure same(x, y) { let _ = y\n x }\n\
pure passes_bound() -> Bool { let port: Port? = 5\n same(port, \"\") == 0 }\n\
assert slot(\"\") + optional(\"\") + unsigned(\"\") + passes() + passes_item() + passes_field() + passes_value() + passes_branch(true) + passes_below(\"\") == 25\n\
assert !passes_bound()\n";

#[test]
fn a_bounded_literal_in_generic_code_is_proven_by_its_value_and_base() {
    let program = checked_program("bounded-literals.xsh", BOUNDED_LITERALS);
    FullVerifier::verify(&program).unwrap();
    let body = "generic body expression disagrees with its checked type";
    let argument = "generic call argument does not match its checked parameter slot";
    let annotation = "local initializer disagrees with its declaration annotation";
    for (function, outside_bounds, other_base) in [
        ("slot", body, body),
        ("optional", body, body),
        ("unsigned", body, body),
        ("passes_below", body, body),
        ("passes", argument, argument),
        ("passes_item", "ground producer value disagrees with its checked contract", argument),
        ("passes_field", argument, argument),
        ("passes_value", argument, argument),
        ("passes_branch", argument, "generic call argument has no closed checked type"),
        ("passes_bound", annotation, annotation),
    ] {
        let decoder = function_view_decoder(&program.store, function_index(&program, function));
        let find = |matches: &dyn Fn(&schema::ExprView<'_>) -> bool| decoder.instruction_range.clone()
            .find(|&instruction| decoder.expression_view(instruction).is_ok_and(|view| matches(&view)))
            .unwrap_or_else(|| panic!("{function} holds the literal"));
        let admitted = find(&|view| matches!(view, schema::ExprView::Int(5)));
        let excluded = find(&|view| matches!(view, schema::ExprView::Int(0)));
        let text = find(&|view| matches!(view, schema::ExprView::Str(_)));
        for (other, message) in [(excluded, outside_bounds), (text, other_base)] {
            let mut forged = program.clone();
            forged.store.data.swap(admitted, other);
            forged.store.tags.swap(admitted, other);
            assert_eq!(refusal(&forged), message, "{function}");
        }
    }
}

#[test]
fn a_bounded_literal_bound_at_the_top_level_is_proven_by_its_value() {
    let source = |annotation: &str, literal: &str| format!("type Port = Int range 1..=65535\n\
type Server = {{port: Port}}\n\
pure same(x, y) {{ let _ = y\n x }}\n\
pure zero() -> Int {{ 0 }}\n\
let value: {annotation} = {literal}\n\
let bound = same(value, 1)\n");
    for (annotation, literal) in [
        ("Port", "5"), ("Port?", "5"), ("Union[Port, Str]", "5"), ("List[Port]", "[5]"), ("Server", "{port: 5}"),
        ("Map[Str, Port]", "{a: 5}"), ("Port", "if zero() == 0 { 5 } else { 5 }"),
    ] {
        let program = checked_program(&format!("bound-{}.xsh", annotation.len() + literal.len()), &source(annotation, literal));
        FullVerifier::verify(&program).unwrap();
        let zero = program.store.data[instruction_with_tag(&program, function_index(&program, "zero"), FullTag::ExprInt, 0)];
        let mut forged = program.clone();
        let mut literals = 0;
        for step in 0..program.store.driver_steps.len() {
            let decoder = verify_schemes::decoder_for_driver_step(&program.store, step).unwrap();
            for instruction in decoder.instruction_range.clone() {
                if matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Int(5))) {
                    forged.store.data[instruction] = zero;
                    literals += 1;
                }
            }
        }
        assert!(literals > 0, "{annotation}");
        assert_eq!(refusal(&forged), "local initializer disagrees with its declaration annotation", "{annotation}");
    }
}

#[test]
fn a_list_literal_reaches_a_wider_annotation_only_with_items_it_takes() {
    let program = checked_program("wider-annotations.xsh", "pure same(x) { x }\n\
pure text() -> Str { \"a\" }\n\
let either: Union[List[Int], List[Bool]] = [2]\n\
pure maybe() -> Bool { let items: List[Int]? = [2]\n items == null }\n\
let bound = same(either)\n\
let empty = same(maybe())\n");
    FullVerifier::verify(&program).unwrap();
    let text = instruction_with_tag(&program, function_index(&program, "text"), FullTag::ExprStr, 0);
    let item = (0..program.store.driver_steps.len()).find_map(|step| {
        let decoder = verify_schemes::decoder_for_driver_step(&program.store, step).unwrap();
        decoder.instruction_range.clone().find(|&instruction| program.store.tags[instruction] == FullTag::ExprInt)
    }).expect("the list holds an item");
    let mut wrong_item = program.clone();
    wrong_item.store.tags[item] = program.store.tags[text];
    wrong_item.store.data[item] = program.store.data[text];
    assert_eq!(refusal(&wrong_item), "local initializer disagrees with its declaration annotation");

    // The checked value tests the items when it runs, so what is proven here
    // is that a list can have the type it tests for.
    let maybe = function_index(&program, "maybe");
    let checked = instruction_with_tag(&program, maybe, FullTag::ExprCheckedValue, 0);
    let words = program.store.data[checked].range().bounds(program.store.extra.len()).unwrap();
    let mut wrong_type = program.clone();
    let mut pool = SemanticPoolBuilder::default();
    let optional = |payload: Type| Type::Optional(Box::new(payload));
    let listed = optional(Type::List(Box::new(Type::Int)));
    let text = pool.intern_type(&mut wrong_type.store.semantic, &optional(Type::Str)).unwrap().raw();
    let mut changed = 0;
    for word in &mut wrong_type.store.extra[words] {
        if TypeId::from_raw(*word).is_some_and(|ty| program.store.semantic.to_type(ty).is_ok_and(|ty| ty == listed)) { *word = text; changed += 1; }
    }
    assert_eq!(changed, 1, "the check names its type once");
    assert_eq!(refusal(&wrong_type), "ground producer value disagrees with its checked contract");
}

#[test]
fn a_map_literal_needs_the_key_requirement_of_its_inferred_key() {
    let program = checked_program("inferred-map-key.xsh", "pure keyed(k) { {[k]: 1} }\nassert keyed(\"a\")[\"a\"] == 1\n");
    FullVerifier::verify(&program).unwrap();
    let mut forged = program.clone();
    let keys = forged.store.scheme_type_parameters.iter_mut().filter(|parameter| parameter.map_key).map(|parameter| parameter.map_key = false).count();
    assert_eq!(keys, 1);
    assert_eq!(refusal(&forged), "generic Map key has no MapKey requirement");
}

#[test]
fn a_generic_capture_names_every_error_of_a_tempdir_and_of_a_source() {
    let program = checked_program("capture-errors.xsh", "error First = A\n\
proc scoped(x) { try { let made = tempdir d { let _ = d\n 1 }\n let _ = made\n x? } }\n\
proc thru(x) { if x == \"bad\" { return Err(First.A()) }\n Ok(x) }\n\
proc looped(x, y) { try { let _ = y?\n for item in [thru(x)?] { let _ = item } } }\n\
assert scoped(Ok(1))? == 1\n\
let _ = looped(\"a\", Ok(1))?\n");
    FullVerifier::verify(&program).unwrap();
    let captures = program.store.wrapper_captures.iter().map(|capture| capture.contributions.bounds(program.store.wrapper_contributions.len()).unwrap()).collect::<Vec<_>>();
    let [scoped, looped] = captures.as_slice() else { panic!("each body holds one capture") };
    assert_eq!((scoped.len(), looped.len()), (3, 2), "a fresh scope has two steps");
    for (first, second) in [(scoped.start, scoped.end - 1), (scoped.start + 1, scoped.end - 1), (looped.start, looped.end - 1)] {
        let mut forged = program.clone();
        forged.store.wrapper_contributions.swap(first, second);
        assert_eq!(refusal(&forged), "capture contributions disagree with its actual body", "{first}");
    }
}

/// The program with the member `from` of its one `Union[Int, Str]` turned into
/// `to`, a type that the program stores before the union.
fn with_other_union_member(program: &FullProgram, from: &Type, to: &Type) -> FullProgram {
    let raw = program.store.semantic.export_raw(&program.symbols);
    let id = |wanted: &Type| {
        let mut ids = (0..raw.tables.type_tags.len()).map(|index| TypeId::new(index).unwrap())
            .filter(|&id| program.store.semantic.to_type(id).unwrap() == *wanted);
        let id = ids.next().unwrap_or_else(|| panic!("the program stores {wanted}"));
        assert!(ids.next().is_none(), "a type is stored once");
        id
    };
    let members = raw.tables.type_data[id(&Type::Union(vec![Type::Int, Type::Str])).index()];
    let (from, to) = (id(from).raw(), id(to).raw());
    let mut raw = raw.clone();
    let mut changed = 0;
    for word in raw.tables.type_extra[members.rhs as usize..][..members.lhs as usize].iter_mut().filter(|word| **word == from) {
        *word = to;
        changed += 1;
    }
    assert_eq!(changed, 1, "the union holds the member once");
    let mut forged = program.clone();
    (forged.store.semantic, forged.symbols) = SemanticPools::from_raw(raw);
    forged
}

#[test]
fn an_optional_value_reaches_only_an_optional_union_that_holds_its_type() {
    for (name, source, refused) in [
        ("bound", "pure bound(v: Str?) -> Bool { let x: Union[Int, Str]? = v\n x == null }\nassert !bound(\"a\")\n",
            "ground producer value disagrees with its checked contract"),
        ("returned", "pure returned(v: Str?) -> Union[Int, Str]? { v }\nassert returned(\"a\") != null\n",
            "ground producer value disagrees with its checked contract"),
        ("passed", "pure taken(v: Union[Int, Str]?) -> Bool { v == null }\npure passed(v: Str?) -> Bool { taken(v) }\nassert !passed(\"a\")\n",
            "ground producer value disagrees with its checked contract"),
        ("listed", "pure listed(v: Str?) -> List[Union[Int, Str]?] { [v] }\nassert listed(\"a\").len() == 1\n",
            "ground producer value disagrees with its checked contract"),
        ("generic binding", "pure bound(v: Str?, x) -> Bool { let _ = x\n let y: Union[Int, Str]? = v\n y == null }\nassert !bound(\"a\", 1)\n",
            "generic checked value is not a complete storage contract"),
        ("generic return", "pure returned(v: Str?, x) -> Union[Int, Str]? { let _ = x\n v }\nassert returned(\"a\", 1) != null\n",
            "generic body return does not match its scheme return"),
        ("generic argument", "pure taken(v: Union[Int, Str]?) -> Bool { v == null }\npure passed(v: Str?, x) -> Bool { let _ = x\n taken(v) }\nassert !passed(\"a\", 1)\n",
            "generic body call argument disagrees with its checked parameter"),
        ("generic list", "pure listed(v: Str?, x) -> List[Union[Int, Str]?] { let _ = x\n [v] }\nassert listed(\"a\", 1).len() == 1\n",
            "generic body return does not match its scheme return"),
        ("top level", "pure same(x) { x }\nlet seen: Str? = \"a\"\nlet top: Union[Int, Str]? = seen\nlet kept = same(top)\nassert kept != null\n",
            "local initializer disagrees with its declaration annotation"),
    ] {
        let program = checked_program("optional-union.xsh", &format!("pure ready() -> Bool {{ true }}\nassert ready()\n{source}"));
        FullVerifier::verify(&program).unwrap();
        if !name.starts_with("generic") {
            // The member that the value does not use may be another type.
            FullVerifier::verify(&with_other_union_member(&program, &Type::Int, &Type::Bool)).unwrap();
        }
        assert_eq!(refusal(&with_other_union_member(&program, &Type::Str, &Type::Bool)), refused, "{name}");
    }
}

const NODES: &str = "type Inner = {name: Str?, tag: Str?}\n\
type Node = {kind: Union[Int, Str], size: Union[Int, Str], seen: Union[Int, Str]?, last: Union[Int, Str]?, inner: Inner?, outer: Inner?, note: Str?}\n\
let one: Node = {kind: 3, size: 1, seen: \"a\", last: 1, inner: {name: \"b\", tag: \"c\"}, outer: null, note: \"b\"}\n\
let nodes = [one, {kind: \"a\", size: 1, seen: null, last: null, inner: null, outer: null, note: null}]\n";

/// The program with each comparison with `null` negated in its own copy.
fn null_tests_negated(program: &FullProgram) -> Vec<FullProgram> {
    use crate::syntax::node::BinaryOp;
    let mut base = program.clone();
    let mut operation = |wanted| base.store.binary_ops.iter().position(|operation| *operation == wanted).unwrap_or_else(|| {
        base.store.binary_ops.push(wanted);
        base.store.binary_ops.len() - 1
    }) as u32;
    let (equal, not_equal) = (operation(BinaryOp::Eq), operation(BinaryOp::Ne));
    (0..base.store.tags.len()).filter(|&site| base.store.tags[site] == FullTag::ExprBinary).filter_map(|site| {
        let word = first_word(&base, site);
        let operation = base.store.extra[word];
        if base.store.tags[base.store.extra[word + 2] as usize] != FullTag::ExprNull || operation != equal && operation != not_equal { return None; }
        let mut negated = base.clone();
        negated.store.extra[word] = equal + not_equal - operation;
        Some(negated)
    }).collect()
}

/// The program with one read of the field `from` turned into a read of the
/// field `to`, once for each read.
fn field_reads_changed(program: &FullProgram, from: &str, to: &str) -> Vec<FullProgram> {
    let (from, to) = (owned_field_symbol(program, from), owned_field_symbol(program, to));
    (0..program.store.tags.len()).filter(|&site| program.store.tags[site] == FullTag::ExprField)
        .map(|site| first_word(program, site) + 1).filter(|&word| program.store.extra[word] == from)
        .map(|word| {
            let mut changed = program.clone();
            changed.store.extra[word] = to;
            changed
        }).collect()
}

const NO_METHOD: &str = "ground method has no registered parameter contract";
const NO_NULL_TEST: &str = "checked optional field receiver has no non-null branch proof";
const NO_INPUT_TYPE: &str = "checked value input has no producer contract";

fn refusals(forged: &[FullProgram]) -> Vec<String> {
    forged.iter().map(refusal).collect()
}

#[test]
fn a_type_test_in_a_block_of_a_top_level_statement_proves_only_the_reads_it_holds_for() {
    for (name, statement, from, to, reads) in [
        ("pipeline", "print ${nodes |> any { |n| n.kind is Str and n.kind.starts_with(\"a\") }}\n", "kind", "size", 2),
        ("comprehension", "print ${[1 for n in nodes if n.kind is Str and n.kind.starts_with(\"a\")].len()}\n", "kind", "size", 2),
        ("null test", "print ${nodes |> any { |n| n.seen != null and n.seen is Str and n.seen.starts_with(\"a\") }}\n", "seen", "last", 3),
    ] {
        let program = checked_program("tested-block-read.xsh", &format!("{NODES}{statement}"));
        FullVerifier::verify(&program).unwrap();
        assert_eq!(refusal(&answers_swapped(&program, 0..program.store.tags.len())), NO_METHOD, "{name}");
        assert_eq!(refusals(&null_tests_negated(&program)), vec![NO_METHOD; reads - 2], "{name}");
        assert_eq!(refusals(&field_reads_changed(&program, from, to)), vec![NO_METHOD; reads], "{name}");
    }
}

#[test]
fn a_type_test_in_a_block_of_a_top_level_statement_does_not_prove_a_read_after_a_write() {
    let program = checked_program("tested-block-var.xsh", &format!("{NODES}print ${{nodes |> any {{ |n|\n  var kind = n.kind\n  let size = n.size\n  if kind is Str {{\n    let found = kind.starts_with(\"a\")\n    kind = size\n    found\n  }} else {{ false }}\n}}}}\n"));
    FullVerifier::verify(&program).unwrap();
    let write = only(&program, FullTag::StmtAssign) as u32;
    let position = program.store.blocks.iter().filter(|block| block.flags & BLOCK_STATEMENTS != 0)
        .filter_map(|block| block.instructions.bounds(program.store.extra.len()))
        .find_map(|words| (words.start + 1..words.end).find(|&at| program.store.extra[at] == write)).expect("the block writes the var");
    let mut moved = program.clone();
    moved.store.extra.swap(position - 1, position);
    assert_eq!(refusal(&moved), NO_METHOD);
}

#[test]
fn a_type_test_and_a_null_test_prove_one_member_of_a_nullable_union_together() {
    for (name, body, type_refusal, null_refusals, field_refusals) in [
        ("local", "let v = n.seen\n if v == null { return false }\n if v is Int { return false }\n v.starts_with(\"a\")",
            NO_METHOD, vec![], vec![]),
        ("field", "n.seen != null and n.seen is Str and n.seen.starts_with(\"a\")",
            NO_METHOD, vec![NO_METHOD], vec![NO_METHOD, NO_NULL_TEST, NO_METHOD]),
        ("argument", "if n.seen == null { return false }\n if n.seen is Int { return false }\n same(n.seen)",
            "ground producer value disagrees with its checked contract", vec![NO_NULL_TEST],
            vec![NO_NULL_TEST, NO_NULL_TEST, "ground producer value disagrees with its checked contract"]),
    ] {
        let program = checked_program("nullable-union-read.xsh", &format!("{NODES}pure same(v: Str) -> Bool {{ v == \"a\" }}\npure f(n: Node) -> Bool {{ let _ = n.last\n {body} }}\nprint ${{same(\"a\") and f(one)}}\n"));
        FullVerifier::verify(&program).unwrap();
        let instructions = program.store.function_instruction_range(function_index(&program, "f")).unwrap();
        assert_eq!(refusal(&answers_swapped(&program, instructions)), type_refusal, "{name}");
        assert_eq!(refusals(&null_tests_negated(&program)), null_refusals, "{name}");
        if name != "local" { assert_eq!(refusals(&field_reads_changed(&program, "seen", "last")), field_refusals, "{name}"); }
    }
}

#[test]
fn null_tests_of_two_levels_in_a_block_of_a_top_level_statement_prove_the_read_together() {
    for (name, statement) in [
        ("pipeline", "print ${nodes |> any { |n| n.inner != null and n.inner.name != null and n.inner.name.starts_with(\"b\") }}\n"),
        ("comprehension", "print ${[1 for n in nodes if n.inner != null and n.inner.name != null and n.inner.name.starts_with(\"b\")].len()}\n"),
        ("branches", "print ${nodes |> any { |n| if n.inner != null { if n.inner.name != null { n.inner.name.starts_with(\"b\") } else { false } } else { false } }}\n"),
    ] {
        let program = checked_program("two-null-tests.xsh", &format!("{NODES}{statement}"));
        FullVerifier::verify(&program).unwrap();
        assert_eq!(refusals(&null_tests_negated(&program)), [NO_INPUT_TYPE, NO_NULL_TEST], "{name}");
        assert_eq!(refusals(&field_reads_changed(&program, "inner", "outer")), [NO_INPUT_TYPE, NO_NULL_TEST, NO_INPUT_TYPE], "{name}");
        assert_eq!(refusals(&field_reads_changed(&program, "name", "tag")), [NO_NULL_TEST, NO_NULL_TEST], "{name}");
    }
}

#[test]
fn a_null_test_in_generic_code_proves_only_the_reads_of_the_value_it_tests() {
    for (name, body) in [
        ("local", "let n = nodes[1]\n n.note != null and n.note != \"a\""),
        ("method", "let n = nodes[1]\n n.note != null and n.note.starts_with(\"b\")"),
        ("pipeline", "nodes |> any { |n| n.note != null and n.note != \"a\" }"),
        ("comprehension", "[n.note != null and n.note != \"a\" for n in nodes].len() == 1"),
    ] {
        let program = checked_program("generic-null-test.xsh", &format!("{NODES}pure f(nodes) {{ let other = nodes[0]\n let _ = other.note\n {body} }}\nprint ${{f(nodes)}}\n"));
        FullVerifier::verify(&program).unwrap();
        let not_equal = program.store.binary_ops.iter().position(|operation| *operation == crate::syntax::node::BinaryOp::Ne).unwrap() as u32;
        let mut negated = program.clone();
        let test = (0..program.store.tags.len()).find(|&site| program.store.tags[site] == FullTag::ExprBinary && program.store.extra[first_word(&program, site)] == not_equal)
            .expect("the body tests for null first");
        negated.store.binary_ops.push(crate::syntax::node::BinaryOp::Eq);
        negated.store.extra[first_word(&program, test)] = program.store.binary_ops.len() as u32;
        assert_eq!(refusal(&negated), "guard-local body fact has no dominating non-null source proof", "{name}");

        let note = owned_field_symbol(&program, "note");
        let slots = (0..program.store.tags.len()).filter(|&site| program.store.tags[site] == FullTag::ExprField && program.store.extra[first_word(&program, site) + 1] == note)
            .map(|site| first_word(&program, program.store.extra[first_word(&program, site)] as usize)).collect::<Vec<_>>();
        let [other, _, read] = slots[..] else { panic!("{name}: {slots:?}") };
        let mut elsewhere = program.clone();
        elsewhere.store.extra[read] = program.store.extra[other];
        assert_eq!(refusal(&elsewhere), "generic body expression disagrees with its checked type", "{name}");
    }
}
