//! The Apple Silicon end-to-end smoke of `darwin.hv_*`: an `xsh` copy signed
//! with the hypervisor entitlement boots xvmm's AArch64 probe guest on
//! Firecracker's arm64 board and reads back what the guest printed on the
//! emulated ns16550a serial port.
//!
//! Off Apple Silicon, when the host has no Hypervisor.framework (a
//! virtualized CI runner such as m1-max), or when the tools or the entitlement
//! are unavailable, the test skips: the fail-closed path and the module's own
//! argument checks are unit tests in `src/modules/darwin`. Guests only boot
//! where Hypervisor.framework runs on the host.

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use super::common::*;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const ENTITLEMENTS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>com.apple.security.hypervisor</key><true/></dict></plist>
"#;

/// The probe image: `probe-arm64.S` assembled flat (a Linux arm64 Image with
/// its 64-byte header, its `image_size` field filled with the real size) and
/// padded to fifteen pages, the size `tests/fixtures/runtime/darwin-hv-probe.xsh`
/// maps at 0x80200000 on Firecracker's arm64 board.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const MAPPED: usize = 245_760;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const IMAGE_SIZE: usize = 229_408;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const IMAGE_SIZE_FIELD_AT: usize = 16;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const IMAGE_FLAGS_AT: usize = 24;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const ARM64_MAGIC_AT: usize = 0x38;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const TEXT_SECTION: &str = ".text";
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const MAGIC_AT: usize = 32_768;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const MAGIC: &[u8] = b"XVMM-PROBE-ARM64";

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn assemble_probe(directory: &Path) -> Option<Vec<u8>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = root.join("tests/fixtures/runtime/xvmm-probe/probe-arm64.S");
    let object = directory.join("probe.o");
    let assembled = Command::new("clang")
        .args(["--target=aarch64-none-elf", "-c"])
        .arg(&source)
        .arg("-o")
        .arg(&object)
        .output()
        .ok()?;
    if !assembled.status.success() {
        eprintln!("clang could not assemble probe.S: {}", String::from_utf8_lossy(&assembled.stderr));
        return None;
    }
    let data = std::fs::read(&object).ok()?;
    Some(extract_text(&data)?)
}

/// The `.text` bytes of an ELF64 little-endian relocatable.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn extract_text(data: &[u8]) -> Option<Vec<u8>> {
    let word = |at: usize, width: usize| -> Option<u64> {
        let bytes = data.get(at..at + width)?;
        let mut value = 0u64;
        for (index, byte) in bytes.iter().enumerate() {
            value |= u64::from(*byte) << (8 * index);
        }
        Some(value)
    };
    if data.get(..4)? != b"\x7fELF" || *data.get(4)? != 2 || *data.get(5)? != 1 {
        return None;
    }
    let shoff = word(40, 8)? as usize;
    let shentsize = word(58, 2)? as usize;
    let shnum = word(60, 2)? as usize;
    let shstrndx = word(62, 2)? as usize;
    if shentsize < 64 || shnum == 0 || shstrndx >= shnum {
        return None;
    }
    let names = shoff + shstrndx * shentsize;
    let names_at = word(names + 24, 8)? as usize;
    let names_size = word(names + 32, 8)? as usize;
    for index in 0..shnum {
        let at = shoff + index * shentsize;
        let name = word(at, 4)? as usize;
        let start = names_at + name;
        let end = (start..names_at + names_size).find(|offset| data.get(*offset) == Some(&0))?;
        if &data[start..end] == TEXT_SECTION.as_bytes() {
            let offset = word(at + 24, 8)? as usize;
            let size = word(at + 32, 8)? as usize;
            return Some(data.get(offset..offset + size)?.to_vec());
        }
    }
    None
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn signed_xsh(directory: &Path) -> Option<PathBuf> {
    // A copy of xsh signed with the hypervisor entitlement: hv_vm_create needs
    // com.apple.security.hypervisor in the executable's code signature.
    let xsh = directory.join("xsh");
    std::fs::copy(crate::test_binary::checked(env!("CARGO_BIN_EXE_xsh")), &xsh).expect("copy xsh");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&xsh, std::fs::Permissions::from_mode(0o755)).expect("make xsh executable");
    }
    let plist = directory.join("hv.entitlements");
    std::fs::write(&plist, ENTITLEMENTS).expect("write entitlements");
    let signed = Command::new("codesign")
        .args(["-s", "-", "--force", "--entitlements"])
        .arg(&plist)
        .arg(&xsh)
        .output();
    match signed {
        Ok(output) if output.status.success() => Some(xsh),
        Ok(output) => {
            eprintln!("codesign refused the test binary: {}", String::from_utf8_lossy(&output.stderr));
            None
        }
        Err(error) => {
            eprintln!("codesign is unavailable: {error}");
            None
        }
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn darwin_hv_boots_the_xvmm_probe_guest() {
    let directory = tempfile::tempdir().expect("tempdir");
    let Some(image) = assemble_probe(directory.path()) else { return };
    assert_eq!(image.len(), IMAGE_SIZE, "the probe image is the size its header declares");
    assert_eq!(image.get(ARM64_MAGIC_AT..ARM64_MAGIC_AT + 4), Some(b"ARMd".as_slice()), "the arm64 Image magic");
    assert_eq!(
        image.get(MAGIC_AT..MAGIC_AT + MAGIC.len()),
        Some(MAGIC),
        "the probe image places its script block at offset 0x8000",
    );
    let mut image = image;
    // As probe-arm64.xsh's build does: fill image_size with the real size.
    image[IMAGE_SIZE_FIELD_AT..IMAGE_SIZE_FIELD_AT + 8].copy_from_slice(&(IMAGE_SIZE as u64).to_le_bytes());
    let flags = u64::from_le_bytes(image[IMAGE_FLAGS_AT..IMAGE_FLAGS_AT + 8].try_into().unwrap());
    assert_eq!(flags & 0xb, 0xa, "little-endian, 4 KiB pages, placement anywhere");
    let mut padded = image;
    padded.resize(MAPPED, 0);
    let image_path = directory.path().join("probe.img");
    std::fs::write(&image_path, &padded).expect("write probe image");

    // A copy of xsh signed with the hypervisor entitlement: hv_vm_create needs
    // com.apple.security.hypervisor in the executable's code signature.
    let Some(xsh) = signed_xsh(directory.path()) else { return };

    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/darwin-hv-probe.xsh");
    let output_path = directory.path().join("serial.txt");
    let run = Command::new(&xsh)
        .arg(&script)
        .arg("--")
        .arg(&image_path)
        .arg(&output_path)
        .output()
        .expect("run the probe fixture");
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    if run.status.code() == Some(77) {
        eprintln!("darwin.hv is unavailable on this host or binary: {stdout}{stderr}");
        return;
    }
    assert!(run.status.success(), "the probe fixture failed: {stdout}\n{stderr}");
    let printed = std::fs::read(&output_path).expect("the fixture wrote the guest output");
    let printed = String::from_utf8_lossy(&printed);
    assert!(printed.contains("probe"), "the guest did not start: {printed}");
    assert!(printed.contains("ready"), "the guest did not print the script's text: {printed}");
    assert!(printed.contains("end"), "the guest did not reach PSCI SYSTEM_OFF: {printed}");
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn darwin_hv_boots_the_xvmm_probe_guest() {
    // The module fails closed with HvError.Unsupported here; the probe guest
    // runs only on Apple Silicon.
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn darwin_hv_gic_registers_round_trip() {
    let directory = tempfile::tempdir().expect("tempdir");
    let Some(xsh) = signed_xsh(directory.path()) else { return };
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/darwin-hv-gic.xsh");
    let run = Command::new(&xsh).arg(&script).output().expect("run the GIC fixture");
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    if run.status.code() == Some(77) {
        eprintln!("darwin.hv GIC is unavailable on this host or binary: {stdout}{stderr}");
        return;
    }
    assert!(run.status.success(), "the GIC fixture failed: {stdout}\n{stderr}");
    assert!(stdout.contains("gic-ok"), "the GIC fixture did not finish: {stdout}");
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn darwin_hv_gic_registers_round_trip() {
    // The module fails closed with HvError.Unsupported here; GIC v3 state
    // exists only on Apple Silicon.
}
