//! Every `darwin.hv_*` entry fails closed where Hypervisor.framework absent.

use super::{Exit, Failure, GicConfig, Perms, RegisterKind, unsupported_platform};
use crate::modules::fs::SharedMapping;
use std::os::fd::OwnedFd;

macro_rules! unsupported {
    ($name:literal $(, $arg:ident : $ty:ty)*) => {{
        $(let _ = $arg;)*
        Err(unsupported_platform($name))
    }};
}

pub(crate) fn page_size() -> Result<u64, Failure> { unsupported!("hv_page_size") }
pub(crate) fn register_names(kind: RegisterKind) -> Result<Vec<&'static str>, Failure> {
    let operation = match kind {
        RegisterKind::General => "hv_registers",
        RegisterKind::System => "hv_sys_registers",
        RegisterKind::Simd => "hv_simd_registers",
    };
    Err(unsupported_platform(operation))
}
pub(crate) fn max_vcpu_count() -> Result<i64, Failure> { unsupported!("hv_max_vcpu_count") }
pub(crate) fn vm_create() -> Result<i64, Failure> { unsupported!("hv_vm_create") }
pub(crate) fn vm_destroy(vm: i64) -> Result<(), Failure> { unsupported!("hv_vm_destroy", vm: i64) }
pub(crate) fn vm_map(
    vm: i64,
    mapping: &SharedMapping,
    offset: i64,
    length: i64,
    ipa: i64,
    perms: Perms,
) -> Result<(), Failure> {
    let Perms { read, write, exec } = perms;
    unsupported!("hv_vm_map", vm: i64, mapping: &SharedMapping, offset: i64, length: i64, ipa: i64, read: bool, write: bool, exec: bool)
}
pub(crate) fn vm_unmap(vm: i64, ipa: i64, length: i64) -> Result<(), Failure> {
    unsupported!("hv_vm_unmap", vm: i64, ipa: i64, length: i64)
}
pub(crate) fn vcpu_create(vm: i64) -> Result<i64, Failure> { unsupported!("hv_vcpu_create", vm: i64) }
pub(crate) fn vcpu_destroy(vcpu: i64) -> Result<(), Failure> { unsupported!("hv_vcpu_destroy", vcpu: i64) }
pub(crate) fn resume(vcpu: i64) -> Result<(), Failure> { unsupported!("hv_resume", vcpu: i64) }
pub(crate) fn exited_fd(vcpu: i64) -> Result<OwnedFd, Failure> { unsupported!("hv_exited", vcpu: i64) }
pub(crate) fn take_exit(vcpu: i64) -> Result<Exit, Failure> { unsupported!("hv_take_exit", vcpu: i64) }
pub(crate) fn stop(vm: i64) -> Result<(), Failure> { unsupported!("hv_stop", vm: i64) }
pub(crate) fn get_reg(vcpu: i64, reg: u32) -> Result<u64, Failure> { unsupported!("hv_get_reg", vcpu: i64, reg: u32) }
pub(crate) fn set_reg(vcpu: i64, reg: u32, value: u64) -> Result<(), Failure> {
    unsupported!("hv_set_reg", vcpu: i64, reg: u32, value: u64)
}
pub(crate) fn get_sys_reg(vcpu: i64, reg: u16) -> Result<u64, Failure> { unsupported!("hv_get_sys_reg", vcpu: i64, reg: u16) }
pub(crate) fn set_sys_reg(vcpu: i64, reg: u16, value: u64) -> Result<(), Failure> {
    unsupported!("hv_set_sys_reg", vcpu: i64, reg: u16, value: u64)
}
pub(crate) fn get_simd_reg(vcpu: i64, reg: u32) -> Result<[u8; 16], Failure> {
    unsupported!("hv_get_simd_reg", vcpu: i64, reg: u32)
}
pub(crate) fn set_simd_reg(vcpu: i64, reg: u32, value: [u8; 16]) -> Result<(), Failure> {
    unsupported!("hv_set_simd_reg", vcpu: i64, reg: u32, value: [u8; 16])
}
pub(crate) fn set_pending_interrupt(vcpu: i64, fiq: bool, pending: bool) -> Result<(), Failure> {
    unsupported!("hv_set_pending_interrupt", vcpu: i64, fiq: bool, pending: bool)
}
pub(crate) fn get_vtimer_mask(vcpu: i64) -> Result<bool, Failure> { unsupported!("hv_get_vtimer_mask", vcpu: i64) }
pub(crate) fn set_vtimer_mask(vcpu: i64, masked: bool) -> Result<(), Failure> {
    unsupported!("hv_set_vtimer_mask", vcpu: i64, masked: bool)
}
pub(crate) fn get_vtimer_offset(vcpu: i64) -> Result<u64, Failure> { unsupported!("hv_get_vtimer_offset", vcpu: i64) }
pub(crate) fn set_vtimer_offset(vcpu: i64, offset: u64) -> Result<(), Failure> {
    unsupported!("hv_set_vtimer_offset", vcpu: i64, offset: u64)
}
pub(crate) fn get_exec_time(vcpu: i64) -> Result<u64, Failure> { unsupported!("hv_get_exec_time", vcpu: i64) }
pub(crate) fn gic_config() -> Result<GicConfig, Failure> { unsupported!("hv_gic_config") }
pub(crate) fn gic_create(vm: i64, distributor_base: i64, redistributor_base: i64) -> Result<(), Failure> {
    unsupported!("hv_gic_create", vm: i64, distributor_base: i64, redistributor_base: i64)
}
pub(crate) fn gic_destroy(vm: i64) -> Result<(), Failure> { unsupported!("hv_gic_destroy", vm: i64) }
pub(crate) fn gic_get_distributor_reg(reg: i64) -> Result<u64, Failure> {
    unsupported!("hv_gic_get_distributor_reg", reg: i64)
}
pub(crate) fn gic_set_distributor_reg(reg: i64, value: u64) -> Result<(), Failure> {
    unsupported!("hv_gic_set_distributor_reg", reg: i64, value: u64)
}
pub(crate) fn gic_get_redistributor_reg(vcpu: i64, reg: i64) -> Result<u64, Failure> {
    unsupported!("hv_gic_get_redistributor_reg", vcpu: i64, reg: i64)
}
pub(crate) fn gic_set_redistributor_reg(vcpu: i64, reg: i64, value: u64) -> Result<(), Failure> {
    unsupported!("hv_gic_set_redistributor_reg", vcpu: i64, reg: i64, value: u64)
}
pub(crate) fn gic_get_icc_reg(vcpu: i64, reg: i64) -> Result<u64, Failure> {
    unsupported!("hv_gic_get_icc_reg", vcpu: i64, reg: i64)
}
pub(crate) fn gic_set_icc_reg(vcpu: i64, reg: i64, value: u64) -> Result<(), Failure> {
    unsupported!("hv_gic_set_icc_reg", vcpu: i64, reg: i64, value: u64)
}
pub(crate) fn set_spi(vm: i64, intid: i64, level: bool) -> Result<(), Failure> {
    unsupported!("hv_set_spi", vm: i64, intid: i64, level: bool)
}
pub(crate) fn set_irq(vm: i64, intid: i64, level: bool) -> Result<(), Failure> {
    unsupported!("hv_set_irq", vm: i64, intid: i64, level: bool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vm_map_preserves_the_unsupported_error_for_permissions() {
        let file = tempfile::tempfile().unwrap();
        file.set_len(16).unwrap();
        let span = crate::source::Span::new(crate::source::SourceId::new(0), 0, 0);
        let mapping = crate::modules::fs::map_shared(&file, 16, span).unwrap();
        for perms in [
            Perms { read: true, write: false, exec: false },
            Perms { read: true, write: true, exec: true },
        ] {
            let failure = vm_map(1, &mapping, 0, 16, 0, perms).unwrap_err();
            assert_eq!(failure.kind, super::super::Kind::Unsupported);
            assert_eq!(failure.detail, "hv_vm_map needs Apple Silicon macOS with Hypervisor.framework; this host has no HVF capability");
            assert_eq!(failure.code, None);
        }
    }

    /// The fail-closed answers every host without Hypervisor.framework gets.
    #[test]
    fn every_entry_fails_closed_as_unsupported() {
        let failure = page_size().unwrap_err();
        assert_eq!(failure.kind, super::super::Kind::Unsupported);
        assert!(failure.detail.contains("Hypervisor.framework"), "{}", failure.detail);
        let failure = vm_create().unwrap_err();
        assert_eq!(failure.kind, super::super::Kind::Unsupported);
        assert!(failure.detail.contains("hv_vm_create"));
        let failure = gic_config().unwrap_err();
        assert_eq!(failure.kind, super::super::Kind::Unsupported);
        assert_eq!(max_vcpu_count().unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(vm_destroy(1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(vm_unmap(1, 0, 16384).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(vcpu_create(1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(vcpu_destroy(1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(resume(1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(exited_fd(1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(take_exit(1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(stop(1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(get_reg(1, 0).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(set_reg(1, 0, 1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(get_sys_reg(1, 0).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(set_sys_reg(1, 0, 1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(get_simd_reg(1, 0).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(set_simd_reg(1, 0, [0; 16]).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(set_pending_interrupt(1, false, true).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(get_vtimer_mask(1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(set_vtimer_mask(1, true).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(get_vtimer_offset(1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(set_vtimer_offset(1, 0).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(get_exec_time(1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(gic_create(1, 0, 0).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(gic_destroy(1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(gic_get_distributor_reg(0).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(gic_set_distributor_reg(0, 1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(gic_get_redistributor_reg(1, 0x10100).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(gic_set_redistributor_reg(1, 0x10100, 1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(gic_get_icc_reg(1, 0xc230).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(gic_set_icc_reg(1, 0xc230, 1).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(set_spi(1, 32, true).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(set_irq(1, 32, true).unwrap_err().kind, super::super::Kind::Unsupported);
        assert_eq!(register_names(RegisterKind::General).unwrap_err().kind, super::super::Kind::Unsupported);
    }
}
