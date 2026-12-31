##! Static receipt acceptance controls. No network, subprocesses or actual native claims.
use xts_receipt as receipt

let expected = json.decode("{\"identity\":{\"runtime_revision\":\"1111111111111111111111111111111111111111\",\"target\":\"x86_64-unknown-linux-musl\",\"profile\":\"verification\",\"toolchain_envelope\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"translator_sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"},\"buildlib_revision\":\"3333333333333333333333333333333333333333\",\"xts_revision\":\"2222222222222222222222222222222222222222\",\"manifest_sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"archive_sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"entry_sha256\":\"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"}")?.require(receipt.Expected)?
let positive = json.decode("{\"modes\":[\"precompiled\"],\"warmup\":1,\"results\":[{\"mode\":\"precompiled\",\"workloads\":[{\"id\":\"xts-emit-project\",\"mode\":\"precompiled\",\"skipped\":false,\"gate\":\"ok\",\"differences\":[],\"precompiled\":{\"available\":true},\"rounds\":3,\"exit_status\":0,\"samples\":[{\"wall_ns\":1,\"cpu_ns\":1,\"max_rss_bytes\":1},{\"wall_ns\":1,\"cpu_ns\":1,\"max_rss_bytes\":1},{\"wall_ns\":1,\"cpu_ns\":1,\"max_rss_bytes\":1}],\"stdout_bytes\":560,\"stdout_sha256\":\"6f799699b6b0cda35ceab49ce22a012c3ec7229a5d878a68a0cd02ce0a19ab2a\",\"stderr_bytes\":0,\"stderr_sha256\":\"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\",\"artifacts\":[],\"instrumented\":null,\"native_evidence\":{\"identity\":{\"runtime_revision\":\"1111111111111111111111111111111111111111\",\"target\":\"x86_64-unknown-linux-musl\",\"profile\":\"verification\",\"toolchain_envelope\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"translator_sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"},\"buildlib_revision\":\"3333333333333333333333333333333333333333\",\"xts_revision\":\"2222222222222222222222222222222222222222\",\"manifest_sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"archive_sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"acquisition\":\"hit\",\"installation\":\"publish\",\"artifact_sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"program_sha256\":\"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\",\"package_members\":[{\"name\":\"compiled.rs\",\"size\":1,\"sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"mode\":420},{\"name\":\"sources\",\"size\":1,\"sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"mode\":420},{\"name\":\"image\",\"size\":1,\"sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"mode\":420},{\"name\":\"proof\",\"size\":1,\"sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"mode\":420}],\"diagnostics\":[{\"mode\":\"trusted\",\"dispatch\":[\"/consumer-xts/src/emit/printer.xsh.emit\"],\"phases\":{\"decode\":{\"count\":1,\"ns\":1},\"structure\":{\"count\":1,\"ns\":1},\"proof\":{\"count\":1,\"ns\":1},\"full\":{\"count\":0,\"ns\":1}}},{\"mode\":\"full\",\"dispatch\":[\"/consumer-xts/src/emit/printer.xsh.emit\"],\"phases\":{\"decode\":{\"count\":1,\"ns\":1},\"structure\":{\"count\":1,\"ns\":1},\"proof\":{\"count\":0,\"ns\":1},\"full\":{\"count\":1,\"ns\":1}}},{\"mode\":\"oracle\",\"dispatch\":[\"/consumer-xts/src/emit/printer.xsh.emit\"],\"phases\":{\"decode\":{\"count\":1,\"ns\":1},\"structure\":{\"count\":1,\"ns\":1},\"proof\":{\"count\":1,\"ns\":1},\"full\":{\"count\":1,\"ns\":1}}}],\"acquire_install_cpu_ns\":1,\"acquire_install_wall_ns\":1,\"cold_build_cpu_ns\":1,\"cold_build_wall_ns\":1,\"unchanged_rebuild_cpu_ns\":1,\"unchanged_rebuild_wall_ns\":1,\"cold_run_cpu_ns\":1,\"cold_run_wall_ns\":1,\"unchanged_run_cpu_ns\":1,\"unchanged_run_wall_ns\":1}}]}]}")?.require(receipt.Report)?
receipt.accept(positive, expected)
let mode = positive.results[0]
let row = mode.workloads[0]
guard let evidence = row.native_evidence else { exit 1 }
let rows: List[Any] = [
  {...row, gate: "unavailable"},
  {...row, exit_status: 1},
  {...row, stdout_sha256: "0"},
  {...row, samples: []},
  {...row, native_evidence: {...evidence, package_members: evidence.package_members[..3]}},
  {...row, native_evidence: {...evidence, package_members: evidence.package_members + [evidence.package_members[0]]}},
  {...row, native_evidence: {...evidence, identity.runtime_revision: "wrong"}},
  {...row, native_evidence: {...evidence, installation: "hit"}},
  {...row, native_evidence: {...evidence, unchanged_rebuild_wall_ns: 0}},
  {...row, native_evidence: {...evidence, diagnostics: [{...evidence.diagnostics[0], dispatch: ["/elsewhere/src/emit.xsh.emit"]}, @evidence.diagnostics[1..]]}},
  {...row, native_evidence: {...evidence, diagnostics: [{...evidence.diagnostics[0], phases: {...evidence.diagnostics[0].phases, full: {count: 1, ns: 1}}}, @evidence.diagnostics[1..]]}},
  {...row, native_evidence: {...evidence, diagnostics: [@evidence.diagnostics[..2], {...evidence.diagnostics[2], phases: {...evidence.diagnostics[2].phases, proof: {count: 0, ns: 0}}}]}},
]
for bad in rows {
  let wire = json.encode({...positive, results: [{...mode, workloads: [bad]}]})?
  let decoded = json.decode(wire)?
  assert receipt.accept(decoded.require()?, expected) is Err(_)
}
assert receipt.accept({...positive, results: [{...mode, workloads: [row, row]}]}, expected) is Err(_)
print "accepted one typed receipt fixture, refused 13 mutated fixtures"
