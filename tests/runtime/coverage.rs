use super::common::*;

#[test]
fn xsh_native_tests() {
    // The native Showcase layout tests own the filesystem assertions.
    let output = Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args(["test"])
        .env("CARGO_BIN_EXE_xsh", cargo_env!("CARGO_BIN_EXE_xsh"))
        .env("CARGO_BIN_EXE_xsht", cargo_env!("CARGO_BIN_EXE_xsht"))
        .output()
        .expect("run showcase tests");

    eprintln!(
        "xsh native tests\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "xsht test exited with {}", output.status);
}
