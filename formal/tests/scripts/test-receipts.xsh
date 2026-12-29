use formal.scripts.receipts

proc repository(ctx: TestContext) [fs, error] -> Result[Path] {
  Ok(ctx.file.resolve()?.parent().parent().parent().parent())
}

test test_refresh_restores_stale_digests_and_pins_and_nothing_else { |ctx|
  let root = repository(ctx)?
  let recorded = fp"{root}/formal/coverage.json".read_text()?
  assert receipts.refreshed(root, recorded)? == recorded
  let digest = hash.sha256(fp"{root}/src/arith.rs".read_bytes()?).hex()
  let lean = fp"{root}/formal/lean-toolchain".read_text()?.trim().replace("leanprover/lean4:v", with: "")
  let stale = recorded.replace(digest, with: digest.replace("0", with: "1")).replace(f"\"lean\": \"{lean}\"", with: "\"lean\": \"4.0.0\"")
  assert stale != recorded
  assert receipts.refreshed(root, stale)? == recorded
}

test test_resources_come_from_the_replay { |ctx|
  let recorded = fp"{repository(ctx)?}/formal/coverage.json".read_text()?
  let output = "ok\nleanchecker --fresh XshImpl: wall=181.20s user=170.03s peak_rss=2671616kB\n"
  let measured = receipts.with_resources(recorded, receipts.resources(output, 5, 190, 23)?)?
  let proofs = json.decode(measured)?.require(Record)?.get("implementation_proofs")?.require(List[Record])?
  assert proofs.len() == 2
  for proof in proofs {
    let resources = proof.get("resources")?.require(Record)?
    assert resources.get("harness_check_wall_seconds")? == 190
    assert resources.get("fresh_kernel_check_peak_rss_mib")? == 2609
  }
  match receipts.resources("ok\n", 5, 190, 23) {
    Ok(_) => assert false, "a replay without a kernel check was recorded"
    Err(failure) => assert "fresh kernel check" in failure.message
  }
}
