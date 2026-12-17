use context
use docker
use images
use targets

test test_image_lock_rejects_changed_dockerfile { |ctx|
  let root = test.temp_dir(ctx, name: "image-lock")?
  fp"{root}/dev".mkdir()
  fp"{root}/Dockerfile.test".write("changed\n")
  fp"{root}/dev/images.lock".write("oci.17166969.xyz/xsh/test@sha256:0000000000000000000000000000000000000000000000000000000000000000\nwrong\n")
  let target = targets.resolve("x86_64-unknown-linux-musl")?
  let image_ctx: context.Context = context.Context(root:, target:, host_os: .Linux, host_arch: .X86_64, target_dir: fp"{root}/target", coverage_dir: fp"{root}/cov", artifact_dir: fp"{root}/dist", profile: "verification", darwin_deployment_target: "26.0")
  let tools = fp"{root}/tools"
  tools.mkdir()
  fp"{tools}/docker".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  env ({PATH: tools, XSH_TEST_IMAGE: "", XSH_TEST_IMAGE_BUILD: ""}) {
    match docker.ensure_image(image_ctx) {
      Ok(_) => test.fail("stale image lock accepted")
      Err(error) => assert "cargo dev image build" in error.message
    }
  }
}

test test_image_build_extracts_buildx_output_without_host_tar { |ctx|
  let root = test.temp_dir(ctx, name: "image-build")?
  let tools = fp"{root}/tools"
  tools.mkdir()
  fp"{tools}/docker".write("#!/bin/sh\nexit 0\n", mode: 0o755)

  # Stand in for buildx's OCI tarball, including its read-only files.
  let source = fp"{root}/source"
  let output = fp"{root}/.work/test-image.oci.tar"
  let layout = fp"{root}/.work/test-image.oci"
  output.parent().mkdir()
  fp"{source}/blobs/sha256".mkdir()
  let data = b"layer\x00bytes"
  let digest = hash.sha256(data).hex()
  fp"{source}/blobs/sha256/{digest}".write(data, mode: 0o444)
  fp"{source}/oci-layout".write("layout", mode: 0o444)
  env ({PATH: tools}) {
    for index in ["first", "second"] {
      fp"{source}/index.json".write(index)
      archive.create(output, source, [p"blobs", p"oci-layout", p"index.json"], .Tar, collision: .Replace)
      images.build(root)
      assert fp"{layout}/index.json".read_text()? == index
      assert fp"{layout}/oci-layout".read_text()? == "layout"
      let blob = fp"{layout}/blobs/sha256/{digest}"
      assert blob.read_bytes()? == data
      assert blob.metadata()?.mode % 512 == fp"{source}/blobs/sha256/{digest}".metadata()?.mode % 512
    }
    output.write(b"")
    assert images.build(root) is Err(_)
  }
}
