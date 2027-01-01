use super::*;
use crate::runtime::eval::indexed::full::program_image::*;
use crate::runtime::eval::{CompactIndexedRunPlan, Evaluator, ImageProof, PreparedImage, ProofPolicy};
use crate::symbol::SymbolOwner;

pub(super) fn canonical_document(program: &FullProgram) -> ImageResult<super::document::Document> {
    let _symbols = program.symbols.enter();
    let rows = RawFullRows::capture(program)?;
    let (table, _) = canonical_symbol_table(&rows, |collector| rows.put_image(collector).map(drop))?;
    let (_, packed, _) = canonical_packed_rows(rows, &table)?;
    let symbols = table.iter().map(|name| name.as_str().as_str().to_owned()).collect();
    super::document::project(&packed, program.sources.files().len(), first_dynamic_symbol(), symbols).map_err(ImageError::Unsupported)
}

const AWK_SCRIPT: &str = "core/awk.xsh";
const AWK_PROGRAM: &str = "BEGIN{print 1}";
const IMAGE_PATH_ENV: &str = "XSH_PROGRAM_IMAGE";

struct LoadedEntry {
    sources: SourceMap,
    arena: ArenaProgram,
    source_id: SourceId,
    module_roots: Vec<std::path::PathBuf>,
}

fn load_entry(path: &str) -> LoadedEntry {
    let entry = crate::loader::entry_source_from_bytes(path, std::fs::read(path).unwrap());
    assert!(entry.diagnostics.is_empty(), "{:?}", entry.diagnostics);
    let source_id = entry.source_id;
    let module_roots = crate::project::project_module_roots(std::path::Path::new(path)).unwrap();
    let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only(path, entry, module_roots.clone());
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let crate::syntax::parser::ArenaParseOutput { arena, cst, diagnostics: _ } = parsed;
    drop(cst);
    LoadedEntry { sources, arena, source_id, module_roots }
}

fn script_evaluator(path: &str, args: &[&str], sources: Arc<SourceMap>, module_roots: Vec<std::path::PathBuf>) -> Evaluator {
    let args = args.iter().map(|arg| (*arg).to_owned()).collect();
    Evaluator::new_with_shared_sources_and_command(args, sources, crate::runner::script_command_name(path))
        .with_script_operand(path)
        .with_module_roots(module_roots)
        .without_harness_control_env()
}

struct CheckedEntry {
    evaluator: Evaluator,
    plan: CompactIndexedRunPlan,
    byte_arguments: bool,
}

fn prepare_checked(path: &str, args: &[&str]) -> CheckedEntry {
    let LoadedEntry { sources, arena, source_id, module_roots } = load_entry(path);
    let arena = Arc::new(arena);
    let check = crate::sema::check::Checker::check_arena_with_sources_options_and_type_program(
        &arena, &sources, source_id, crate::sema::check::CheckOptions::for_execution(), Arc::clone(&arena));
    assert!(check.diagnostics.iter().all(|diagnostic| diagnostic.severity != crate::diagnostic::Severity::Error), "{:?}", check.diagnostics);
    let byte_arguments = crate::sema::check::byte_argument_main(&arena, &check.parameter_types);
    let mut evaluator = script_evaluator(path, args, Arc::new(sources), module_roots);
    let plan = arena.symbol_owner().with_current(|| {
        let declarations = crate::sema::check::Checker::compact_declarations(&arena, check);
        evaluator.prepare_checked_compact_indexed_only(&arena, source_id, false, declarations)
    }).unwrap_or_else(|diagnostic| panic!("{diagnostic:?}"));
    drop(arena);
    CheckedEntry { evaluator, plan, byte_arguments }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ImageStage {
    Load,
    Decode,
    Verify,
    Install,
}

fn prepare_from_image(
    path: &str,
    args: &[&str],
    image: &[u8],
    through: ImageStage,
) -> ImageResult<Option<(Evaluator, CompactIndexedRunPlan)>> {
    let LoadedEntry { sources, arena, source_id, module_roots } = load_entry(path);
    if through == ImageStage::Load {
        return Ok(None);
    }
    let sources = Arc::new(sources);
    let (program, state) = decode_image(image, Arc::clone(&sources), &source_digests(&sources))?;
    if through == ImageStage::Decode {
        return Ok(None);
    }
    let program = FullVerifier::verify_image(program, ImageKind::Entry).or_else(|error| malformed(format!("decoded program failed verification: {}", error.message)))?;
    if through == ImageStage::Verify {
        return Ok(None);
    }
    let mut evaluator = script_evaluator(path, args, sources, module_roots);
    program.program().verify_script_driver(state.signature_cli.as_ref(), source_id)
        .or_else(|error| malformed(format!("the driver disagrees with the loaded source: {}", error.message)))?;
    let plan = evaluator.install_prepared_image(PreparedImage { program, state })
        .map_or_else(|| malformed("the decoded program does not install over the loaded source"), Ok)?;
    drop(arena);
    Ok(Some((evaluator, plan)))
}

fn installed_from_image(image: &[u8]) -> ImageResult<(Evaluator, CompactIndexedRunPlan)> {
    Ok(prepare_from_image(AWK_SCRIPT, &[AWK_PROGRAM], image, ImageStage::Install)?.expect("installation returns the prepared run"))
}

fn encode_checked(entry: &CheckedEntry) -> EncodedImage {
    let program = entry.evaluator.indexed_program.as_ref().unwrap();
    FullVerifier::verify(program).unwrap();
    encode_image(program, &entry.evaluator.image_run_state(&entry.plan, entry.byte_arguments).unwrap()).unwrap()
}

fn reencode_installed(evaluator: &Evaluator, plan: &CompactIndexedRunPlan) -> Vec<u8> {
    encode_image(evaluator.indexed_program.as_ref().unwrap(), &evaluator.image_run_state(plan, false).unwrap()).unwrap().bytes
}

fn packed_symbol_spellings(program: &FullProgram) -> Vec<(u32, String)> {
    let _symbols = program.symbols.enter();
    let rows = RawFullRows::capture(program).unwrap();
    let (extra, semantic) = packed_symbol_positions(&rows).unwrap();
    let mut tables = rows.semantic.tables.clone();
    extra.into_iter().map(|position| rows.extra[position])
        .chain(semantic.into_iter().map(|position| *position.word(&mut tables)))
        .map(|raw| (raw, Name::from_symbol(Symbol::from_raw(raw)).as_str().as_str().to_owned()))
        .collect()
}

fn transfer_marks(evaluator: &Evaluator) -> usize {
    evaluator.indexed_program.as_ref().unwrap().store.resource_transfers.iter().filter(|marked| **marked).count()
}

fn awk_options() -> crate::execution::script::RunOptions {
    crate::execution::script::RunOptions {
        script: AWK_SCRIPT.to_owned(),
        args: vec![AWK_PROGRAM.into()],
        coverage_trace_dir: None,
    }
}

#[test]
fn image_symbol_collection_matches_the_clone_based_reference() {
    super::super::super::tests::run_with_large_stack(|| {
        for (script, args) in [(AWK_SCRIPT, &[AWK_PROGRAM][..]), (PROOF_TABLES_SCRIPT, &[][..]), (COLLISION_SCRIPT, &[][..])] {
            let entry = prepare_checked(script, args);
            let program = entry.evaluator.indexed_program.as_ref().unwrap();
            FullVerifier::verify(program).unwrap();
            let state = entry.evaluator.image_run_state(&entry.plan, entry.byte_arguments).unwrap();
            let dynamic_names = assert_borrowed_symbol_collection_matches_clone(program, &state);
            if script == COLLISION_SCRIPT {
                assert!(dynamic_names > 0, "the symbol rekey fixture exercises real dynamic names");
            }
        }
    });
}

#[test]
fn awk_program_image_round_trip_matches_the_checked_run() {
    super::super::super::tests::run_with_large_stack(|| {
        let (image, transfers) = {
            let entry = prepare_checked(AWK_SCRIPT, &[AWK_PROGRAM]);
            (encode_checked(&entry), transfer_marks(&entry.evaluator))
        };
        assert!(transfers > 0);
        let (evaluator, plan) = installed_from_image(&image.bytes).unwrap();
        assert_eq!(transfer_marks(&evaluator), transfers);
        assert!(reencode_installed(&evaluator, &plan) == image.bytes, "the decoded program encodes differently");
        let actual = evaluator.eval_installed_compact_indexed_only(plan).unwrap_or_else(|_| panic!("decoded AWK program failed to execute"));
        let expected = crate::runner::run_script(awk_options());
        assert_eq!(actual.status, expected.status);
        assert_eq!(actual.stdout, expected.stdout);
        assert_eq!(actual.stderr, expected.stderr);
        assert_eq!(actual.stdout, b"1\n");
        let mut legacy = image.bytes.clone();
        legacy[..8].copy_from_slice(b"XSHIMG04");
        assert!(matches!(installed_from_image(&legacy), Err(ImageError::Malformed(_))));
        let mut truncated = image.bytes.clone();
        truncated.pop();
        assert!(matches!(installed_from_image(&truncated), Err(ImageError::Malformed(_))));
    });
}

#[test]
fn program_image_round_trip_rederives_immediate_loop_bodies() {
    super::super::super::tests::run_with_large_stack(|| {
        let entry = prepare_checked(AWK_SCRIPT, &[AWK_PROGRAM]);
        let image = encode_checked(&entry);
        let expected = entry.evaluator.indexed_program.as_ref().unwrap().store.in_place.get().unwrap().immediate.clone();
        assert!(expected.blocks.iter().any(|&start| start != IR_NONE));
        let (evaluator, _) = installed_from_image(&image.bytes).unwrap();
        let decoded = evaluator.indexed_program.as_ref().unwrap();
        assert_eq!(decoded.store.in_place.get().unwrap().immediate, expected);
    });
}

fn image_digest(image: &[u8]) -> [u8; 32] {
    *blake3::hash(image).as_bytes()
}

const DAMAGED_IMAGE_SAMPLES: usize = 150;

#[test]
fn damaged_program_images_decode_without_panicking() {
    super::super::super::tests::run_with_large_stack(|| {
        let image = encode_checked(&prepare_checked(AWK_SCRIPT, &[AWK_PROGRAM])).bytes;
        let LoadedEntry { sources, source_id, .. } = load_entry(AWK_SCRIPT);
        let sources = Arc::new(sources);
        let digests = source_digests(&sources);
        assert!(load_entry_image(&image, image_digest(&image), None, &sources, &digests, source_id, ProofPolicy::Full).is_some());
        let stride = image.len().div_ceil(DAMAGED_IMAGE_SAMPLES);
        for position in (0..image.len()).step_by(stride) {
            for mask in [0x01, 0x80] {
                let mut damaged = image.clone();
                damaged[position] ^= mask;
                let _ = load_entry_image(&damaged, image_digest(&damaged), None, &sources, &digests, source_id, ProofPolicy::Full);
            }
            assert!(load_entry_image(&image[..position], image_digest(&image[..position]), None, &sources, &digests, source_id, ProofPolicy::Full).is_none());
        }
    });
}

const PROOF_EXECUTABLE: [u8; 32] = [3; 32];

const PROOF_TABLES_SCRIPT: &str = "tests/fixtures/runtime/proof-tables.xsh";

struct ProofFixture {
    script: &'static str,
    args: &'static [&'static str],
    image: Vec<u8>,
    image_digest: [u8; 32],
    sources: Arc<SourceMap>,
    digests: SourceDigests,
    source_id: SourceId,
    module_roots: Vec<std::path::PathBuf>,
    proof: Vec<u8>,
}

fn trusting(executable: &[u8], oracle: bool) -> ProofPolicy<'_> {
    ProofPolicy::Trust { executable, oracle }
}

fn proof_fixture() -> ProofFixture {
    proof_fixture_of(AWK_SCRIPT, &[AWK_PROGRAM])
}

fn proof_fixture_of(script: &'static str, args: &'static [&'static str]) -> ProofFixture {
    let image = encode_checked(&prepare_checked(script, args)).bytes;
    let LoadedEntry { sources, arena, source_id, module_roots } = load_entry(script);
    drop(arena);
    let sources = Arc::new(sources);
    let digests = source_digests(&sources);
    let digest = image_digest(&image);
    let Some((_, _, ImageProof::Derived(proof))) = load_entry_image(&image, digest, None, &sources, &digests, source_id, trusting(&PROOF_EXECUTABLE, true)) else {
        panic!("a first hit derives the proof of its image");
    };
    ProofFixture { script, args, image, image_digest: digest, sources, digests, source_id, module_roots, proof }
}

impl ProofFixture {
    fn load(&self, proof: &[u8], executable: &[u8], oracle: bool) -> (VerifiedProgram, ImageRunState, ImageProof) {
        load_entry_image(&self.image, self.image_digest, Some(proof), &self.sources, &self.digests, self.source_id, trusting(executable, oracle)).expect("the image itself verifies")
    }

    fn run(&self, program: VerifiedProgram, state: ImageRunState) -> crate::runtime::eval::EvalOutput {
        let mut evaluator = script_evaluator(self.script, self.args, Arc::clone(&self.sources), self.module_roots.clone());
        let plan = evaluator.install_prepared_image(PreparedImage { program, state }).expect("the program installs");
        evaluator.eval_installed_compact_indexed_only(plan).unwrap_or_else(|_| panic!("{} runs", self.script))
    }

    fn tables(&self) -> (FullProgram, Vec<bool>, ImmediateRows) {
        let (program, _) = decode_image(&self.image, Arc::clone(&self.sources), &self.digests).unwrap();
        let (in_place, immediate) = decode_proof(&self.proof, &program, &ProofBinding { executable: &PROOF_EXECUTABLE, image_digest: self.image_digest, kind: ImageKind::Entry }).unwrap();
        (program, in_place, immediate)
    }
}

#[test]
fn only_a_hit_that_trusts_its_proof_leaves_the_entry_source_unparsed() {
    super::super::super::tests::run_with_large_stack(|| {
        let fixture = proof_fixture();
        let derived = || super::super::super::SCRIPT_DRIVERS_DERIVED.with(std::cell::Cell::get);
        for (label, proof, executable, oracle, drivers) in [
            ("trusted", Some(&fixture.proof), PROOF_EXECUTABLE, false, 0),
            ("trusted under the oracle", Some(&fixture.proof), PROOF_EXECUTABLE, true, 1),
            ("first", None, PROOF_EXECUTABLE, false, 1),
            ("another executable's proof", Some(&fixture.proof), [4; 32], false, 1),
        ] {
            let before = derived();
            let policy = trusting(&executable, oracle);
            assert!(load_entry_image(&fixture.image, fixture.image_digest, proof.map(Vec::as_slice), &fixture.sources, &fixture.digests, fixture.source_id, policy).is_some(), "{label}");
            assert_eq!(derived() - before, drivers, "{label}");
        }
    });
}

#[test]
fn a_first_hit_derives_the_proof_a_later_hit_trusts() {
    super::super::super::tests::run_with_large_stack(|| {
        let fixture = proof_fixture();
        let (program, state, outcome) = fixture.load(&fixture.proof, &PROOF_EXECUTABLE, true);
        assert_eq!(outcome, ImageProof::Trusted);
        let trusted = fixture.run(program, state);
        let expected = crate::runner::run_script(awk_options());
        assert_eq!(trusted.status, expected.status);
        assert_eq!(trusted.stdout, expected.stdout);
        assert_eq!(trusted.stderr, expected.stderr);
        assert_eq!(trusted.stdout, b"1\n");
        let (_, _, forced) = load_entry_image(&fixture.image, fixture.image_digest, Some(&fixture.proof), &fixture.sources, &fixture.digests, fixture.source_id, ProofPolicy::Full).unwrap();
        assert_eq!(forced, ImageProof::Absent, "a forced full verification neither trusts nor derives a proof");
        let Some((_, _, ImageProof::Derived(again))) = load_entry_image(&fixture.image, fixture.image_digest, None, &fixture.sources, &fixture.digests, fixture.source_id, trusting(&PROOF_EXECUTABLE, false)) else {
            panic!("a second derivation derives a proof");
        };
        assert!(again == fixture.proof, "two derivations of one image encode the same proof");
    });
}

#[test]
fn entry_image_detail_keeps_trusted_and_refused_proof_routes_identical() {
    super::super::super::tests::run_with_large_stack(|| {
        use crate::prepared_cache::receipt::capture_entry_image_details;
        let fixture = proof_fixture_of(PROOF_TABLES_SCRIPT, &[]);
        let truncated = &fixture.proof[..fixture.proof.len() - 1];
        for (proof, policy, counts, expected_outcome) in [
            (fixture.proof.as_slice(), trusting(&PROOF_EXECUTABLE, false), [1, 1, 1, 0, 1, 0], ImageProof::Trusted),
            (fixture.proof.as_slice(), trusting(&PROOF_EXECUTABLE, true), [2, 2, 1, 1, 1, 1], ImageProof::Trusted),
            (fixture.proof.as_slice(), ProofPolicy::Full, [1, 1, 0, 1, 0, 1], ImageProof::Absent),
            (truncated, trusting(&PROOF_EXECUTABLE, false), [1, 2, 1, 1, 1, 1], ImageProof::Refused(Some(fixture.proof.clone()))),
        ] {
            let load = || load_entry_image(&fixture.image, fixture.image_digest, Some(proof), &fixture.sources, &fixture.digests, fixture.source_id, policy).expect("the image itself verifies");
            let (program, state, outcome) = load();
            assert_eq!(outcome, expected_outcome);
            let baseline = fixture.run(program, state);
            let ((program, state, outcome), details) = capture_entry_image_details(load);
            assert_eq!(outcome, expected_outcome);
            let actual = fixture.run(program, state);
            assert_eq!(actual.status, baseline.status);
            assert_eq!(actual.stdout, baseline.stdout);
            assert_eq!(actual.stderr, baseline.stderr);
            assert_eq!(details.len(), 1);
            let detail = &details[0];
            assert!(detail.accepted);
            assert_eq!(detail.counts, counts);
            assert_eq!(detail.nanos.iter().sum::<u64>() + detail.residual_ns.expect("exclusive intervals reconcile"), detail.total_ns);
        }
        let (invalid, details) = capture_entry_image_details(|| load_entry_image(
            &fixture.image[..1], image_digest(&fixture.image[..1]), None, &fixture.sources, &fixture.digests, fixture.source_id, ProofPolicy::Full,
        ));
        assert!(invalid.is_none());
        assert_eq!(details.len(), 1);
        assert!(!details[0].accepted);
        assert_eq!(details[0].counts, [1, 0, 0, 0, 0, 0]);
        assert_eq!(details[0].nanos.iter().sum::<u64>() + details[0].residual_ns.expect("failed decode reconciles"), details[0].total_ns);
    });
}

#[test]
fn a_proof_of_another_executable_or_format_is_left_and_one_of_another_image_is_derived_again() {
    super::super::super::tests::run_with_large_stack(|| {
        let fixture = proof_fixture();
        let patched = |at: usize, bytes: &[u8]| {
            let mut proof = fixture.proof.clone();
            proof[at..at + bytes.len()].copy_from_slice(bytes);
            proof
        };
        let image_hash = 8 + 4 + 4 + PROOF_EXECUTABLE.len();
        let other = [4; 32];
        let foreign: [(&str, &[u8], Vec<u8>); 2] = [
            ("another executable", &other, fixture.proof.clone()),
            ("another format", &PROOF_EXECUTABLE, patched(8, &(PROOF_FORMAT_VERSION + 1).to_le_bytes())),
        ];
        for (label, executable, proof) in foreign {
            assert_eq!(fixture.load(&proof, executable, true).2, ImageProof::Foreign, "{label}");
        }
        let damaged: [(&str, Vec<u8>); 4] = [
            ("another magic", patched(0, b"XSHPRF00")),
            ("another image", patched(image_hash, &[!fixture.proof[image_hash]])),
            ("a truncated proof", fixture.proof[..fixture.proof.len() - 1].to_vec()),
            ("an extended proof", [fixture.proof.as_slice(), &[0]].concat()),
        ];
        for (label, proof) in damaged {
            assert_eq!(fixture.load(&proof, &PROOF_EXECUTABLE, true).2, ImageProof::Refused(Some(fixture.proof.clone())), "{label}");
        }
    });
}

type ProofForgery = fn(&mut Vec<bool>, &mut ImmediateRows, u32, u32) -> bool;

fn first_operand(row: &mut in_place::ImmediateRow) -> Option<&mut in_place::ImmediateOperand> {
    use in_place::ImmediateRow as R;
    match row {
        R::Let { value, .. } | R::Assign { value, .. } | R::AssignSum { value, .. } | R::Select { value, .. } | R::Return { value } => Some(value),
        _ => None,
    }
}

fn row_slot(row: &mut in_place::ImmediateRow) -> Option<&mut u32> {
    use in_place::ImmediateRow as R;
    match row {
        R::Let { slot, .. } | R::Assign { slot, .. } | R::AssignSum { slot, .. } | R::Call { slot, .. } => Some(slot),
        _ => None,
    }
}

const PROOF_FORGERIES: [(&str, ProofForgery); 15] = [
    ("an in-place table of another length", |marks, _, _, _| { marks.push(false); true }),
    ("a block table of another length", |_, table, _, _| table.blocks.pop().is_some()),
    ("a statement table of another length", |_, table, _, _| table.statements.pop().is_some()),
    ("a block starting past the rows", |_, table, _, _| {
        let rows = table.rows.len() as u32;
        table.blocks.iter_mut().find(|start| **start != IR_NONE).map(|start| *start = rows).is_some()
    }),
    ("a statement past the instructions", |_, table, tags, _| table.statements.iter_mut().find(|statement| **statement != IR_NONE).map(|statement| *statement = tags).is_some()),
    ("an end row with a statement", |_, table, _, _| {
        table.rows.iter().position(|row| *row == in_place::ImmediateRow::End).map(|row| table.statements[row] = 0).is_some()
    }),
    ("a slot past every owner's slots", |_, table, _, _| table.rows.iter_mut().find_map(row_slot).map(|slot| *slot = u32::MAX - 1).is_some()),
    ("an operand past the instructions", |_, table, tags, _| {
        table.rows.iter_mut().find_map(first_operand).map(|operand| *operand = in_place::ImmediateOperand { instruction: tags, ..*operand }).is_some()
    }),
    ("an operand node past the nodes", |_, table, _, _| {
        let nodes = table.nodes.len() as u32;
        table.rows.iter_mut().find_map(first_operand).map(|operand| operand.node = nodes).is_some()
    }),
    ("a branch body past the rows", |_, table, _, _| {
        let rows = table.rows.len() as u32;
        table.branches.first_mut().map(|branch| branch.body = rows).is_some()
    }),
    ("an if row past its branches", |_, table, _, _| {
        let branches = table.branches.len() as u32;
        table.rows.iter_mut().find_map(|row| match row { in_place::ImmediateRow::If { count, .. } => Some(count), _ => None })
            .map(|count| *count = branches + 1).is_some()
    }),
    ("an arm key past the string pool", |_, table, _, pool| table.arms.first_mut().map(|arm| arm.key = (pool, 1)).is_some()),
    ("a lazy site past the instructions", |_, table, tags, _| table.lazies.first_mut().map(|lazy| lazy.sites.0 = tags).is_some()),
    ("a counted range of no admitted block", |_, table, _, _| {
        let blocks = table.blocks.len() as u32;
        table.ranges.first_mut().map(|(body, _)| *body = blocks).is_some()
    }),
    ("a counted range past the instructions", |_, table, tags, _| table.ranges.first_mut().map(|(_, range)| range.iter = tags).is_some()),
];

#[test]
fn a_proof_naming_anything_outside_the_program_is_refused() {
    super::super::super::tests::run_with_large_stack(|| {
        let fixture = proof_fixture_of(PROOF_TABLES_SCRIPT, &[]);
        let (program, in_place, immediate) = fixture.tables();
        let binding = ProofBinding { executable: &PROOF_EXECUTABLE, image_digest: fixture.image_digest, kind: ImageKind::Entry };
        assert!(encode_tables(&in_place, &immediate, &program, &binding).unwrap() == fixture.proof, "decoded tables encode the proof again");
        let (tags, pool) = (program.store.tags.len() as u32, program.store.string_bytes.len() as u32);
        for (label, forge) in PROOF_FORGERIES {
            let (mut marks, mut table) = (in_place.clone(), immediate.clone());
            assert!(forge(&mut marks, &mut table, tags, pool), "{label}: the fixture's proof has nothing to forge");
            let forged = encode_tables(&marks, &table, &program, &binding).unwrap();
            match fixture.load(&forged, &PROOF_EXECUTABLE, true).2 {
                ImageProof::Refused(Some(derived)) => assert!(derived == fixture.proof, "{label}: the hit derives the honest proof again"),
                outcome => panic!("{label}: a forged proof gave {outcome:?}"),
            }
        }
    });
}

#[test]
fn an_in_bounds_forged_proof_is_caught_by_the_oracle_and_can_only_misroute_or_panic_without_it() {
    super::super::super::tests::run_with_large_stack(|| {
        let fixture = proof_fixture();
        let (program, in_place, immediate) = fixture.tables();
        let binding = ProofBinding { executable: &PROOF_EXECUTABLE, image_digest: fixture.image_digest, kind: ImageKind::Entry };
        for (case, marks) in [vec![false; in_place.len()], vec![true; in_place.len()]].into_iter().enumerate() {
            let mut table = immediate.clone();
            let named = table.statements.iter().enumerate().filter(|(_, statement)| **statement != IR_NONE).map(|(row, _)| row).collect::<Vec<_>>();
            assert!(named.len() > 1, "the AWK proof has statements to swap");
            table.statements.swap(named[0], named[named.len() - 1]);
            let forged = encode_tables(&marks, &table, &program, &binding).unwrap();
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fixture.load(&forged, &PROOF_EXECUTABLE, true)));
            if case == 1 {
                let (_, _, outcome) = caught.ok().expect("refusing a structurally inadmissible proof runs the full verifier");
                assert!(matches!(outcome, ImageProof::Refused(Some(_))), "the full verifier derives a replacement proof under the oracle");
            } else {
                assert!(caught.is_err(), "the oracle compares a trusted proof with the derived one");
            }
            let (program, state, outcome) = fixture.load(&forged, &PROOF_EXECUTABLE, false);
            if case == 1 {
                assert!(matches!(outcome, ImageProof::Refused(Some(_))), "normal execution also derives a replacement proof");
                let output = fixture.run(program, state);
                assert_eq!(output.status, 0);
                assert_eq!(output.stdout, b"1\n");
                assert!(output.stderr.is_empty());
            } else {
                assert_eq!(outcome, ImageProof::Trusted, "an in-bounds proof passes its bounds checks");
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fixture.run(program, state)));
            }
        }
    });
}

#[test]
fn module_requirement_schema_program_image_round_trip() {
    const SCRIPT: &str = "tests/fixtures/runtime/formal-raw-ir-requirement-schema.xsh";
    super::super::super::tests::run_with_large_stack(|| {
        let entry = prepare_checked(SCRIPT, &[]);
        let original = entry.evaluator.indexed_program.as_ref().unwrap();
        assert!(!original.store.requirement_schema_roots.is_empty());
        assert!(!original.store.schema_identities().unwrap().is_empty());
        assert!(original.store.function_parameter_schemas.iter().any(|schemas| schemas.iter().any(Option::is_some)));
        let image = encode_checked(&entry);
        let (evaluator, plan) = prepare_from_image(SCRIPT, &[], &image.bytes, ImageStage::Install).unwrap().unwrap();
        let decoded = evaluator.indexed_program.as_ref().unwrap();
        assert_eq!(decoded.store.requirement_schema_roots, original.store.requirement_schema_roots);
        assert_eq!(decoded.store.schema_identities().unwrap(), original.store.schema_identities().unwrap());
        assert_eq!(decoded.store.function_parameter_schemas, original.store.function_parameter_schemas);
        assert_eq!(reencode_installed(&evaluator, &plan), image.bytes);
    });
}

const COLLISION_SCRIPT: &str = "tests/fixtures/runtime/formal-raw-ir-collision.xsh";
const REKEY_WORKER: &str = "XSH_TEST_PROGRAM_IMAGE_REKEY_WORKER";

#[test]
fn program_image_rekeys_symbols_reallocated_to_other_spellings() {
    if std::env::var_os(REKEY_WORKER).is_none() {
        let thread = std::thread::current();
        let test_name = thread.name().expect("named test thread");
        let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .args(["--exact", test_name, "--nocapture"])
            .env(REKEY_WORKER, "1")
            .output()
            .expect("run symbol rekey regression with a private interner");
        assert!(
            output.status.success(),
            "symbol rekey regression exited with {}\n{}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        return;
    }
    super::super::super::tests::run_with_large_stack(|| {
        let (image, spellings) = {
            let entry = prepare_checked(COLLISION_SCRIPT, &[]);
            let spellings = packed_symbol_spellings(entry.evaluator.indexed_program.as_ref().unwrap());
            (encode_checked(&entry), spellings)
        };
        assert!(spellings.iter().any(|(_, text)| text.starts_with("formal_raw_ir_collision")));
        let squatters = SymbolOwner::new();
        for index in 0..spellings.len() * 4 + 4096 {
            squatters.intern(&format!("program-image-squatter-{index}"));
        }
        let taken = spellings.iter().filter(|(raw, text)| {
            let current = Name::from_symbol(Symbol::from_raw(*raw)).as_str();
            current.as_str() != text.as_str() && current.as_str().starts_with("program-image-squatter-")
        }).count();
        assert!(taken > 0, "no recorded symbol identity was reallocated to another spelling");
        let (evaluator, plan) = prepare_from_image(COLLISION_SCRIPT, &[], &image.bytes, ImageStage::Install).unwrap().expect("installation returns the prepared run");
        let decoded = packed_symbol_spellings(evaluator.indexed_program.as_ref().unwrap());
        assert_eq!(decoded.iter().map(|(_, text)| text).collect::<Vec<_>>(), spellings.iter().map(|(_, text)| text).collect::<Vec<_>>());
        assert!(decoded.iter().zip(&spellings).any(|(decoded, original)| decoded.0 != original.0));
        assert!(reencode_installed(&evaluator, &plan) == image.bytes, "the rekeyed program encodes differently");
        let actual = evaluator.eval_installed_compact_indexed_only(plan).unwrap_or_else(|_| panic!("the rekeyed program failed to execute"));
        assert_eq!((actual.status, actual.stdout.as_slice(), actual.stderr.as_slice()), (0, b"42\n".as_slice(), b"".as_slice()));
        drop(squatters);
    });
}

const EXPORTED_SCRIPT: &str = "tests/fixtures/runtime/formal-raw-ir-points.xsh";
const FEATURES_SCRIPT: &str = "formal/tests/fixtures/raw-ir-features.xsh";
const LEAN_RAW_SCHEMA: &str = "formal/Xsh/IR/Raw/Schema.lean";
const LEAN_RAW_EXPORTS: [(&str, &str, &str); 2] = [
    (EXPORTED_SCRIPT, "formal/Xsh/IR/Raw/Exported.lean", "exportedDocumentCodes"),
    (FEATURES_SCRIPT, "formal/Xsh/IR/Raw/ExportedFeatures.lean", "featuresDocumentCodes"),
];
const CHECKOUT_LABEL: &str = "/xsh";

fn relabel_checkout(document: &mut super::document::Document) {
    use super::document::Field;
    let root = std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap().to_string_lossy().into_owned();
    let mentions_root = document.iter().any(|(_, field)| match field {
        Field::Texts(texts) => texts.iter().any(|text| text.contains(root.as_str())),
        Field::Bytes(bytes) => String::from_utf8_lossy(bytes).contains(root.as_str()),
        _ => false,
    });
    if !mentions_root {
        return;
    }
    let relabel = |text: &str| text.replace(root.as_str(), CHECKOUT_LABEL);
    let mut ranges = Vec::new();
    let mut bytes = Vec::new();
    for (name, field) in document.iter_mut() {
        match (*name, field) {
            ("symbols", Field::Texts(texts)) => texts.iter_mut().for_each(|text| *text = relabel(text)),
            ("strings", Field::Rows(_, rows)) => ranges = std::mem::take(rows),
            ("stringBytes", Field::Bytes(pool)) => bytes = std::mem::take(pool),
            _ => {}
        }
    }
    let mut pool = Vec::new();
    let rows = ranges.iter().map(|range| {
        let start = range[0] as usize;
        let text = std::str::from_utf8(&bytes[start..start + range[1] as usize]).unwrap();
        let relabeled = relabel(text);
        let row = vec![u32::try_from(pool.len()).unwrap(), u32::try_from(relabeled.len()).unwrap()];
        pool.extend_from_slice(relabeled.as_bytes());
        row
    }).collect::<Vec<_>>();
    for (name, field) in document.iter_mut() {
        match (*name, field) {
            ("strings", Field::Rows(_, table)) => *table = rows.clone(),
            ("stringBytes", Field::Bytes(table)) => *table = pool.clone(),
            _ => {}
        }
    }
}

fn checked_document(path: &'static str) -> super::document::Document {
    let (sender, receiver) = std::sync::mpsc::channel();
    super::super::super::tests::run_with_large_stack(move || {
        let entry = prepare_checked(path, &[]);
        sender.send(canonical_document(entry.evaluator.indexed_program.as_ref().unwrap()).unwrap()).unwrap();
    });
    receiver.recv().unwrap()
}

const LEAN_DOCUMENT_CHUNK: usize = 1000;

fn lean_export_module(definition: &str, document: &str, point_field_word: Option<u32>) -> String {
    assert!(document.is_ascii(), "the exported raw-IR document is ASCII");
    let chunks = document.as_bytes().chunks(LEAN_DOCUMENT_CHUNK)
        .map(|chunk| std::str::from_utf8(chunk).expect("ASCII chunks are UTF-8")).collect::<Vec<_>>();
    let mut output = String::from("namespace Xsh.IR.Raw\n\n");
    for (index, chunk) in chunks.iter().enumerate() {
        output.push_str(&lean_definition(&format!("{definition}{index}"), chunk));
        output.push('\n');
    }
    let parts = (0..chunks.len()).map(|index| format!("{definition}{index}")).collect::<Vec<_>>().join(" ++ (");
    let close = ")".repeat(chunks.len() - 1);
    output.push_str(&format!("def {definition} : List Nat :=\n  {parts}{close}\n\n"));
    if let Some(word) = point_field_word {
        output.push_str(&format!("def exportedPointFieldWord : String := \"\\\"{word:08x}\\\"\"\n\n"));
    }
    output.push_str("end Xsh.IR.Raw\n");
    output
}

fn exported_point_field_word(document: &super::document::Document) -> u32 {
    use super::document::Field;
    let symbol_base = document.iter().find_map(|(name, field)| match (*name, field) {
        ("symbolBase", Field::Word(base)) => Some(*base),
        _ => None,
    }).expect("points document exports symbolBase");
    let index = document.iter().find_map(|(name, field)| match (*name, field) {
        ("symbols", Field::Texts(symbols)) => symbols.iter().position(|symbol| symbol == "x"),
        _ => None,
    }).expect("points document exports field x");
    symbol_base.checked_add(u32::try_from(index).expect("field index fits a word")).expect("field word fits")
}

fn lean_raw_ir_modules() -> Vec<(&'static str, String)> {
    let mut modules = vec![(LEAN_RAW_SCHEMA, super::document::lean_schema_module())];
    for (script, module, definition) in LEAN_RAW_EXPORTS {
        let mut document = checked_document(script);
        relabel_checkout(&mut document);
        let point_field_word = (script == EXPORTED_SCRIPT).then(|| exported_point_field_word(&document));
        modules.push((module, lean_export_module(definition, &super::document::encode(&document).unwrap(), point_field_word)));
    }
    modules
}

fn lean_module_path(path: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

#[test]
fn raw_ir_document_round_trips_and_rejects_malformed_tables() {
    use super::document::{decode, encode, Field};
    for path in [EXPORTED_SCRIPT, FEATURES_SCRIPT, COLLISION_SCRIPT, "tests/fixtures/runtime/cli-simple.xsh", AWK_SCRIPT] {
        let document = checked_document(path);
        let text = encode(&document).unwrap();
        let decoded = decode(&text, &document).unwrap();
        assert_eq!(decoded, document, "{path}: the document decodes to other tables");
        assert_eq!(encode(&decoded).unwrap(), text, "{path}: the decoded document encodes differently");
        assert!(document.iter().any(|(name, field)| *name == "tags" && matches!(field, Field::Tags(tags) if !tags.is_empty())));
    }
    let document = checked_document(EXPORTED_SCRIPT);
    let text = encode(&document).unwrap();
    let missing = text.replacen("\"driverRoot\":", "\"driverRout\":", 1);
    assert!(decode(&missing, &document).is_err());
    let duplicate = text.replacen("\"driverRoot\":", "\"driverRoot\":\"00000000\",\"driverRoot\":", 1);
    assert!(decode(&duplicate, &document).is_err());
    let short_word = text.replacen("\"sourceId\":\"0000000", "\"sourceId\":\"000000", 1);
    assert!(decode(&short_word, &document).is_err());
    let upper = text.replacen("\"symbolBase\":\"", "\"symbolBase\":\"A", 1).replacen("\"symbolBase\":\"A0", "\"symbolBase\":\"A", 1);
    assert!(decode(&upper, &document).is_err());
    let schema = text.replacen(super::document::DOCUMENT_SCHEMA, "xsh-raw-ir-v2", 1);
    assert!(decode(&schema, &document).is_err());
    let short_row = text.replacen("\"data\":[[\"", "\"data\":[[\"00000000\"],[\"", 1);
    assert!(decode(&short_row, &document).is_err());
}

#[test]
fn lean_raw_ir_modules_are_generated_from_the_rust_schema_and_export() {
    let stale = lean_raw_ir_modules().into_iter()
        .filter(|(path, text)| std::fs::read_to_string(lean_module_path(path)).ok().as_deref() != Some(text.as_str()))
        .map(|(path, _)| path).collect::<Vec<_>>();
    assert!(stale.is_empty(), "the generated Lean raw-IR modules {stale:?} are stale; run the ignored test write_lean_raw_ir_modules");
}

#[test]
#[ignore = "writes the generated Lean raw-IR schema and exported document modules"]
fn write_lean_raw_ir_modules() {
    for (path, text) in lean_raw_ir_modules() {
        std::fs::write(lean_module_path(path), text).unwrap();
    }
}

const ARCH_SCRIPT: &str = "core/arch.xsh";
const LARGEST_FILES_SCRIPT: &str = "docs/snippets/tour/02-largest-files.xsh";

struct Reconstructed {
    image: Vec<u8>,
    module_call_plans: usize,
    signature_cli: bool,
    status: u8,
    stdout: Vec<u8>,
}

fn reconstruct_and_compare(path: &'static str, args: Vec<String>) -> Reconstructed {
    let (sender, receiver) = std::sync::mpsc::channel();
    super::super::super::tests::run_with_large_stack(move || {
        let args = args.iter().map(String::as_str).collect::<Vec<_>>();
        let (image, module_call_plans, signature_cli) = {
            let entry = prepare_checked(path, &args);
            let program = entry.evaluator.indexed_program.as_ref().unwrap();
            (encode_checked(&entry), program.store.prepared_module_call_plans.len(), entry.plan.signature_cli.is_some())
        };
        let (evaluator, plan) = prepare_from_image(path, &args, &image.bytes, ImageStage::Install).unwrap().expect("installation returns the prepared run");
        assert_eq!(evaluator.indexed_program.as_ref().unwrap().store.prepared_module_call_plans.len(), module_call_plans);
        assert_eq!(plan.signature_cli.is_some(), signature_cli);
        assert!(reencode_installed(&evaluator, &plan) == image.bytes, "{path}: the decoded program encodes differently");
        let actual = evaluator.eval_installed_compact_indexed_only(plan).unwrap_or_else(|_| panic!("{path}: the decoded program failed to execute"));
        let expected = crate::runner::run_script(crate::execution::script::RunOptions {
            script: path.to_owned(),
            args: args.iter().map(|arg| (*arg).into()).collect(),
            coverage_trace_dir: None,
        });
        assert_eq!(actual.status, expected.status, "{path}: status differs");
        assert_eq!(actual.stdout, expected.stdout, "{path}: stdout differs");
        assert_eq!(actual.stderr, expected.stderr, "{path}: stderr differs");
        let mut truncated = image.bytes.clone();
        truncated.pop();
        assert!(matches!(prepare_from_image(path, &args, &truncated, ImageStage::Install), Err(ImageError::Malformed(_))));
        sender.send(Reconstructed { image: image.bytes, module_call_plans, signature_cli, status: actual.status, stdout: actual.stdout }).unwrap();
    });
    receiver.recv().unwrap()
}

#[test]
fn arch_program_image_reconstructs_its_prepared_cli_descriptor() {
    let run = reconstruct_and_compare(ARCH_SCRIPT, Vec::new());
    assert!(run.module_call_plans > 0);
    assert_eq!(run.status, 0);
    // `arch` prints the kernel's machine name, which is `arm64` on macOS
    // where Rust's target architecture is `aarch64`.
    let machine = rustix::system::uname().machine().to_string_lossy().into_owned();
    assert_eq!(String::from_utf8(run.stdout).unwrap().trim(), machine);
    let help = reconstruct_and_compare(ARCH_SCRIPT, vec!["--help".into()]);
    assert_eq!(help.image, run.image);
    assert!(help.stdout.starts_with(b"Usage: arch"));
}

#[test]
fn signature_cli_program_image_reconstructs_its_entry_plan() {
    let root = std::env::temp_dir().join(format!("xsh-program-image-largest-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    for (name, size) in [("small", 3), ("large", 40), ("middle", 17)] {
        std::fs::write(root.join(name), vec![b'x'; size]).unwrap();
    }
    let root_arg = root.to_str().unwrap().to_owned();
    let run = reconstruct_and_compare(LARGEST_FILES_SCRIPT, vec![root_arg.clone(), "--limit".into(), "2".into()]);
    assert!(run.signature_cli);
    assert_eq!(run.status, 0);
    let stdout = String::from_utf8(run.stdout).unwrap();
    let lines = stdout.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].trim_start().starts_with("40 ") && lines[0].ends_with("large"));
    assert!(lines[1].trim_start().starts_with("17 ") && lines[1].ends_with("middle"));
    let usage = reconstruct_and_compare(LARGEST_FILES_SCRIPT, vec![root_arg, "--limit".into(), "many".into()]);
    assert_ne!(usage.status, 0);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
#[ignore = "writes the AWK program image named by XSH_PROGRAM_IMAGE for the startup measurement"]
fn awk_program_image_write() {
    let path = std::env::var_os(IMAGE_PATH_ENV).expect("XSH_PROGRAM_IMAGE names the image to write");
    super::super::super::tests::run_with_large_stack(move || {
        let entry = prepare_checked(AWK_SCRIPT, &[AWK_PROGRAM]);
        let image = encode_checked(&entry);
        std::fs::write(&path, &image.bytes).unwrap();
        for (pool, size) in image.sizes.iter().filter(|(_, size)| *size > 4) {
            eprintln!("PROGRAM_IMAGE pool {pool} {size}");
        }
        eprintln!("PROGRAM_IMAGE bytes={} transfers={}", image.bytes.len(), transfer_marks(&entry.evaluator));
    });
}

#[test]
#[ignore = "runs the ordinary checked AWK start for the program image measurement"]
fn awk_program_image_checked_start() {
    super::super::super::tests::run_with_large_stack(|| {
        let output = crate::runner::run_script(awk_options());
        assert_eq!((output.status, output.stdout.as_slice(), output.stderr.as_slice()), (0, b"1\n".as_slice(), b"".as_slice()));
        print!("{}", String::from_utf8_lossy(&output.stdout));
    });
}

fn cached_start(through: ImageStage) {
    let path = std::env::var_os(IMAGE_PATH_ENV).expect("XSH_PROGRAM_IMAGE names the image to read");
    super::super::super::tests::run_with_large_stack(move || {
        let image = std::fs::read(&path).unwrap();
        let Some((evaluator, plan)) = prepare_from_image(AWK_SCRIPT, &[AWK_PROGRAM], &image, through).unwrap() else { return };
        let output = evaluator.eval_installed_compact_indexed_only(plan).unwrap_or_else(|_| panic!("decoded AWK program failed to execute"));
        assert_eq!((output.status, output.stdout.as_slice(), output.stderr.as_slice()), (0, b"1\n".as_slice(), b"".as_slice()));
        print!("{}", String::from_utf8_lossy(&output.stdout));
    });
}

#[test]
#[ignore = "runs the AWK start from the image named by XSH_PROGRAM_IMAGE for the program image measurement"]
fn awk_program_image_cached_start() {
    cached_start(ImageStage::Install);
}

#[test]
#[ignore = "loads the AWK closure for the program image phase measurement"]
fn awk_program_image_cached_load() {
    cached_start(ImageStage::Load);
}

#[test]
#[ignore = "loads and decodes the AWK image for the program image phase measurement"]
fn awk_program_image_cached_decode() {
    cached_start(ImageStage::Decode);
}

#[test]
#[ignore = "loads, decodes and verifies the AWK image for the program image phase measurement"]
fn awk_program_image_cached_verify() {
    cached_start(ImageStage::Verify);
}

fn forged_entry_installs(files: &[(&str, &str)], entry: Option<&str>, forge: impl FnOnce(&mut FullProgram, &mut ImageRunState)) -> bool {
    forged_entry_run(files, entry, &[], forge, |_, _| ()).is_some()
}

fn forged_entry_run<T>(
    files: &[(&str, &str)],
    entry: Option<&str>,
    args: &[&str],
    forge: impl FnOnce(&mut FullProgram, &mut ImageRunState),
    run: impl FnOnce(Evaluator, CompactIndexedRunPlan) -> T,
) -> Option<T> {
    let directory = tempfile::tempdir().unwrap();
    for (name, text) in files {
        std::fs::write(directory.path().join(name), text).unwrap();
    }
    let path = directory.path().join(files[0].0).to_string_lossy().into_owned();
    let image = encode_checked(&prepare_checked(&path, &[])).bytes;
    let sources = Arc::new(load_entry(&path).sources);
    let (mut program, mut state) = decode_image(&image, Arc::clone(&sources), &source_digests(&sources)).unwrap();
    if let Some(entry) = entry {
        std::fs::write(&path, entry).unwrap();
        program.sources = Arc::new(load_entry(&path).sources);
    }
    forge(&mut program, &mut state);
    FullVerifier::verify(&program).expect("the forged program is well formed");
    let forged = encode_image(&program, &state).unwrap().bytes;
    let installed = prepare_from_image(&path, args, &forged, ImageStage::Install).ok()?;
    let (evaluator, plan) = installed.expect("installation returns the prepared run");
    Some(run(evaluator, plan))
}

fn printed(evaluator: Evaluator, plan: CompactIndexedRunPlan) -> String {
    let output = evaluator.eval_installed_compact_indexed_only(plan).unwrap_or_else(|_| panic!("the installed image failed to run"));
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn function_index(program: &FullProgram, name: &str) -> usize {
    (0..program.store.functions.len())
        .find(|&index| program.store.string(program.store.functions[index].name).unwrap() == name)
        .expect("the named function is lowered")
}

fn drop_parameter_validation(program: &mut FullProgram, function: &str) {
    let params = program.store.functions[function_index(program, function)].params;
    let mut dropped = 0;
    for cold in &mut program.store.param_cold {
        if (params.start..params.start + params.len).contains(&cold.param) && cold.validation != IR_NONE {
            cold.validation = IR_NONE;
            dropped += 1;
        }
    }
    assert_ne!(dropped, 0, "{function} validates a parameter");
}

fn rename_function(program: &mut FullProgram, from: &str, to: &str) {
    assert_eq!(from.len(), to.len());
    let name = program.store.functions[function_index(program, from)].name;
    let range = program.store.strings[IrStringId::from_raw(name).unwrap().index()];
    program.store.string_bytes[range.start as usize..][..to.len()].copy_from_slice(to.as_bytes());
}

fn root_steps(program: &FullProgram) -> std::ops::Range<usize> {
    program.driver_root_steps().unwrap()
}

#[test]
fn an_image_whose_driver_runs_no_entry_statement_is_not_installed() {
    super::super::super::tests::run_with_large_stack(|| {
        assert!(forged_entry_installs(&[("entry.xsh", "")], None, |_, _| {}));
        assert!(!forged_entry_installs(&[("entry.xsh", "")], Some("print \"x\"\n"), |_, _| {}));
    });
}

#[test]
fn an_image_whose_driver_step_names_another_source_is_not_installed() {
    super::super::super::tests::run_with_large_stack(|| {
        let files = [("entry.xsh", "#23456789012\nuse helper_mod_x\n"), ("helper_mod_x.xsh", "##! H.\n## Q.\nexport let q = 1\n")];
        assert!(!forged_entry_installs(&files, None, |program, _| {
            let step = program.store.driver_steps[root_steps(program).start];
            let helper = program.sources.files().iter().position(|file| file.name().ends_with("helper_mod_x.xsh")).expect("the helper source");
            program.store.location_sources[IrLocationId::from_raw(step.location).expect("a step location").index()] = SourceId::new(helper);
        }));
    });
}

#[test]
fn an_image_whose_explicit_main_call_is_forged_to_skip_is_not_installed() {
    super::super::super::tests::run_with_large_stack(|| {
        let forwarding = "proc main(...a: List[Str]) [io] { print a.join(\",\") }\nmain(@args)\n";
        let explicit = "proc main(...a: List[Str]) [io] { print a.join(\",\") }\nmain( args)\n";
        assert!(forged_entry_installs(&[("entry.xsh", forwarding)], None, |_, _| {}));
        assert!(!forged_entry_installs(&[("entry.xsh", forwarding)], Some(explicit), |program, state| {
            assert_eq!(program.store.driver_steps[root_steps(program).end - 1].tag, FullDriverTag::Skip);
            program.script_driver.tail = ScriptTail::MainCall;
            state.skip_final_main = false;
        }));
    });
}

#[test]
fn an_image_whose_declared_main_is_not_lowered_is_not_installed() {
    super::super::super::tests::run_with_large_stack(|| {
        let script = "proc helper() [io] { print \"h\" }\nproc main(a: List[Str] = [\"x\"]) [io] { print a.join(\",\") }\nmain(args)\n";
        assert!(!forged_entry_installs(&[("entry.xsh", script)], None, |program, _| {
            let _symbols = program.symbols.enter();
            let index = |program: &FullProgram, name: &str| (0..program.store.functions.len())
                .find(|&index| program.store.string(program.store.functions[index].name).unwrap() == name).unwrap();
            let (helper, main) = (index(program, "helper"), index(program, "main"));
            program.store.functions[main].name = program.store.functions[helper].name;
        }));
    });
}

#[test]
fn an_image_whose_script_argument_kind_disagrees_with_main_is_not_installed() {
    super::super::super::tests::run_with_large_stack(|| {
        let text = "print ${args.join(\",\")}\n";
        let bytes = "proc main(...argv: List[Bytes]) [io] { print ${argv.len()} }\n";
        assert!(forged_entry_installs(&[("entry.xsh", bytes)], None, |_, state| assert!(state.byte_arguments)));
        assert!(!forged_entry_installs(&[("entry.xsh", text)], None, |_, state| state.byte_arguments = true));
        assert!(!forged_entry_installs(&[("entry.xsh", bytes)], None, |_, state| state.byte_arguments = false));
    });
}

fn command_with_parameters(command: &crate::modules::cli::SignatureCommand, edit: impl FnOnce(&mut Vec<crate::modules::cli::SignatureParameter>)) -> crate::modules::cli::SignatureCommand {
    let (parameters, description) = command.parser.image_inputs();
    let mut parameters = parameters.to_vec();
    edit(&mut parameters);
    let metadata = crate::sema::cli_entry::CliEntryMetadata { name: command.parser.name.clone(), help: command.parser.help.clone() };
    let parser = crate::modules::cli::PreparedSignatureCli::prepare(parameters, description.to_owned(), &metadata, command.parser.span)
        .expect("the forged command line still prepares");
    crate::modules::cli::SignatureCommand { path: command.path.clone(), summary: command.summary.clone(), parser }
}

fn forge_first_command(program: &FullProgram, state: &mut ImageRunState, edit: impl FnOnce(&mut Vec<crate::modules::cli::SignatureParameter>)) {
    let _symbols = program.symbols.enter();
    let cli = state.signature_cli.as_mut().expect("the entry declares a command line");
    cli.commands.commands[0] = command_with_parameters(&cli.commands.commands[0], edit);
}

fn named_function(program: &FullProgram, name: &str) -> Name {
    let _symbols = program.symbols.enter();
    (0..program.store.functions.len()).find_map(|index| {
        let spelling = program.store.string(program.store.functions[index].name).unwrap();
        (spelling == name).then(|| Name::intern(spelling))
    }).expect("the named function is lowered")
}

fn empty_command_line() -> ImageSignatureCli {
    ImageSignatureCli {
        commands: crate::modules::cli::PreparedSignatureCommands { commands: Vec::new(), description: String::new(), span: crate::runtime::eval::zero_span() },
        functions: Vec::new(),
        statements: Vec::new(),
        preparation: ImageCliPreparation::Eager,
    }
}

#[test]
fn an_image_whose_command_line_is_not_declared_by_its_source_is_not_installed() {
    super::super::super::tests::run_with_large_stack(|| {
        let plain = "print \"a\"\nprint \"b\"\n";
        assert!(forged_entry_installs(&[("entry.xsh", plain)], None, |_, state| assert!(state.signature_cli.is_none())));
        assert!(!forged_entry_installs(&[("entry.xsh", plain)], None, |_, state| {
            state.signature_cli = Some(empty_command_line());
            state.auto_main_required = true;
        }));
        let bytes = "let tag = \"v1\"\nproc main(...argv: List[Bytes]) [io] { print ${argv.len()} }\n";
        assert!(!forged_entry_installs(&[("entry.xsh", bytes)], None, |_, state| {
            state.signature_cli = Some(empty_command_line());
            state.auto_main_required = true;
        }));
        let declared = "cli main(word: Str = \"w\") [io] { print $word }\n";
        assert!(forged_entry_installs(&[("entry.xsh", declared)], None, |_, state| assert!(state.signature_cli.is_some())));
        assert!(!forged_entry_installs(&[("entry.xsh", declared)], None, |_, state| {
            state.signature_cli = None;
            state.auto_main_required = false;
        }));
    });
}

#[test]
fn an_image_whose_command_parameters_disagree_with_the_entry_signature_is_not_installed() {
    use crate::modules::cli::SignatureDefault;
    use crate::runtime::value::Value;
    super::super::super::tests::run_with_large_stack(|| {
        let list = "cli main(xs: List[Int] = [1]) [io] { print ${xs[0] + 1} }\n";
        assert!(forged_entry_installs(&[("entry.xsh", list)], None, |_, _| {}));
        assert!(!forged_entry_installs(&[("entry.xsh", list)], None, |program, state| forge_first_command(program, state, |parameters| {
            parameters[0].type_name = "List[Str]".into();
            parameters[0].default = Some(SignatureDefault::Value(Value::List(vec![Value::Str("evil".into())])));
        })));
        let required = "cli main(x: Int) [io] { print ${x + 1} }\n";
        assert!(!forged_entry_installs(&[("entry.xsh", required)], None, |program, state| forge_first_command(program, state, |parameters| {
            parameters[0].default = Some(SignatureDefault::Computed("0".into()));
        })));
        assert!(!forged_entry_installs(&[("entry.xsh", required)], None, |program, state| forge_first_command(program, state, |parameters| {
            parameters[0].type_name = "Str".into();
        })));
        assert!(!forged_entry_installs(&[("entry.xsh", required)], None, |program, state| forge_first_command(program, state, |parameters| {
            parameters.push(crate::modules::cli::SignatureParameter { name: "y".into(), ..parameters[0].clone() });
        })));
    });
}

#[test]
fn an_image_whose_command_table_names_other_functions_or_statements_is_not_installed() {
    super::super::super::tests::run_with_large_stack(|| {
        let helper = "proc helper(xs: List[Int]) [io] { print ${xs[0] + 1} }\nproc poly(x) [io] { print \"poly\" }\ncli main(xs: List[Int] = [1]) [io, error] { helper(xs)\n  poly(1) }\n";
        assert!(forged_entry_installs(&[("entry.xsh", helper)], None, |_, _| {}));
        for target in ["helper", "poly"] {
            assert!(!forged_entry_installs(&[("entry.xsh", helper)], None, |program, state| {
                state.signature_cli.as_mut().unwrap().functions[0] = named_function(program, target);
            }), "{target}");
        }
        let pair = "cli main first() [io] { print \"first\" }\ncli main second(x: Int = 2) [io] { print ${x} }\n";
        assert!(forged_entry_installs(&[("entry.xsh", pair)], None, |_, _| {}));
        assert!(!forged_entry_installs(&[("entry.xsh", pair)], None, |_, state| {
            let cli = state.signature_cli.as_mut().unwrap();
            cli.functions[1] = cli.functions[0];
        }));
        assert!(!forged_entry_installs(&[("entry.xsh", pair)], None, |_, state| {
            let cli = state.signature_cli.as_mut().unwrap();
            cli.statements[1] = cli.statements[0];
        }));
        assert!(!forged_entry_installs(&[("entry.xsh", pair)], None, |_, state| {
            let cli = state.signature_cli.as_mut().unwrap();
            cli.commands.commands.swap(0, 1);
        }));
    });
}

#[test]
fn a_generic_contract_that_quantifies_nothing_is_refused() {
    use crate::runtime::eval::indexed::full::schema::FullSchemeTypeTag;
    super::super::super::tests::run_with_large_stack(|| {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("entry.xsh");
        std::fs::write(&path, "let wide: Any = 1\npure keep(value) { value }\n").unwrap();
        let entry = prepare_checked(&path.to_string_lossy(), &[]);
        let mut program = FullProgram::clone(entry.evaluator.indexed_program.as_ref().unwrap());
        FullVerifier::verify(&program).unwrap();
        let _symbols = program.symbols.enter();
        let keep = (0..program.store.functions.len())
            .find(|&index| program.store.string(program.store.functions[index].name).unwrap() == "keep").expect("keep is lowered");
        let FullCallableContract::Scheme(scheme) = program.store.functions[keep].contract else { panic!("keep is generic") };
        let any = (0..program.store.semantic.type_count()).map(|index| TypeId::new(index).unwrap())
            .find(|&id| program.store.semantic.to_type(id).is_ok_and(|ty| ty == Type::Any)).expect("the program interns Any");
        assert_eq!(program.store.scheme_type_parameters.len(), 1);
        program.store.scheme_type_parameters.clear();
        program.store.schemes[scheme.index()].type_parameters = IrRange::new(0, 0);
        for node in &mut program.store.scheme_types {
            if node.tag == FullSchemeTypeTag::Parameter {
                node.tag = FullSchemeTypeTag::Ground;
                node.first = any.raw();
            }
        }
        let error = FullVerifier::verify(&program).expect_err("a scheme contract without binders verifies");
        assert!(error.message.contains("quantifies nothing"), "{}", error.message);
    });
}

fn forge_cli_plan(program: &mut FullProgram, edit: impl FnOnce(&mut crate::modules::cli::CliDescriptorPlan)) {
    let _symbols = program.symbols.enter();
    let [plan] = program.store.prepared_module_call_plans.as_mut_slice() else { panic!("the entry prepares one CLI plan") };
    let crate::runtime::eval::ModuleCallPlan::SignatureCli(plan) = Arc::make_mut(plan);
    edit(Arc::make_mut(plan));
}

#[test]
fn an_image_whose_cli_plan_no_fresh_build_produces_is_not_installed() {
    use crate::runtime::value::Value;
    super::super::super::tests::run_with_large_stack(|| {
        let script = "const SCHEMA = {gnu: {prog: \"demo\", status: 2}, n: {kind: \"Int\", default: 1}}\nlet opts = cli.parse([], SCHEMA)?\nprint ${opts.n + 1}\n";
        assert!(forged_entry_installs(&[("entry.xsh", script)], None, |_, _| {}));
        let forgeries = [("n", "default", Value::Str("evil".into())), ("n", "default", Value::Null), ("gnu", "status", Value::Int(300))];
        for (option, field, value) in forgeries {
            let label = format!("{option}.{field} = {value:?}");
            assert!(!forged_entry_installs(&[("entry.xsh", script)], None, |program, _| {
                forge_cli_plan(program, |plan| plan.forge_descriptor(option, field, value));
            }), "{label}");
        }
    });
}

fn repeat_first_parameter(program: &FullProgram, state: &mut ImageRunState) {
    let _symbols = program.symbols.enter();
    let cli = state.signature_cli.as_mut().expect("the entry declares a command line");
    let parser = cli.commands.commands[0].parser.clone();
    let parameter = parser.image_inputs().0[0].clone();
    cli.commands.commands[0].parser = parser.with_unprepared_parameters(vec![parameter.clone(), parameter]);
    cli.preparation = ImageCliPreparation::Selected(Some(0));
}

#[test]
fn an_image_or_cli_index_whose_command_repeats_a_parameter_is_refused() {
    super::super::super::tests::run_with_large_stack(|| {
        let declared = "cli main(word: Str = \"w\") [io] { print $word }\n";
        assert!(!forged_entry_installs(&[("entry.xsh", declared)], None, |program, state| repeat_first_parameter(program, state)));
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("entry.xsh");
        std::fs::write(&path, declared).unwrap();
        let entry = prepare_checked(&path.to_string_lossy(), &[]);
        let mut state = entry.evaluator.image_run_state(&entry.plan, false).unwrap();
        repeat_first_parameter(entry.evaluator.indexed_program.as_ref().unwrap(), &mut state);
        let index = encode_run_state(&state).unwrap();
        assert!(crate::runtime::eval::PreparedCliIndex::decode(&index).is_none(), "a CLI index with a repeated parameter decodes");
    });
}

#[test]
fn a_guarded_contract_without_binders_has_no_ground_signature() {
    use crate::runtime::eval::indexed::full::schema::FullSchemeTypeTag;
    super::super::super::tests::run_with_large_stack(|| {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("entry.xsh");
        std::fs::write(&path, "let wide: Any = 1\npure render(value) -> Str { if value == null { \"\" } else { f\"{value}\" } }\n").unwrap();
        let entry = prepare_checked(&path.to_string_lossy(), &[]);
        let mut program = FullProgram::clone(entry.evaluator.indexed_program.as_ref().unwrap());
        let _symbols = program.symbols.enter();
        let render = (0..program.store.functions.len())
            .find(|&index| program.store.string(program.store.functions[index].name).unwrap() == "render").expect("render is lowered");
        let FullCallableContract::Scheme(scheme) = program.store.functions[render].contract else { panic!("render is generic") };
        assert_ne!(program.store.schemes[scheme.index()].guards.len, 0, "render guards its parameter");
        let key = LoweredFunctionKey::Name(Name::intern("render"));
        assert!(program.verified_callable_type(key, CallableKind::Pure).is_none());
        let any = (0..program.store.semantic.type_count()).map(|index| TypeId::new(index).unwrap())
            .find(|&id| program.store.semantic.to_type(id).is_ok_and(|ty| ty == Type::Any)).expect("the program interns Any");
        let root = program.store.schemes[scheme.index()].type_parameters;
        let (start, removed) = (root.start as usize, root.len as usize);
        assert_ne!(removed, 0, "render quantifies a type");
        program.store.scheme_type_parameters.drain(start..start + removed);
        for parameter in &mut program.store.scheme_type_parameters {
            parameter.binder -= root.len;
        }
        program.store.schemes[scheme.index()].type_parameters = IrRange::new(root.start, 0);
        let shift = |range: &mut IrRange| if range.start as usize > start { range.start -= root.len };
        for other in &mut program.store.schemes {
            shift(&mut other.type_parameters);
        }
        for guard in &mut program.store.scheme_guards {
            shift(&mut guard.type_parameters);
            guard.binding_starts[0] -= root.len;
        }
        for node in &mut program.store.scheme_types {
            if node.tag == FullSchemeTypeTag::Parameter {
                if (node.first as usize) < removed {
                    node.tag = FullSchemeTypeTag::Ground;
                    node.first = any.raw();
                } else {
                    node.first -= root.len;
                }
            }
        }
        FullVerifier::verify(&program).expect("a guarded contract without binders verifies");
        assert!(program.verified_callable_type(key, CallableKind::Pure).is_none(), "a guarded contract reports a ground signature");
    });
}

#[test]
fn an_image_that_runs_a_generic_main_automatically_is_not_installed() {
    super::super::super::tests::run_with_large_stack(|| {
        let generic = "proc main(x)            [io] { print \"m\" }\n";
        let declared = "proc main(x: Str = \"a\") [io] { print \"m\" }\n";
        assert_eq!(generic.len(), declared.len());
        assert!(forged_entry_installs(&[("entry.xsh", declared)], None, |_, _| {}));
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("entry.xsh");
        std::fs::write(&path, generic).unwrap();
        let path = path.to_string_lossy().into_owned();
        let entry = prepare_checked(&path, &["a"]);
        assert!(entry.evaluator.image_run_state(&entry.plan, false).is_none(), "a generic main is stored");
        let program = entry.evaluator.indexed_program.as_ref().unwrap();
        let main = program.function_view(LoweredFunctionKey::Name(Name::intern("main")), CallableKind::Proc).unwrap().expect("main is lowered");
        assert!(program.function_requires_invocation(main.index).unwrap(), "main is generic");
        let state = ImageRunState { signature_cli: None, byte_arguments: false, auto_main_required: true, skip_final_main: false };
        let image = encode_image(program, &state).unwrap().bytes;
        let sources = Arc::new(load_entry(&path).sources);
        let (mut program, state) = decode_image(&image, Arc::clone(&sources), &source_digests(&sources)).unwrap();
        std::fs::write(&path, declared).unwrap();
        program.sources = Arc::new(load_entry(&path).sources);
        let image = encode_image(&program, &state).unwrap().bytes;
        assert!(prepare_from_image(&path, &[], &image, ImageStage::Install).is_err(), "the generic main installs as the declared one");
    });
}

#[test]
fn a_stored_subcommand_binds_only_what_its_parameter_types_admit() {
    super::super::super::tests::run_with_large_stack(|| {
        let script = "cli main sub(xs: List[Int] = [1]) [io] { print ${xs.len()} }\n";
        let files = [("entry.xsh", script)];
        assert_eq!(forged_entry_run(&files, None, &["sub", "--xs", "2"], |_, _| {}, printed).as_deref(), Some("2\n"));
        fn optional_value(program: &mut FullProgram, state: &mut ImageRunState) {
            forge_first_command(program, state, |parameters| parameters[0].metadata.form = Some("--xs[=N]".into()));
        }
        let run = forged_entry_run(&files, None, &["sub", "--xs"], |program, state| {
            drop_parameter_validation(program, "main sub");
            optional_value(program, state);
        }, printed);
        assert_eq!(run, None, "a forged optional value binds the default list as an element");
        assert_eq!(forged_entry_run(&files, None, &["sub", "--xs"], optional_value, printed), None, "a malformed stored form is read");
        assert_eq!(forged_entry_run(&files, None, &["sub", "--xs", "2"], |program, _| drop_parameter_validation(program, "main sub"), printed), None,
            "a subcommand runs without its parameter validation");
    });
}

#[test]
fn a_stored_group_entry_with_parameters_no_fresh_build_accepts_is_not_installed() {
    super::super::super::tests::run_with_large_stack(|| {
        let group = |rest: &str| format!("cli main sub({rest}) [io] {{ print \"sub\" }}\ncli main sux leaf() [io] {{ print \"leaf\" }}\n");
        let forge = |rename: bool| move |program: &mut FullProgram, state: &mut ImageRunState| {
            if rename {
                rename_function(program, "main sux leaf", "main sub leaf");
            }
            let _symbols = program.symbols.enter();
            let cli = state.signature_cli.as_mut().unwrap();
            cli.functions[1] = Name::intern("main sub leaf");
            cli.commands.commands[1].path = vec!["sub".into(), "leaf".into()];
        };
        let empty = group("");
        let renamed = empty.replace("sux", "sub");
        assert_eq!(forged_entry_run(&[("entry.xsh", &empty)], Some(&renamed), &["sub", "leaf"], forge(true), printed).as_deref(), Some("leaf\n"));
        let paths = group("...xs: List[Path]");
        let renamed = paths.replace("sux", "sub");
        assert_eq!(forged_entry_run(&[("entry.xsh", &paths)], Some(&renamed), &["sub", "evil"], forge(true), printed), None,
            "a group entry binds its unmatched words as a List[Path]");
        assert_eq!(forged_entry_run(&[("entry.xsh", &paths)], Some(&renamed), &["sub", "evil"], |program, state| {
            drop_parameter_validation(program, "main sub");
            forge(true)(program, state);
        }, printed), None, "a group entry binds its unmatched words without validation");
    });
}

#[test]
fn honest_images_with_large_regexes_install() {
    super::super::super::tests::run_with_large_stack(|| {
        let aliased = "const R = rx\"a{500}{600}\"\nconst A = [R, R, R, R]\nprint ${A.len()}\n";
        let distinct = "let xs = [rx\"a{500}{600}\", rx\"b{500}{600}\", rx\"c{500}{600}\", rx\"d{500}{600}\"]\nprint ${xs.len()}\n";
        for script in [aliased, distinct] {
            assert_eq!(forged_entry_run(&[("entry.xsh", script)], None, &[], |_, _| {}, printed).as_deref(), Some("4\n"), "{script}");
        }
    });
}

struct VerdictRandom(u64);

impl VerdictRandom {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) % limit as u64) as usize
    }
}

fn forge_section(section: &mut [u8], random: &mut VerdictRandom) {
    let words = section.len() / 4;
    let at = random.below(section.len());
    match random.below(if words < 2 { 2 } else { 6 }) {
        0 => section[at] ^= 1 << random.below(8),
        1 => section[at] = section[at].wrapping_add([1, 255][random.below(2)]),
        choice => {
            let (left, right) = (random.below(words) * 4, random.below(words) * 4);
            let words = if choice == 5 { (section.len() - left.max(right)).min(16) } else { 4 };
            let copied = section[left..left + words].to_vec();
            if choice == 2 { section.copy_within(right..right + words, left); }
            section[right..right + words].copy_from_slice(&copied);
        }
    }
}

fn image_verdict(image: &[u8], sources: &Arc<SourceMap>, digests: &SourceDigests) -> String {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match decode_image(image, Arc::clone(sources), digests) {
        Err(_) => "undecodable".to_owned(),
        Ok((program, _)) => match FullVerifier::verify_image(program, ImageKind::Entry) {
            Ok(_) => "accepted".to_owned(),
            Err(error) => format!("refused: {}", error.message.replace('\n', " ")),
        },
    }));
    outcome.unwrap_or_else(|panic| format!("panicked: {}", panic.downcast_ref::<String>().map_or_else(|| panic.downcast_ref::<&str>().copied().unwrap_or(""), String::as_str)))
}

fn program_verdicts(path: &str, forgeries: usize) -> String {
    use std::fmt::Write as _;
    use std::hash::{Hash as _, Hasher as _};
    let Ok((image, sources)) = std::panic::catch_unwind(|| {
        let entry = prepare_checked(path, &[]);
        (encode_checked(&entry), Arc::clone(&entry.evaluator.indexed_program.as_ref().unwrap().sources))
    }) else {
        return format!("{path}\tnot prepared\n");
    };
    let digests = source_digests(&sources);
    let mut lines = format!("{path}\tstored\t{}\n", image_verdict(&image.bytes, &sources, &digests));
    let mut start = image.bytes.len() - image.sizes.iter().map(|(_, size)| size).sum::<usize>();
    for &(name, size) in &image.sizes {
        let section = start..start + size;
        start = section.end;
        let mut hasher = rustc_hash::FxHasher::default();
        image.bytes[section.clone()].hash(&mut hasher);
        let hash = hasher.finish();
        if name == "source digests" || size <= 4 { continue; }
        let mut random = VerdictRandom(hash);
        for index in 0..forgeries {
            let mut forged = image.bytes.clone();
            forge_section(&mut forged[section.clone()], &mut random);
            if forged != image.bytes {
                writeln!(lines, "{path}\t{name}\t{hash:016x}\t{index}\t{}", image_verdict(&forged, &sources, &digests)).unwrap();
            }
        }
    }
    lines
}

/// Two revisions whose verifiers refuse the same programs write the same file.
#[test]
#[ignore = "writes a verdict for each forged image to XSH_VERDICTS"]
fn write_forged_image_verdicts() {
    let output = std::env::var("XSH_VERDICTS").expect("XSH_VERDICTS names the output file");
    let forgeries = std::env::var("XSH_VERDICT_FORGERIES").map_or(8, |count| count.parse().unwrap());
    let mut paths = std::env::var("XSH_VERDICT_PROGRAMS").map_or_else(
        |_| std::fs::read_dir("tests/xsh").unwrap().map(|entry| entry.unwrap().path().to_str().unwrap().to_owned()).filter(|path| path.ends_with(".xsh")).collect::<Vec<_>>(),
        |list| list.split(':').map(str::to_owned).collect(),
    );
    paths.sort();
    std::panic::set_hook(Box::new(|_| {}));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let verdicts = paths.iter().map(|_| std::sync::Mutex::new(String::new())).collect::<Vec<_>>();
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from).min(12) {
            std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(scope, || {
                while let Some(index) = Some(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).filter(|&index| index < paths.len()) {
                    *verdicts[index].lock().unwrap() = program_verdicts(&paths[index], forgeries);
                }
            }).unwrap();
        }
    });
    drop(std::panic::take_hook());
    std::fs::write(output, verdicts.into_iter().map(|lines| lines.into_inner().unwrap()).collect::<String>()).unwrap();
}
