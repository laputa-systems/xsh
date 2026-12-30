use performance.native_profile_receipt as receipt

test test_owned_profile_receipt_accepts_and_refuses_exact_controls { |ctx|
  let root = test.temp_dir(ctx, name: "profile-receipt")?
  let report_path = fp"{root}/report.json"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let translator = fp"{root}/translator"
  let binary = fp"{root}/binary"
  let sources = fp"{root}/sources"
  translator.write("synthetic translator")
  binary.write("synthetic binary")
  sources.write("synthetic sources")
  stdout.write("130560\n523779\n")
  let observed_dispatch = "xsh-native-dispatch\t1\tkernels::kernel_a\nxsh-native-dispatch\t2\tkernels::kernel_b\nxsh-native-dispatch\t3\tkernels::hybrid_kernel\n"
  stderr.write(observed_dispatch)
  let revision = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
  let source_hash = hash.sha256(sources)?.hex()
  let accounting = {direct_leaf_samples: 10, frame_fallback_samples: 0, unattributed_samples: 0, unresolved_frame_samples: 1}
  let execution = {
    mode: "hybrid",
    sample_clock: "elapsed-wall-clock",
    rate_hz: 500,
    samples: 10,
    dropped: 0,
    sample_accounting: accounting,
    boundary: {sites: [{name: "kernels::countdown", calls: 1}]},
  }
  let provenance = {
    source_bundle_kind: "embedded-source-map",
    source_bundle_sha256: source_hash,
    runtime_source_revision: revision,
    runtime_binary_sha256: hash.sha256(binary)?.hex(),
    linux_executable_verified: true,
    native: {
      clean_checkout_revision: revision,
      translator_sha256: hash.sha256(translator)?.hex(),
      package_members: [
        {name: "compiled.rs", bytes: 1, sha256: source_hash},
        {name: "image", bytes: 1, sha256: source_hash},
        {name: "sources", bytes: fs.stat(sources)?.size, sha256: source_hash},
      ],
    },
  }
  let report = {
    format: "xsht-profile/1",
    execution_status: 0,
    complete: true,
    completeness: {mode: "sampling", dropped: 0},
    execution: execution,
    provenance: provenance,
    sites: [
      {name: "kernels::kernel_a", file: "kernels.xsh", calls: 1, samples: 5, exclusive_ns: 10000000},
      {name: "kernels::kernel_b", file: "kernels.xsh", calls: 1, samples: 5, exclusive_ns: 10000000},
    ],
  }
  let argv = [report_path.display(), stdout.display(), stderr.display(), revision, "hybrid", translator.display(), binary.display(), sources.display(), "1024", "500"]
  json.write(report_path, report)
  receipt.validate_files(argv)
  let wrong_accounting = {...accounting, direct_leaf_samples: 9}
  let wrong_execution = {...execution, sample_accounting: wrong_accounting}
  json.write(report_path, {...report, execution: wrong_execution})
  if let Ok(_) = receipt.validate_files(argv) { fail "inconsistent sample accounting accepted" }
  json.write(report_path, report)
  binary.write("different binary")
  if let Ok(_) = receipt.validate_files(argv) { fail "stale binary identity accepted" }
  binary.write("synthetic binary")
  stderr.write("xsh-native-dispatch\t1\tkernels::kernel_a\n")
  if let Ok(_) = receipt.validate_files(argv) { fail "missing actual native dispatch accepted" }
  stderr.write(observed_dispatch + "\n")
  if let Ok(_) = receipt.validate_files(argv) { fail "unexpected non-dispatch stderr accepted" }
  stderr.write(observed_dispatch)
  sources.write("different source bundle")
  if let Ok(_) = receipt.validate_files(argv) { fail "changed source bundle accepted" }
  sources.write("synthetic sources")
  let no_sites = execution.boundary.sites |> where .calls < 0 |> collect
  let wrong_boundary = {...execution, boundary: {sites: no_sites}}
  json.write(report_path, {...report, execution: wrong_boundary})
  if let Ok(_) = receipt.validate_files(argv) { fail "missing recursive boundary accepted" }
}
