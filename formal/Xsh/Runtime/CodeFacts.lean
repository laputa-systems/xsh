import Xsh.Runtime.Codes

/-!
# Facts about the runtime's error and trace codes

`Codes.lean` is generated from the Rust tables (the code enums in
`src/trace.rs` and the error vocabulary in
`crates/xsh-registry/src/errors.rs`), and the Cargo test
`trace::lean::tests::lean_runtime_codes_are_generated_from_the_rust_tables`
fails when it differs from them. The Rust tables are the source; this module
states kernel-checked facts about the generated copy: each code list names
every code once, the spellings of each kind of code are distinct, trace
event kinds are spelled in lower-case dotted words, error family names and
the variant names within a family are distinct, and every facet has a
built-in source.

The codes are the contract; the wording of error messages and tracebacks is
not. What a trace event carries and which span a traceback reports are
described, not defined, on `TraceEvent` and `Traceback` in `src/trace.rs`.
Tool options (`xsht trace --raw`, `--trace-file`, `--syscalls`,
`--trace-top-syscalls`) are documented by `xsht help trace`.
-/

namespace Xsh.Runtime

theorem traceKind_all_complete (kind : TraceKind) : kind ∈ TraceKind.all := by
  cases kind <;> decide

theorem traceKind_all_nodup : TraceKind.all.Nodup := by decide +kernel

theorem traceKind_spellings_distinct : (TraceKind.all.map TraceKind.spelling).Nodup := by
  decide +kernel

/-- A trace event kind is spelled in lower-case words joined by `.` or `_`. -/
theorem traceKind_spellings_dotted :
    TraceKind.all.all (fun kind =>
      kind.spelling.toList.all (fun c => c.isLower || c == '.' || c == '_')) = true := by
  decide +kernel

theorem traceStatusKind_all_complete (kind : TraceStatusKind) : kind ∈ TraceStatusKind.all := by
  cases kind <;> decide

theorem traceStatusKind_spellings_distinct :
    (TraceStatusKind.all.map TraceStatusKind.spelling).Nodup := by
  decide +kernel

theorem tracebackFrameKind_all_complete (kind : TracebackFrameKind) :
    kind ∈ TracebackFrameKind.all := by
  cases kind <;> decide

theorem tracebackFrameKind_spellings_distinct :
    (TracebackFrameKind.all.map TracebackFrameKind.spelling).Nodup := by
  decide +kernel

theorem retryStopReason_all_complete (reason : RetryStopReason) :
    reason ∈ RetryStopReason.all := by
  cases reason <;> decide

theorem retryStopReason_spellings_distinct :
    (RetryStopReason.all.map RetryStopReason.spelling).Nodup := by
  decide +kernel

theorem errorFacet_all_complete (facet : ErrorFacet) : facet ∈ ErrorFacet.all := by
  cases facet <;> decide

theorem errorFacet_spellings_distinct : (ErrorFacet.all.map ErrorFacet.spelling).Nodup := by
  decide +kernel

theorem errorFamily_names_distinct : (builtinErrorFamilies.map (·.name)).Nodup := by
  decide +kernel

theorem errorVariant_names_distinct :
    builtinErrorFamilies.all (fun family => decide (family.variants.map (·.name)).Nodup) = true := by
  decide +kernel

/-- An OS error kind carries at most one facet. -/
theorem hostIoFacets_kinds_distinct : (hostIoFacets.map (·.1)).Nodup := by
  decide +kernel

/-- The built-in sources of facets: a variant of a built-in family, an OS
error (every OS error kind not in `hostIoFacets` carries `HostIo`), a specific
host operation, or a failed module contract check. -/
def ErrorFacet.hasBuiltinSource (facet : ErrorFacet) : Bool :=
  builtinErrorFamilies.any (fun family =>
      family.variants.any (fun variant => variant.facets.contains facet))
    || facet == .hostIo
    || hostIoFacets.any (fun entry => entry.2 == facet)
    || contractCheckFacets.contains facet
    || hostOperationFacets.contains facet

/-- Every facet that `is Facet` can name has a built-in source. -/
theorem errorFacet_has_builtin_source (facet : ErrorFacet) : facet.hasBuiltinSource = true := by
  cases facet <;> decide +kernel

end Xsh.Runtime
