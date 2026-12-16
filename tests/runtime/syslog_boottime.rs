use super::common::*;

#[cfg(target_os = "linux")]
const OFFSET_SECONDS: i64 = 1_000_000;

#[cfg(target_os = "linux")]
fn time_namespace_unavailable(stderr: &str) -> bool {
    stderr.starts_with("unshare: unshare failed:")
        || stderr.starts_with("unshare: unrecognized option: time\nBusyBox ")
}

#[cfg(target_os = "linux")]
#[test]
fn time_namespace_skip_requires_a_launcher_error() {
    assert!(time_namespace_unavailable("unshare: unrecognized option: time\nBusyBox v1.37.0"));
    assert!(time_namespace_unavailable("unshare: unshare failed: Operation not permitted"));
    assert!(!time_namespace_unavailable("script failed: unshare failed"));
    assert!(!time_namespace_unavailable("unshare: unrecognized option: typo\nBusyBox v1.37.0"));
}

#[cfg(target_os = "linux")]
#[test]
fn boottime_follows_a_time_namespace_offset_while_wall_time_stays_put() {
    let path = write_temp_script(
        "boottime-timens",
        "print ${time.boottime()?} ${time.now()}\n",
    );
    let baseline = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"))
        .arg(&path)
        .output()
        .expect("run baseline");
    assert!(baseline.status.success(), "{:?}", baseline);
    let parse = |output: &std::process::Output| -> (i64, i64) {
        let text = std::str::from_utf8(&output.stdout).expect("utf-8 output");
        let mut fields = text.split_whitespace().map(|field| field.parse::<i64>().expect("integer"));
        (fields.next().unwrap(), fields.next().unwrap())
    };
    let (base_boot, base_wall) = parse(&baseline);
    assert!(base_boot > 0 && base_wall > 0, "{baseline:?}");
    let shifted = Command::new("unshare")
        .args(["--user", "--map-root-user", "--time", &format!("--boottime={OFFSET_SECONDS}"), "--fork"])
        .arg(cargo_env!("CARGO_BIN_EXE_xsh"))
        .arg(&path)
        .output()
        .expect("run unshare");
    let _ = std::fs::remove_file(&path);
    if !shifted.status.success() {
        let stderr = String::from_utf8_lossy(&shifted.stderr);
        if time_namespace_unavailable(&stderr) {
            eprintln!("time namespace unavailable: {stderr}");
            return;
        }
        panic!("{:?}", shifted);
    }
    let (shifted_boot, shifted_wall) = parse(&shifted);
    let boot_shift = shifted_boot - base_boot;
    assert!(
        (boot_shift - OFFSET_SECONDS * 1_000_000_000).abs() < 5_000_000_000,
        "boottime moved by {boot_shift} ns"
    );
    assert!((shifted_wall - base_wall).abs() < 5_000, "wall time moved by {} ms", shifted_wall - base_wall);
}
