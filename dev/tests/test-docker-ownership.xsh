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

test test_ownership_repair_summarizes_chown_failures { |ctx|
  let root = test.temp_dir(ctx, name: "ownership-noise")?
  let tools = fp"{root}/tools"
  tools.mkdir()
  fp"{tools}/chown".write("#!/bin/sh\ni=0\nwhile [ $i -lt 100 ]; do printf 'chown: denied %s\\n' $i >&2; i=$((i + 1)); done\nexit 1\n", mode: 0o755)
  fp"{tools}/find".write("#!/bin/sh\nprintf './first-owned-by-root\\n'\n", mode: 0o755)
  let checkout = fp"{root}/checkout"
  checkout.mkdir()
  let gate_ctx = fixtures.linux_context(checkout, "verification")?
  let repository = fs.cwd()?
  let observed = test.expect(
    ctx,
    f"""
use docker
use fixtures
let gate_ctx = fixtures.linux_context(p"{checkout}", "verification")?
match docker.repair_mounted_outputs(gate_ctx, after_cancellation: true) {{
  Err(docker.OwnershipError.Unrepaired {{..}}) => {{}}
  else => exit 1
}}
""",
    status: 0,
    args: [],
    env: {PATH: tools, HOST_UID: "1000", HOST_GID: "1000", XSH_MODULE_PATH: f"{repository}/dev:{repository}/dev/tests"},
  )?
  assert observed.stderr == f"ownership repair is unverified (100 chown failures; ./first-owned-by-root is not owned by the host user); repair it by hand with: chown -R 1000:1000 {gate_ctx.target_dir}\n", observed.stderr
  env ({PATH: tools, HOST_UID: "1000", HOST_GID: "1000"}) {
    match docker.repair_mounted_outputs(gate_ctx, after_cancellation: true) {
      Err(docker.OwnershipError.Unrepaired {file, command, failures}) => {
        assert file == "./first-owned-by-root"
        assert failures == 100
        assert command == f"chown -R 1000:1000 {gate_ctx.target_dir}"
      }
      Ok(_) => test.fail("foreign ownership was reported repaired")
      Err(error) => test.fail(error.message)
    }
  }
}
