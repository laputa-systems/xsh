-- Generated from formal/tests/spec/*.xsh by
-- `cargo test -p xsh --lib syntax::spec_trees::write_spec_trees -- --ignored --exact`; do not edit.
import Xsh.Conformance.Spec.Case
import Xsh.Conformance.Spec.Trees.Durations
import Xsh.Conformance.Spec.Trees.GuardControl
import Xsh.Conformance.Spec.Trees.OrdinaryIteration
import Xsh.Conformance.Spec.Trees.OrdinaryScopes
import Xsh.Conformance.Spec.Trees.ResultControl

namespace Xsh.Conformance.Spec.Trees

open Xsh.Conformance.Spec.Case

/-- Each case file, in stem order. -/
def files : List CaseFile := [
  Trees.Durations.file,
  Trees.GuardControl.file,
  Trees.OrdinaryIteration.file,
  Trees.OrdinaryScopes.file,
  Trees.ResultControl.file]

end Xsh.Conformance.Spec.Trees
