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
  # Exactly 10% non-direct is still inconclusive, with every count reconciled.
  let ten_percent = {...execution, sample_accounting: {...accounting, direct_leaf_samples: 9, unattributed_samples: 1}}
  let nine_sites = [report.sites[0], {...report.sites[1], samples: 4, exclusive_ns: 8000000}]
  json.write(report_path, {...report, execution: ten_percent, sites: nine_sites})
  if let Ok(_) = receipt.validate_files(argv) { fail "exactly ten percent non-direct accepted" }
  # The same one unattributed sample is below 10% at eleven total.
  let eleven = {...execution, samples: 11, sample_accounting: {...accounting, unattributed_samples: 1}}
  json.write(report_path, {...report, execution: eleven})
  receipt.validate_files(argv)
  # The longer actual fixture has a 100-sample minimum, not a relaxed ratio.
  var long_argv = argv
  long_argv[8] = "268435456"
  stdout.write("34225520640\n137304735747\n")
  let long_sites = [{...report.sites[0], samples: 50, exclusive_ns: 100000000}, {...report.sites[1], samples: 50, exclusive_ns: 100000000}]
  let long_execution = {...execution, samples: 100, sample_accounting: {...accounting, direct_leaf_samples: 100}}
  json.write(report_path, {...report, execution: long_execution, sites: long_sites})
  receipt.validate_files(long_argv)
  let short_long_sites = [long_sites[0], {...long_sites[1], samples: 49, exclusive_ns: 98000000}]
  let short_long = {...long_execution, samples: 99, sample_accounting: {...accounting, direct_leaf_samples: 99}}
  json.write(report_path, {...report, execution: short_long, sites: short_long_sites})
  if let Ok(_) = receipt.validate_files(long_argv) { fail "too few long-fixture samples accepted" }
  stdout.write("130560\n523779\n")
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

test test_profile_stage_receipt_requires_all_actual_completed_phases { |ctx|
  let directory = test.temp_dir(ctx, name: "profile-stages")?
  let journal = fp"{directory}/stages.tsv"
  for stage in ["native-lex", "package", "native-program", "execute"] {
    for channel in ["stdout", "stderr"] { fp"{directory}/{stage}.{channel}".write("") }
  }
  let complete = "xsht-native-profile-stages/1\nnative-lex\tbegin\t1\t-\nnative-lex\tend\t2\t0\npackage\tbegin\t3\t-\npackage\tend\t4\t0\nnative-program\tbegin\t5\t-\nnative-program\tend\t6\t0\nexecute\tbegin\t7\t-\nexecute\tend\t8\t0\n"
  journal.write(complete)
  receipt.validate_stages(directory)
  journal.write(complete.replace("execute\tend\t8\t0\n", with: ""))
  if let Ok(_) = receipt.validate_stages(directory) { fail "partial timeout journal accepted" }
  journal.write(complete.replace("package\tend\t4\t0", with: "package\tend\t4\t1"))
  if let Ok(_) = receipt.validate_stages(directory) { fail "failed phase accepted" }
  journal.write(complete.replace("execute\tbegin\t7\t-", with: "execute\tbegin\t1\t-"))
  if let Ok(_) = receipt.validate_stages(directory) { fail "nonmonotone phase timing accepted" }
  journal.write(complete)
  fp"{directory}/native-program.stderr".remove()
  if let Ok(_) = receipt.validate_stages(directory) { fail "missing durable stage output accepted" }
}

test test_profile_shared_cache_requires_same_observed_identity { |ctx|
  let root = test.temp_dir(ctx, name: "profile-shared-cache")?
  let cache = fp"{root}/cache"
  cache.mkdir()
  let identity = receipt.CacheIdentity(
    revision: "revision",
    target: "target",
    xsht_sha256: "xsht",
    interpreter_sha256: "xsh",
    fixture_main_sha256: "main",
    fixture_kernels_sha256: "kernels",
    cargo_sha256: "cargo",
    cargo_version: "cargo version",
    rustc_sha256: "rustc",
    rustc_version: "rustc version",
    linker_sha256: "linker",
    rustflags: "flags",
    build_profile: "profiling",
    profiling_rustflags: "flags -C force-frame-pointers=yes",
  )
  receipt.verify_cache(cache, identity)
  let saved = fp"{cache}/qualification-cache-identity.json".read_text()?
  fp"{cache}/partial-build".write("owned partial output")
  receipt.verify_cache(cache, identity)
  assert fp"{cache}/qualification-cache-identity.json".read_text()? == saved
  let changed = {...identity, cargo_sha256: "different cargo"}
  if let Ok(_) = receipt.verify_cache(cache, changed) { fail "foreign tool cache accepted" }
  if let Ok(_) = receipt.verify_cache(cache, {...identity, build_profile: "debug"}) { fail "wrong build profile cache accepted" }
  if let Ok(_) = receipt.verify_cache(cache, {...identity, profiling_rustflags: "flags"}) { fail "wrong profiling flags cache accepted" }
  let stale = fp"{root}/stale"
  stale.mkdir()
  fp"{stale}/partial-build".write("unidentified preexisting output")
  if let Ok(_) = receipt.verify_cache(stale, identity) { fail "unidentified nonempty cache accepted" }
}
