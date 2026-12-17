use docker
use fixtures

test test_ownership_repair_marker_requires_a_successful_traversal { |ctx|
  let root = test.temp_dir(ctx, name: "ownership-verification")?
  let tools = fp"{root}/tools"
  tools.mkdir()
  fp"{tools}/chown".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  let checkout = fp"{root}/checkout"
  checkout.mkdir()
  let gate_ctx = fixtures.linux_context(checkout, "verification")?
  let marker = fp"{checkout}/.work/tmp/ownership-repaired-{process.current_pid()?}"
  let find_start = r"""
#!/bin/sh
[ "$#" -eq 6 ] && [ "$2" = '!' ] && [ "$3" = '-user' ] && [ "$4" = '1000' ] && [ "$5" = '-print' ] && [ "$6" = '-quit' ] || exit 8
"""
  fp"{tools}/find".write(find_start + "\nprintf 'traversal stopped\\r\\nsecond line\\n%600s' tail >&2\nexit 1\n", mode: 0o755)
  env ({PATH: tools, HOST_UID: "1000", HOST_GID: "1000"}) {
    match docker.repair_mounted_outputs(gate_ctx, after_cancellation: true) {
      Ok(_) => test.fail("a failed traversal was reported repaired")
      Err(docker.OwnershipError.VerificationFailed {status, detail}) => {
        assert status == 1
        assert detail.starts_with("traversal stopped\\r\\nsecond line\\n")
        assert detail[511..] == " "
      }
      Err(error) => test.fail(error.message)
    }
  }
  assert ! marker.exists()?
  fp"{tools}/find".write(find_start + "\nprintf './unexpected-owner\\n'\nexit 0\n", mode: 0o755)
  env ({PATH: tools, HOST_UID: "1000", HOST_GID: "1000"}) {
    match docker.repair_mounted_outputs(gate_ctx, after_cancellation: true) {
      Ok(_) => test.fail("a foreign-owned output was reported repaired")
      Err(docker.OwnershipError.Unrepaired {file, ..}) => assert file == "./unexpected-owner"
      Err(error) => test.fail(error.message)
    }
  }
  assert ! marker.exists()?
  fp"{tools}/find".write(find_start + "\nexit 0\n", mode: 0o755)
  env ({PATH: tools, HOST_UID: "1000", HOST_GID: "1000"}) {
    docker.repair_mounted_outputs(gate_ctx, after_cancellation: true)
  }
  assert marker.read_text()? == "repaired"
}
