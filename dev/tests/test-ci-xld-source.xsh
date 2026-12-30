use ci_xld_source as source

test changes_that_require_the_xld_build {
  for file in ["Cargo.lock", "src/runtime/eval/lowered_run.rs", "src/sema/types.rs", "experiments/native-lex/main.rs", "dev/ci_native_xld.xsh", "dev/ci_xld_source.xsh", "dev/ci_container.xsh", ".github/workflows/native-lex.yml"] {
    assert source.needs_build(["README.md", file]), file
  }
  assert !source.needs_build(["README.md", "docs/SPEC.md"])
}
