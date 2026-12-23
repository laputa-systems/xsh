use super::*;
use super::super::{FullVerifier, VerifiedProgram};
use crate::prepared_cache::receipt::{ImagePhase, image_phase};
use crate::runtime::eval::prepared_image::{ImageProof, ProofPolicy};
use crate::runtime::eval::indexed::full::in_place::{
    CallStore, ImmediateArm, ImmediateBranch, ImmediateLazy, ImmediateNode, ImmediateOperand, ImmediateRange, ImmediateRow, OperandMode,
};

/// The format of the proof section beside a stored entry image. A proof of
/// another format is ignored and the hit runs the full verifier.
pub(in crate::runtime::eval::indexed::full) const PROOF_FORMAT_VERSION: u32 = 1;

const PROOF_MAGIC: &[u8; 8] = b"XSHPRF01";

image_unit_enums! {
    OperandMode { InPlace, Atom, Lazy }
    CallStore { Let, Assign, AssignInt, Return }
    crate::runtime::eval::LoweredStrPredicate { StartsWith, EndsWith }
}

image_structs! {
    ImmediateOperand { instruction, mode, node }
    ImmediateBranch { condition, body }
    ImmediateArm { key, body }
    ImmediateLazy { and, left, right, sites, span }
    ImmediateRange { iter, start, end, span }
    ImmediateRows { blocks, rows, statements, branches, arms, lazies, nodes, ranges }
}

image_enums! {
    ImmediateRow {
        End = 0,
        Let { slot, value } = 1,
        Assign { slot, op, value, singleton, span } = 2,
        AssignSum { slot, value, right, sum_span, span } = 3,
        If { branches, count, else_body } = 4,
        Select { tag, value, arms, count, fallback, span } = 5,
        Return { value } = 6,
        Break = 7,
        Continue = 8,
        Frames = 9,
        Call { store, slot, op, value, span } = 10,
    }
    ImmediateNode {
        Int(value) = 0,
        IntSlot { slot, span } = 1,
        IntBinary { op, left, right, span } = 2,
        IntField { slot, field, span } = 3,
        IntListIndex { slot, index, span } = 4,
        IntByteAt { slot, index, default, span } = 5,
        IntByteLen { slot, span } = 6,
        IntCountLines { slot, span } = 7,
        Bool(value) = 8,
        BoolSlot(slot) = 9,
        BoolNot(value) = 10,
        IntCompare { op, left, right } = 11,
        StrPredicate { slot, predicate, needle, span } = 12,
        StrContains { slot, needle, span } = 13,
        TrimEmpty { slot, span } = 14,
        TrimStrPredicate { slot, predicate, needle, span } = 15,
        Str(value) = 16,
        Param(slot) = 17,
        Binary { op, left, right, span } = 18,
    }
}

/// What a proof section binds besides its tables: the executable that
/// derived it and the exact image bytes it proves.
pub(in crate::runtime::eval::indexed::full) struct ProofBinding<'a> {
    pub(in crate::runtime::eval::indexed::full) executable: &'a [u8],
    pub(in crate::runtime::eval::indexed::full) image: &'a [u8],
}

fn put_binding(binding: &ProofBinding<'_>, output: &mut ImageWriter) -> ImageResult<()> {
    output.raw(binding.executable)?;
    output.bytes.extend_from_slice(blake3::hash(binding.image).as_bytes());
    Ok(())
}

/// Encodes the semantic proof the full verifier installed in `program`.
pub(in crate::runtime::eval::indexed::full) fn encode_proof(program: &FullProgram, binding: &ProofBinding<'_>) -> ImageResult<Vec<u8>> {
    let Some(marks) = program.store.in_place.get() else { return unsupported("the program has no installed proof") };
    encode_tables(&marks.in_place, &marks.immediate, program, binding)
}

/// Encodes proof tables of `program`, whose symbols and sources they name.
pub(in crate::runtime::eval::indexed::full) fn encode_tables(
    in_place: &[bool], immediate: &ImmediateRows, program: &FullProgram, binding: &ProofBinding<'_>,
) -> ImageResult<Vec<u8>> {
    let _symbols = program.symbol_owner().enter();
    let mut collector = ImageWriter { symbols: SymbolCanon::Collect(rustc_hash::FxHashSet::default()), sources: Some(Arc::clone(&program.sources)), ..ImageWriter::default() };
    immediate.put(&mut collector)?;
    let SymbolCanon::Collect(names) = collector.symbols else { unreachable!("the collector keeps its mode") };
    let table = spelling_ordered(names);
    let first = first_dynamic_symbol();
    let canonical = table.iter().enumerate().map(|(index, name)| {
        u32::try_from(index).ok().and_then(|index| first.checked_add(index)).map(|word| (name.symbol().raw(), word))
            .map_or_else(|| unsupported("the symbol table exceeds the symbol word space"), Ok)
    }).collect::<ImageResult<FxHashMap<u32, u32>>>()?;
    let mut output = ImageWriter { symbols: SymbolCanon::Canonical(canonical), sources: Some(Arc::clone(&program.sources)), ..ImageWriter::default() };
    output.bytes.extend_from_slice(PROOF_MAGIC);
    output.u32(PROOF_FORMAT_VERSION);
    put_binding(binding, &mut output)?;
    table.iter().map(|name| name.as_str().as_str().to_owned()).collect::<Vec<String>>().put(&mut output)?;
    in_place.to_vec().put(&mut output)?;
    immediate.put(&mut output)?;
    Ok(output.bytes)
}

/// Decodes a proof section of `program` bound to `binding`, refusing one of
/// another format, executable or image, and one whose spans leave the
/// program's sources. The tables are not yet checked against the store.
pub(in crate::runtime::eval::indexed::full) fn decode_proof(bytes: &[u8], program: &FullProgram, binding: &ProofBinding<'_>) -> ImageResult<(Vec<bool>, ImmediateRows)> {
    let mut input = ImageReader::with_sources(bytes, &program.sources);
    if &input.array::<8>()? != PROOF_MAGIC {
        return malformed("proof magic differs");
    }
    if input.u32()? != PROOF_FORMAT_VERSION {
        return malformed("proof format differs");
    }
    if input.raw()? != binding.executable {
        return malformed("proof was derived by another executable");
    }
    if input.array::<32>()? != *blake3::hash(binding.image).as_bytes() {
        return malformed("proof belongs to another image");
    }
    let table = Vec::<String>::take(&mut input)?;
    if !table.is_sorted_by(|left, right| left < right) {
        return malformed("proof symbol table is not strictly ordered by spelling");
    }
    let symbols = program.symbol_owner();
    let _current = symbols.enter();
    input.symbols = Some(table.iter().map(|text| {
        let name = symbols.intern(text);
        if name.is_preloaded() { malformed(format!("proof symbol `{text}` is a preloaded spelling")) } else { Ok(name) }
    }).collect::<ImageResult<Vec<_>>>()?);
    let in_place = Vec::<bool>::take(&mut input)?;
    let immediate = ImmediateRows::take(&mut input)?;
    input.finish()?;
    Ok((in_place, immediate))
}

fn derived_by_another_executable(bytes: &[u8], executable: &[u8]) -> bool {
    let mut input = ImageReader::new(bytes);
    input.array::<8>().is_ok_and(|magic| &magic == PROOF_MAGIC)
        && (input.u32().is_ok_and(|version| version != PROOF_FORMAT_VERSION) || input.raw().is_ok_and(|bound| bound != executable))
}

/// Whether `bytes` decodes to the proof the full verifier installed in
/// `program`.
fn round_trips(bytes: &[u8], program: &FullProgram, binding: &ProofBinding<'_>) -> bool {
    let Some(marks) = program.store.in_place.get() else { return false };
    decode_proof(bytes, program, binding).is_ok_and(|(in_place, immediate)| in_place == marks.in_place && immediate == marks.immediate)
}

/// Decodes a stored entry image and verifies it as `policy` allows: with the
/// structural verifier and `proof`, the proof section stored beside it, or
/// with the full verifier, deriving a proof section to store.
pub(in crate::runtime::eval) fn load_entry_image(
    image: &[u8], proof: Option<&[u8]>, sources: &Arc<SourceMap>, digests: &SourceDigests, policy: ProofPolicy<'_>,
) -> Option<(VerifiedProgram, ImageRunState, ImageProof)> {
    let (program, state) = image_phase(ImagePhase::Decode, || decode_image(image, Arc::clone(sources), digests)).ok()?;
    let ProofPolicy::Trust { executable, oracle } = policy else {
        return Some((FullVerifier::verify_entry_image(program).ok()?, state, ImageProof::Absent));
    };
    let binding = ProofBinding { executable, image };
    let (program, refused) = match proof {
        None => (program, false),
        Some(persisted) => {
            let trusted = FullVerifier::trust_entry_image(program, |program| {
                decode_proof(persisted, program, &binding).map_err(|error| IrVerifyError::new(format!("{error:?}")))
            });
            match trusted {
                Ok(program) => {
                    if oracle {
                        assert_derived(image, persisted, sources, digests, &binding);
                    }
                    return Some((program, state, ImageProof::Trusted));
                }
                Err((program, _)) if derived_by_another_executable(persisted, executable) => {
                    return Some((FullVerifier::verify_entry_image(program).ok()?, state, ImageProof::Foreign));
                }
                Err((program, _)) => (program, true),
            }
        }
    };
    let program = FullVerifier::verify_entry_image(program).ok()?;
    let derived = encode_proof(program.program(), &binding).ok();
    if oracle && let Some(derived) = &derived {
        assert!(round_trips(derived, program.program(), &binding), "XSH_PREPARED_CACHE_ORACLE: a derived proof does not decode to the installed proof");
    }
    let outcome = match (refused, derived) {
        (true, derived) => ImageProof::Refused(derived),
        (false, Some(derived)) => ImageProof::Derived(derived),
        (false, None) => ImageProof::Absent,
    };
    Some((program, state, outcome))
}

/// The oracle of a trusted hit: the full verifier, run in this process on
/// the same image bytes, derives the proof that was persisted.
fn assert_derived(image: &[u8], persisted: &[u8], sources: &Arc<SourceMap>, digests: &SourceDigests, binding: &ProofBinding<'_>) {
    let (program, _) = decode_image(image, Arc::clone(sources), digests).expect("XSH_PREPARED_CACHE_ORACLE: a trusted image decodes again");
    let program = FullVerifier::verify_entry_image(program).expect("XSH_PREPARED_CACHE_ORACLE: a trusted image passes the full verifier");
    let derived = encode_proof(program.program(), binding).expect("XSH_PREPARED_CACHE_ORACLE: the full verifier's proof encodes");
    assert!(derived == persisted, "XSH_PREPARED_CACHE_ORACLE: the persisted proof differs from the proof the full verifier derives");
}
