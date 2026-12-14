//! Renders the runtime's error and trace codes as the Lean module
//! `formal/Xsh/Runtime/Codes.lean`.
//!
//! The Rust tables are the source: the code enums in `src/trace.rs` and the
//! error vocabulary in `crates/xsh-registry/src/errors.rs`. The Lean module is
//! generated from them, and the test here fails when the checked-in module
//! differs from what the tables give. `formal/Xsh/Runtime/CodeFacts.lean`
//! states facts about the generated data.

use super::{RetryStopReason, TraceKind, TraceStatusKind, TracebackFrameKind};
use std::fmt::Write as _;
use xsh_registry::errors::{ErrorFacet, builtin_error_families};

pub const CODES_MODULE: &str = "formal/Xsh/Runtime/Codes.lean";

const HEADER: &str = "/-! Generated from `src/trace.rs` and `crates/xsh-registry/src/errors.rs`.
Do not edit: change the Rust definition and run the ignored test
`trace::lean::tests::write_lean_runtime_codes`.

The codes that a script or a trace consumer sees: trace event kinds, process
status kinds, traceback frame kinds, retry stop reasons, error facets and the
built-in error families. Their spellings are data; the wording of messages and
tracebacks is not a contract. `CodeFacts.lean` states facts about them. -/
";

/// The generated Lean module.
pub fn codes_module() -> String {
    let mut out = String::from(HEADER);
    out.push_str("\nnamespace Xsh.Runtime\n");
    code_inductive(
        &mut out,
        "TraceKind",
        "The kind of a trace event (`TraceKind`).",
        TraceKind::ALL.iter().map(|kind| (format!("{kind:?}"), kind.as_str())),
    );
    code_inductive(
        &mut out,
        "TraceStatusKind",
        "How a traced process finished (`TraceStatusKind`).",
        TraceStatusKind::ALL.iter().map(|kind| (format!("{kind:?}"), kind.as_str())),
    );
    code_inductive(
        &mut out,
        "TracebackFrameKind",
        "The kind of function a traceback frame runs (`TracebackFrameKind`).",
        TracebackFrameKind::ALL.iter().map(|kind| (format!("{kind:?}"), kind.as_str())),
    );
    code_inductive(
        &mut out,
        "RetryStopReason",
        "Why a retry region finished after its last attempt (`RetryStopReason`).",
        RetryStopReason::ALL.iter().map(|reason| (format!("{reason:?}"), reason.as_str())),
    );
    code_inductive(
        &mut out,
        "ErrorFacet",
        "The built-in error facets that `is Facet` patterns name (`ErrorFacet`).",
        ErrorFacet::ALL.iter().map(|facet| (format!("{facet:?}"), facet.name())),
    );

    out.push_str("\n/-- The OS error kinds that carry a facet other than `HostIo`; every other\nOS error kind carries `HostIo`. The first element is the Rust `io::ErrorKind`. -/\ndef hostIoFacets : List (String × ErrorFacet) :=\n  [");
    let mut host = Vec::new();
    for facet in ErrorFacet::ALL {
        for kind in facet.host_io_kinds() {
            host.push(format!("({}, .{})", string_literal(&format!("{kind:?}")), lean_name(&format!("{facet:?}"))));
        }
    }
    out.push_str(&host.join(", "));
    out.push_str("]\n");

    out.push_str("\n/-- The facets that a failed module contract check raises. -/\ndef contractCheckFacets : List ErrorFacet :=\n  [");
    out.push_str(
        &ErrorFacet::ALL
            .iter()
            .filter(|facet| facet.contract_check_source().is_some())
            .map(|facet| format!(".{}", lean_name(&format!("{facet:?}"))))
            .collect::<Vec<_>>()
            .join(", "),
    );
    out.push_str("]\n");

    out.push_str("\n/-- The facets added by specific host operations. -/\ndef hostOperationFacets : List ErrorFacet :=\n  [");
    out.push_str(
        &ErrorFacet::ALL
            .iter()
            .filter(|facet| facet.host_operation_source().is_some())
            .map(|facet| format!(".{}", lean_name(&format!("{facet:?}"))))
            .collect::<Vec<_>>()
            .join(", "),
    );
    out.push_str("]\n");

    out.push_str(
        "\n/-- A variant of a built-in error family and the facets it implements. -/
structure ErrorVariant where
  name : String
  facets : List ErrorFacet
  deriving DecidableEq, Repr

/-- A built-in error family: its name, its payload field names and its
variants. -/
structure ErrorFamily where
  name : String
  fields : List String
  variants : List ErrorVariant
  deriving DecidableEq, Repr

/-- The built-in error families. -/
def builtinErrorFamilies : List ErrorFamily := [",
    );
    let families = builtin_error_families();
    for (index, family) in families.iter().enumerate() {
        let separator = if index + 1 == families.len() { "" } else { "," };
        let fields = family.fields.iter().map(|field| string_literal(field.name)).collect::<Vec<_>>().join(", ");
        let _ = write!(
            out,
            "\n  {{ name := {}\n    fields := [{fields}]\n    variants := [",
            string_literal(family.name)
        );
        for (position, variant) in family.variants.iter().enumerate() {
            let facets = variant
                .facets
                .iter()
                .map(|facet| format!(".{}", lean_name(&format!("{facet:?}"))))
                .collect::<Vec<_>>()
                .join(", ");
            let comma = if position + 1 == family.variants.len() { "" } else { "," };
            let _ = write!(out, "\n      {{ name := {}, facets := [{facets}] }}{comma}", string_literal(variant.name));
        }
        let _ = write!(out, "] }}{separator}");
    }
    out.push_str("]\n\nend Xsh.Runtime\n");
    out
}

/// Writes an inductive with one constructor per code, its `all` list in
/// declaration order and its `spelling`.
fn code_inductive(
    out: &mut String,
    name: &str,
    doc: &str,
    codes: impl Iterator<Item = (String, &'static str)>,
) {
    let codes: Vec<(String, &'static str)> = codes.map(|(variant, spelling)| (lean_name(&variant), spelling)).collect();
    let _ = write!(out, "\n/-- {doc} -/\ninductive {name} where\n");
    for (variant, _) in &codes {
        let _ = writeln!(out, "  | {variant}");
    }
    out.push_str("  deriving DecidableEq, Repr, Inhabited\n");
    let _ = write!(out, "\ndef {name}.all : List {name} :=\n  [");
    out.push_str(&codes.iter().map(|(variant, _)| format!(".{variant}")).collect::<Vec<_>>().join(", "));
    out.push_str("]\n");
    let _ = write!(out, "\n/-- The spelling of the code. -/\ndef {name}.spelling : {name} → String\n");
    for (variant, spelling) in &codes {
        let _ = writeln!(out, "  | .{variant} => {}", string_literal(spelling));
    }
}

/// The Lean constructor name for a Rust variant: the first letter in lower case.
fn lean_name(variant: &str) -> String {
    let mut chars = variant.chars();
    chars.next().map_or_else(String::new, |first| first.to_ascii_lowercase().to_string() + chars.as_str())
}

fn string_literal(text: &str) -> String {
    format!("{text:?}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(relative: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
    }

    /// `Codes.lean` is generated from the Rust code tables; a change to a
    /// table fails here until the module is written again.
    #[test]
    fn lean_runtime_codes_are_generated_from_the_rust_tables() {
        let current = std::fs::read_to_string(path(CODES_MODULE)).unwrap_or_default();
        assert!(
            current == codes_module(),
            "{CODES_MODULE} is stale; run `cargo test -p xsh --lib trace::lean::tests::write_lean_runtime_codes -- --ignored`, then `cd formal && lake build Xsh.Runtime.CodeFacts`"
        );
    }

    #[test]
    #[ignore = "writes the generated Lean runtime codes module"]
    fn write_lean_runtime_codes() {
        std::fs::write(path(CODES_MODULE), codes_module()).unwrap();
    }
}
