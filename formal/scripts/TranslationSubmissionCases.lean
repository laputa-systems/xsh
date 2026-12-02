import Xsh.Conformance.Vertical.FactsCertificate
import Xsh.Conformance.Vertical.Submission

open Xsh.Conformance.Transport Xsh.Conformance.Vertical

private def scenario := codesOf r#"[
  {"function":"00000001","arguments":["000000000000000c","0000000000000009"],"outcome":"value","detail":"0000000000000003"},
  {"function":"00000001","arguments":["0000000000000003","0000000000000009"],"outcome":"value","detail":"0000000000000000"},
  {"function":"00000002","arguments":[],"outcome":"value","detail":"0000000000000003"}
]"#

private theorem scenario_decodes : decodeExpectedObservations scenario = some callsArtifact.observations := by
  decide +kernel

example : checkSubmission callsSourceDocumentCodes callsFactsDocumentCodes callsRawIrDocumentCodes scenario = .ok () := by
  simp [checkSubmission, scenario_decodes, calls_artifact_is_the_decoded_source_document,
    emitted_facts_are_certified.2, calls_artifact_is_the_decoded_raw_ir_document, calls_pair_is_certified]

example : checkSubmission callsSourceDocumentCodes callsFactsDocumentCodes callsRawIrDocumentCodes
    (codesOf "[]") = .error .observations := by
  have empty : decodeExpectedObservations (codesOf "[]") = some [] := by decide
  have observed : callsArtifact.observations ≠ [] := by decide
  simp [checkSubmission, empty, observed, calls_artifact_is_the_decoded_source_document,
    emitted_facts_are_certified.2, calls_artifact_is_the_decoded_raw_ir_document, calls_pair_is_certified]
