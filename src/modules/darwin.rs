//! Apple Silicon Hypervisor.framework capability.
//!
//! XSH owns the VM, each vCPU and one host thread per vCPU, because
//! Hypervisor.framework binds a vCPU and every register operation to the thread
//! that created it. A script holds an opaque integer handle for the VM and for
//! each vCPU; the runtime never hands out a Hypervisor pointer. The module
//! keeps one VM per process and stops, unmaps and destroys what remains when
//! the VM is destroyed.
//!
//! On any other platform every entry fails with `HvError.Unsupported`.

use crate::runtime::value::{RecordMap, RuntimeError};
use crate::source::Span;
use std::sync::Arc;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod hv;
// Built on every host so the fail-closed answers are unit-testable here.
#[cfg(any(not(all(target_os = "macos", target_arch = "aarch64")), test))]
mod unsupported;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(crate) use hv::{
    exited_fd, get_exec_time, get_reg, get_simd_reg, get_sys_reg, get_vtimer_mask,
    get_vtimer_offset, gic_config, gic_create, gic_destroy, gic_get_distributor_reg, gic_get_icc_reg,
    gic_get_redistributor_reg, gic_set_distributor_reg, gic_set_icc_reg, gic_set_redistributor_reg,
    max_vcpu_count, page_size, register_names, resume, set_pending_interrupt, set_reg, set_simd_reg,
    set_irq, set_spi, set_sys_reg, set_vtimer_mask, set_vtimer_offset, stop, take_exit, vcpu_create,
    vcpu_destroy, vm_create, vm_destroy, vm_map, vm_unmap,
};
#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
pub(crate) use unsupported::{
    exited_fd, get_exec_time, get_reg, get_simd_reg, get_sys_reg, get_vtimer_mask,
    get_vtimer_offset, gic_config, gic_create, gic_destroy, gic_get_distributor_reg, gic_get_icc_reg,
    gic_get_redistributor_reg, gic_set_distributor_reg, gic_set_icc_reg, gic_set_redistributor_reg,
    max_vcpu_count, page_size, register_names, resume, set_pending_interrupt, set_reg, set_simd_reg,
    set_irq, set_spi, set_sys_reg, set_vtimer_mask, set_vtimer_offset, stop, take_exit, vcpu_create,
    vcpu_destroy, vm_create, vm_destroy, vm_map, vm_unmap,
};

/// Which register set `hv_registers`, `hv_sys_registers` or `hv_simd_registers` lists.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RegisterKind {
    General,
    System,
    Simd,
}

mod sys_regs;

/// The guest page size on Apple Silicon; `page_size` reports it.
#[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
pub(crate) const PAGE_SIZE: u64 = 16 * 1024;

/// The general-purpose register names by `hv_reg_t` value: X0 to X30, PC,
/// FPCR, FPSR, CPSR.
pub(crate) const GPR_NAMES: [&str; 35] = [
    "X0", "X1", "X2", "X3", "X4", "X5", "X6", "X7", "X8", "X9", "X10", "X11", "X12", "X13", "X14",
    "X15", "X16", "X17", "X18", "X19", "X20", "X21", "X22", "X23", "X24", "X25", "X26", "X27",
    "X28", "X29", "X30", "PC", "FPCR", "FPSR", "CPSR",
];

/// The SIMD register names by `hv_simd_fp_reg_t` value: Q0 to Q31.
pub(crate) const SIMD_NAMES: [&str; 32] = [
    "Q0", "Q1", "Q2", "Q3", "Q4", "Q5", "Q6", "Q7", "Q8", "Q9", "Q10", "Q11", "Q12", "Q13", "Q14",
    "Q15", "Q16", "Q17", "Q18", "Q19", "Q20", "Q21", "Q22", "Q23", "Q24", "Q25", "Q26", "Q27",
    "Q28", "Q29", "Q30", "Q31",
];

/// The `hv_reg_t` value of a `darwin.HvReg` variant.
pub(crate) fn gpr_id(name: &str) -> Option<u32> {
    GPR_NAMES.iter().position(|candidate| *candidate == name).map(|index| index as u32)
}

/// The `hv_simd_fp_reg_t` value of a `darwin.HvSimdReg` variant.
pub(crate) fn simd_id(name: &str) -> Option<u32> {
    SIMD_NAMES.iter().position(|candidate| *candidate == name).map(|index| index as u32)
}

/// The `hv_sys_reg_t` value of a `darwin.HvSysReg` variant.
pub(crate) fn sys_id(name: &str) -> Option<u16> {
    sys_regs::SYS_REGS.iter().find(|(candidate, _)| *candidate == name).map(|(_, value)| *value)
}

/// The `darwin.HvReg` variant name of an `hv_reg_t` value.
#[cfg(test)]
pub(crate) fn gpr_name(id: u32) -> Option<&'static str> {
    GPR_NAMES.get(id as usize).copied()
}

/// The `darwin.HvSysReg` variant name of an `hv_sys_reg_t` value.
#[cfg(test)]
pub(crate) fn sys_name(id: u16) -> Option<&'static str> {
    sys_regs::SYS_REGS.iter().find(|(_, value)| *value == id).map(|(name, _)| *name)
}

/// Whether a `darwin.HvInterrupt` variant names the FIQ line.
pub(crate) fn interrupt_is_fiq(name: &str) -> Option<bool> {
    match name {
        "Irq" => Some(false),
        "Fiq" => Some(true),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
    Denied,
    Unsupported,
    Invalid,
    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
    Busy,
    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
    Closed,
    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
    Host,
}

impl Kind {
    fn variant(self) -> &'static str {
        match self {
            #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
            Self::Denied => "Denied",
            Self::Unsupported => "Unsupported",
            Self::Invalid => "Invalid",
            #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
            Self::Busy => "Busy",
            #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
            Self::Closed => "Closed",
            #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
            Self::Host => "Host",
        }
    }
}

/// A Hypervisor.framework failure before it becomes a script error value.
#[derive(Clone, Debug)]
pub(crate) struct Failure {
    pub(crate) kind: Kind,
    pub(crate) detail: String,
    /// A Hypervisor.framework return code, where the host reported one.
    pub(crate) code: Option<i64>,
}

impl Failure {
    pub(crate) fn new(kind: Kind, detail: impl Into<String>) -> Self {
        Self { kind, detail: detail.into(), code: None }
    }

    pub(crate) fn invalid(detail: impl Into<String>) -> Self {
        Self::new(Kind::Invalid, detail)
    }

    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
    pub(crate) fn closed() -> Self {
        Self::new(Kind::Closed, "the handle was destroyed")
    }

    pub(crate) fn unsupported(detail: impl Into<String>) -> Self {
        Self::new(Kind::Unsupported, detail)
    }

}

/// The exit reason of a stopped vCPU, as `hv_take_exit` reports it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Exit {
    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
    Canceled,
    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
    Exception { syndrome: u64, virtual_address: u64, physical_address: u64 },
    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
    VtimerActivated,
    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
    Unknown,
}

/// The guest-memory permissions of `hv_vm_map`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Perms {
    pub(crate) read: bool,
    pub(crate) write: bool,
    pub(crate) exec: bool,
}

/// The GIC v3 geometry of `hv_gic_config`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct GicConfig {
    pub(crate) distributor_size: u64,
    pub(crate) distributor_base_alignment: u64,
    pub(crate) redistributor_size: u64,
    pub(crate) redistributor_region_size: u64,
    pub(crate) redistributor_base_alignment: u64,
    pub(crate) spi_base: u32,
    pub(crate) spi_count: u32,
    pub(crate) timer_irq: u32,
}

#[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
impl Exit {
    /// The `darwin.HvExit` variant name.
    pub(crate) fn variant(self) -> &'static str {
        match self {
            Self::Canceled => "Canceled",
            Self::Exception { .. } => "Exception",
            Self::VtimerActivated => "VtimerActivated",
            Self::Unknown => "Unknown",
        }
    }
}

impl GicConfig {
    /// Whether `intid` is in the host's SPI range.
    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
    pub(crate) fn holds_spi(&self, intid: i64) -> bool {
        intid >= i64::from(self.spi_base) && intid < i64::from(self.spi_base) + i64::from(self.spi_count)
    }
}

/// Builds the structured `HvError` a failed operation reports. The operation
/// text is added once here, as the message prefix and the `operation` field.
pub(crate) fn failure(operation: &str, failure: Failure, span: Span) -> RuntimeError {
    let variant = failure.kind.variant();
    let message = format!("darwin.{operation}: {}", failure.detail);
    let payload = RecordMap::from([
        (Arc::from("message"), crate::runtime::value::Value::Str(message.as_str().into())),
        (Arc::from("operation"), crate::runtime::value::Value::Str(operation.into())),
        (Arc::from("code"), failure.code.map_or(crate::runtime::value::Value::Null, crate::runtime::value::Value::Int)),
    ]);
    let facets = xsh_registry::errors::HV_ERROR_VARIANTS
        .iter()
        .find(|candidate| candidate.name == variant)
        .expect("registered HvError variant")
        .facets
        .iter()
        .map(|facet| facet.name().to_string())
        .collect();
    RuntimeError::structured("HvError", variant, payload, facets, message).with_span(span)
}

/// The failure an entry reports off Apple Silicon.
#[cfg(any(test, not(all(target_os = "macos", target_arch = "aarch64"))))]
pub(crate) fn unsupported_platform(operation: &str) -> Failure {
    Failure::unsupported(format!(
        "{operation} needs Apple Silicon macOS with Hypervisor.framework; this host has no HVF capability"
    ))
}

#[cfg(test)]
mod tests {
    use super::{Exit, Failure, GPR_NAMES, Kind, SIMD_NAMES, gpr_id, gpr_name, simd_id, sys_id, sys_name, sys_regs};

    #[test]
    fn host_only_shapes_keep_their_script_variants() {
        for (kind, expected) in [
            (Kind::Denied, "Denied"),
            (Kind::Busy, "Busy"),
            (Kind::Closed, "Closed"),
            (Kind::Host, "Host"),
        ] {
            assert_eq!(Failure::new(kind, "test").kind.variant(), expected);
        }
        let closed = Failure::closed();
        assert_eq!(closed.kind.variant(), "Closed");
        assert_eq!(closed.detail, "the handle was destroyed");
        for (exit, expected) in [
            (Exit::Canceled, "Canceled"),
            (Exit::Exception { syndrome: 0, virtual_address: 0, physical_address: 0 }, "Exception"),
            (Exit::VtimerActivated, "VtimerActivated"),
            (Exit::Unknown, "Unknown"),
        ] {
            assert_eq!(exit.variant(), expected);
        }
    }

    #[test]
    fn register_tables_round_trip_their_names() {
        for (index, name) in GPR_NAMES.iter().enumerate() {
            assert_eq!(gpr_id(name), Some(index as u32));
            assert_eq!(gpr_name(index as u32), Some(*name));
        }
        assert_eq!(gpr_id("X31"), None);
        assert_eq!(gpr_name(35), None);
        for (index, name) in SIMD_NAMES.iter().enumerate() {
            assert_eq!(simd_id(name), Some(index as u32));
        }
        assert_eq!(simd_id("Q32"), None);
        for (name, value) in sys_regs::SYS_REGS {
            assert_eq!(sys_id(name), Some(*value));
            assert_eq!(sys_name(*value), Some(*name));
        }
        assert_eq!(sys_id("Unknown"), None);
    }

    #[test]
    fn register_names_match_the_registered_enums() {
        let gpr = xsh_registry::enums::builtin_enum(xsh_registry::enums::HV_REG).expect("HvReg enum");
        let gpr_names: Vec<&str> = gpr.variants.iter().map(|variant| variant.name).collect();
        assert_eq!(gpr_names, GPR_NAMES);
        let simd = xsh_registry::enums::builtin_enum(xsh_registry::enums::HV_SIMD_REG).expect("HvSimdReg enum");
        let simd_names: Vec<&str> = simd.variants.iter().map(|variant| variant.name).collect();
        assert_eq!(simd_names, SIMD_NAMES);
        let sys = xsh_registry::enums::builtin_enum(xsh_registry::enums::HV_SYS_REG).expect("HvSysReg enum");
        let sys_names: Vec<&str> = sys.variants.iter().map(|variant| variant.name).collect();
        let table_names: Vec<&str> = sys_regs::SYS_REGS.iter().map(|(name, _)| *name).collect();
        assert_eq!(sys_names, table_names);
    }
}
