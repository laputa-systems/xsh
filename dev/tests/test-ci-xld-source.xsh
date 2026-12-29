use ci_xld_source as source

const LOCK = """version = 4
[[package]]
name = "workspace"
version = "0.1.0"
dependencies = ["http"]
[[package]]
name = "url"
version = "2.5.8"
source = "registry+https://example.org"
checksum = "abc"
dependencies = ["idna"]
"""

test workspace_edges_do_not_change_pins {
  let before = source.pins(LOCK)?
  assert source.pins(LOCK.replace("http\"", with: "http\", \"url\""))? == before
  for field in ["2.5.8", "example.org", "abc", "idna", "0.1.0", "workspace"] {
    assert source.pins(LOCK.replace(field, with: "changed"))? != before, field
  }
  assert source.pins("version = 4") is Err(_)
}

test changes_that_require_the_xld_build {
  for file in ["Cargo.lock", "src/runtime/eval/lowered_run.rs", "src/sema/types.rs", "experiments/native-lex/main.rs", "dev/ci_native_xld.xsh", "dev/ci_xld_source.xsh", "dev/ci_container.xsh", ".github/workflows/native-lex.yml"] {
    assert source.needs_build(["README.md", file]), file
  }
  assert !source.needs_build(["README.md", "docs/SPEC.md"])
}
