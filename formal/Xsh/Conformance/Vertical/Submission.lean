import Xsh.Conformance.Vertical.FactsDocument
import Xsh.Conformance.Vertical.Lowering

namespace Xsh.Conformance.Vertical

open Xsh.Conformance.Transport

def decodeExpectedObservations (codes : ExchangeCodes) : Option (List Observation) := do
  let .array records ← parseCodes codes | none
  records.mapM decodeObservation

inductive SubmissionError where
  | expectedObservations | sourceDocument | facts | rawDocument | translation | observations

def checkSubmission (source facts ir expected : ExchangeCodes) : Except SubmissionError Unit :=
  match decodeExpectedObservations expected, decodeSourceDocument source with
  | none, _ => .error .expectedObservations
  | _, none => .error .sourceDocument
  | some observations, some sourceDocument =>
    if !certifiesFacts source facts then .error .facts
    else
      match decodeRawDocument ir with
      | none => .error .rawDocument
      | some raw =>
        if (certifyDecoded sourceDocument raw).isNone then .error .translation
        else if raw.observations = observations then .ok ()
        else .error .observations

end Xsh.Conformance.Vertical
