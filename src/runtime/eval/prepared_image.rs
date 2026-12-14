use super::indexed::full::program_image::{
    self, ImageCliPreparation, ImageRunState, ImageSignatureCli,
};
use super::indexed::full::{PreparedInvocationBindings, VerifiedProgram};
use super::{CliPreparationScope, CompactIndexedRunPlan, Evaluator, RuntimeErrorFamily, SignatureCliRunPlan};
use crate::source::SourceMap;
use super::{CompactIndexedDriverStepPlan, compact_main_functions_lowered, zero_span};
use std::sync::Arc;

pub(crate) use program_image::SourceDigests;

pub(crate) fn source_digests(sources: &SourceMap) -> SourceDigests {
    program_image::source_digests(sources)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PreparedImageSelection {
    WholeEntry,
    Command(Option<usize>),
}

pub(crate) struct PreparedImage {
    pub(in crate::runtime::eval) program: VerifiedProgram,
    pub(in crate::runtime::eval) state: ImageRunState,
}

/// How a hit may verify a stored entry image.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ProofPolicy<'a> {
    /// Run the full verifier and neither read nor derive a persisted proof.
    Full,
    /// Trust a persisted proof bound to `executable` that passes its bounds
    /// checks, and otherwise derive one. With `oracle`, a trusted proof is
    /// compared with the one the full verifier derives and a derived proof
    /// with its own decoding, and a difference panics.
    Trust { executable: &'a [u8], oracle: bool },
}

/// What a hit did with the semantic proof of its entry image.
#[derive(Debug, Eq, PartialEq)]
pub(crate) enum ImageProof {
    /// The full verifier ran and derived no proof to persist.
    Absent,
    /// The persisted proof was installed after the structural verifier.
    Trusted,
    /// The full verifier ran on an image without a proof and derived this
    /// proof section of it.
    Derived(Vec<u8>),
    /// The persisted proof was refused, the full verifier ran and derived
    /// this proof section when it could.
    Refused(Option<Vec<u8>>),
    /// The persisted proof is of another format or bound to another
    /// executable; the full verifier ran and the proof is to stay as it is.
    Foreign,
}

impl PreparedImage {
    /// Decodes and verifies a stored entry image. `proof` is the proof section
    /// stored beside it, which `policy` decides whether to trust.
    pub(crate) fn load(
        image: &[u8], proof: Option<&[u8]>, sources: &Arc<SourceMap>, digests: &SourceDigests, policy: ProofPolicy<'_>,
    ) -> Option<(Self, ImageProof)> {
        let (program, state, outcome) = program_image::load_entry_image(image, proof, sources, digests, policy)?;
        Some((Self { program, state }, outcome))
    }

    pub(crate) fn byte_arguments(&self) -> bool {
        self.state.byte_arguments
    }
}

pub(crate) struct PreparedCliIndex {
    state: ImageRunState,
    _symbols: crate::symbol::SymbolOwner,
}

impl PreparedCliIndex {
    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        let (state, symbols) = program_image::decode_run_state(bytes).ok()?;
        state.signature_cli.as_ref()?;
        Some(Self { state, _symbols: symbols })
    }

    pub(crate) fn byte_arguments(&self) -> bool {
        self.state.byte_arguments
    }

    pub(crate) fn selection(&self, evaluator: &Evaluator) -> Option<PreparedImageSelection> {
        let mut cli = evaluator.image_signature_cli(self.state.signature_cli.as_ref()?)?;
        Some(PreparedImageSelection::Command(evaluator.select_signature_cli_command(&mut cli)))
    }
}

pub(crate) struct PreparedImageBytes {
    pub(crate) image: Vec<u8>,
    pub(crate) cli_index: Option<Vec<u8>>,
    pub(crate) selection: PreparedImageSelection,
}

impl Evaluator {
    fn image_signature_cli(&self, cli: &ImageSignatureCli) -> Option<SignatureCliRunPlan> {
        if cli.commands.commands.len() != cli.functions.len() || cli.functions.len() != cli.statements.len() {
            return None;
        }
        Some(SignatureCliRunPlan {
            commands: cli.commands.clone(),
            functions: cli.functions.clone(),
            argv: self.signature_cli_argv()?,
            preparation: CliPreparationScope::Eager,
            selected_statement: None,
            entry_statements: cli.statements.clone(),
        })
    }

    pub(crate) fn prepared_image(&self, plan: &CompactIndexedRunPlan, byte_arguments: bool) -> Option<PreparedImageBytes> {
        let program = self.indexed_program.as_ref()?;
        let state = self.image_run_state(plan, byte_arguments)?;
        let selection = match state.signature_cli.as_ref().map(|cli| cli.preparation) {
            None | Some(ImageCliPreparation::Eager) => PreparedImageSelection::WholeEntry,
            Some(ImageCliPreparation::Selected(selected)) => PreparedImageSelection::Command(selected),
        };
        let image = program_image::encode_image(program, &state).ok()?.bytes;
        let cli_index = match selection {
            PreparedImageSelection::WholeEntry => None,
            PreparedImageSelection::Command(_) => Some(program_image::encode_run_state(&state).ok()?),
        };
        Some(PreparedImageBytes { image, cli_index, selection })
    }

    pub(in crate::runtime::eval) fn image_run_state(&self, plan: &CompactIndexedRunPlan, byte_arguments: bool) -> Option<ImageRunState> {
        if !matches!(&plan.compact_auto_main_invocation, Ok(bindings) if *bindings == PreparedInvocationBindings::default()) {
            return None;
        }
        let mut tag_variants = self.tag_variants.iter().map(|(name, arity)| (*name, *arity)).collect::<Vec<_>>();
        tag_variants.sort_unstable();
        let mut error_families = self.error_families.keys().copied().collect::<Vec<_>>();
        error_families.sort_unstable();
        let signature_cli = plan.signature_cli.as_ref().map(|cli| ImageSignatureCli {
            commands: cli.commands.clone(),
            functions: cli.functions.clone(),
            statements: cli.entry_statements.clone(),
            preparation: match cli.preparation {
                CliPreparationScope::Eager => ImageCliPreparation::Eager,
                CliPreparationScope::Selected(selected) => ImageCliPreparation::Selected(selected),
            },
        });
        Some(ImageRunState {
            tag_variants, error_families, signature_cli, byte_arguments,
            auto_main_required: plan.auto_main_required,
            skip_final_main: plan.statements.last().is_some_and(|step| step.skip_auto_main),
        })
    }

    pub(crate) fn install_prepared_image(&mut self, image: PreparedImage, entry: crate::source::SourceId) -> Option<CompactIndexedRunPlan> {
        let PreparedImage { program, state } = image;
        let program = program.into_program();
        let _symbols = program.symbol_owner().enter();
        let dispatch = program.verified_script_dispatch(state.signature_cli.as_ref(), entry).ok()?;
        let signature_cli = match &state.signature_cli {
            None => None,
            Some(cli) => {
                let mut plan = self.image_signature_cli(cli)?;
                match cli.preparation {
                    ImageCliPreparation::Eager => {}
                    ImageCliPreparation::Selected(prepared) => {
                        if self.select_signature_cli_command(&mut plan) != prepared {
                            return None;
                        }
                    }
                }
                Some(plan)
            }
        };
        if dispatch.automatic != state.auto_main_required || dispatch.forward_arguments != state.skip_final_main
            || state.byte_arguments != program.verified_byte_arguments()
            || dispatch.automatic && !compact_main_functions_lowered(&program, signature_cli.as_ref())
        {
            return None;
        }
        if state.byte_arguments && !self.interactive {
            self.expose_byte_script_arguments().ok()?;
        }
        self.tag_variants.extend(state.tag_variants);
        self.error_families.extend(state.error_families.into_iter().map(|name| (name, RuntimeErrorFamily {})));
        let count = program.driver_step_count().ok()?;
        let statements = (0..count).map(|index| {
            Some(CompactIndexedDriverStepPlan {
                span: program.driver_step_view(index).ok()?.source_span().ok()?,
                skip_auto_main: dispatch.forward_arguments && index + 1 == count,
            })
        }).collect::<Option<Vec<_>>>()?;
        let script_span = statements.first().map_or_else(zero_span, |step| step.span);
        self.indexed_program = Some(Arc::new(program));
        self.prune_binding_values();
        let invocation = PreparedInvocationBindings::default();
        let compact_auto_main_args = if dispatch.automatic && signature_cli.is_none() {
            self.compact_auto_main_args(Some(&invocation))?
        } else {
            Vec::new()
        };
        Some(CompactIndexedRunPlan {
            statements, script_span, auto_main_required: dispatch.automatic,
            compact_auto_main_args, compact_auto_main_invocation: Ok(invocation), signature_cli,
        })
    }
}
