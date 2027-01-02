//! The evaluator adapter of the `darwin.hv_*` operations. Handles cross the
//! boundary as integers; the module keeps every Hypervisor.framework object.

use std::collections::BTreeMap;
use std::os::fd::IntoRawFd;

use super::{
    Arc, ControlFlow, Evaluator, LoweredValue, NativeArgumentValues, RuntimeError, RuntimeOp, Span,
    lowered_bool_arg_or, lowered_int_arg, lowered_result_err_value, lowered_result_ok,
};
use crate::modules::darwin::{self, Exit, Failure, GicConfig, Perms};
use crate::runtime::eval::LoweredTagValue;
use crate::symbol::Name;

const OP_VM_CREATE: &str = "hv_vm_create";
const OP_VM_DESTROY: &str = "hv_vm_destroy";
const OP_MAX_VCPU_COUNT: &str = "hv_max_vcpu_count";
const OP_PAGE_SIZE: &str = "hv_page_size";
const OP_VM_MAP: &str = "hv_vm_map";
const OP_VM_UNMAP: &str = "hv_vm_unmap";
const OP_VCPU_CREATE: &str = "hv_vcpu_create";
const OP_VCPU_DESTROY: &str = "hv_vcpu_destroy";
const OP_RESUME: &str = "hv_resume";
const OP_EXITED: &str = "hv_exited";
const OP_TAKE_EXIT: &str = "hv_take_exit";
const OP_STOP: &str = "hv_stop";
const OP_GET_REG: &str = "hv_get_reg";
const OP_SET_REG: &str = "hv_set_reg";
const OP_GET_SYS_REG: &str = "hv_get_sys_reg";
const OP_SET_SYS_REG: &str = "hv_set_sys_reg";
const OP_GET_SIMD_REG: &str = "hv_get_simd_reg";
const OP_SET_SIMD_REG: &str = "hv_set_simd_reg";
const OP_SET_PENDING_INTERRUPT: &str = "hv_set_pending_interrupt";
const OP_GET_VTIMER_MASK: &str = "hv_get_vtimer_mask";
const OP_SET_VTIMER_MASK: &str = "hv_set_vtimer_mask";
const OP_GET_VTIMER_OFFSET: &str = "hv_get_vtimer_offset";
const OP_SET_VTIMER_OFFSET: &str = "hv_set_vtimer_offset";
const OP_GET_EXEC_TIME: &str = "hv_get_exec_time";
const OP_GIC_CONFIG: &str = "hv_gic_config";
const OP_GIC_CREATE: &str = "hv_gic_create";
const OP_GIC_DESTROY: &str = "hv_gic_destroy";
const OP_SET_SPI: &str = "hv_set_spi";
const OP_SET_IRQ: &str = "hv_set_irq";
const OP_GIC_GET_DISTRIBUTOR_REG: &str = "hv_gic_get_distributor_reg";
const OP_GIC_SET_DISTRIBUTOR_REG: &str = "hv_gic_set_distributor_reg";
const OP_GIC_GET_REDISTRIBUTOR_REG: &str = "hv_gic_get_redistributor_reg";
const OP_GIC_SET_REDISTRIBUTOR_REG: &str = "hv_gic_set_redistributor_reg";
const OP_GIC_GET_ICC_REG: &str = "hv_gic_get_icc_reg";
const OP_GIC_SET_ICC_REG: &str = "hv_gic_set_icc_reg";

fn record<const N: usize>(fields: [(&str, LoweredValue); N]) -> LoweredValue {
    LoweredValue::Record(Arc::new(
        BTreeMap::from(fields.map(|(name, value)| (Arc::from(name), value))),
    ))
}

fn tag(enum_name: &str, variant: &str, fields: smallvec::SmallVec<[LoweredValue; 3]>) -> LoweredValue {
    LoweredValue::Tag(Arc::new(LoweredTagValue {
        type_name: Name::intern(enum_name),
        name: Arc::from(variant),
        fields,
        wire: None,
    }))
}

/// The variant name of a checked enum argument.
fn variant_argument<'a>(
    value: Option<&'a LoweredValue>,
    enum_name: &str,
    operation: &str,
    what: &str,
    span: Span,
) -> Result<&'a str, RuntimeError> {
    match value {
        Some(LoweredValue::Tag(tag))
            if tag.type_name == Name::intern(enum_name) && tag.fields.is_empty() =>
        {
            Ok(tag.name.as_ref())
        }
        Some(other) => Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected {what}, found {}", other.type_name()),
        )
        .with_span(span)),
        None => Err(RuntimeError::new("arity", format!("{operation} expected {what}")).with_span(span)),
    }
}

fn bool_field(record: &crate::runtime::value::RecordMap, field: &str, operation: &str, span: Span) -> Result<bool, RuntimeError> {
    match record.get(field) {
        Some(crate::runtime::value::Value::Bool(value)) => Ok(*value),
        _ => Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected the record field {field}: Bool"),
        )
        .with_span(span)),
    }
}

fn permutation_argument(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<Perms, RuntimeError> {
    let record = super::lowered_record_arg(value, operation, span)?;
    Ok(Perms {
        read: bool_field(&record, "read", operation, span)?,
        write: bool_field(&record, "write", operation, span)?,
        exec: bool_field(&record, "exec", operation, span)?,
    })
}

/// The 16 bytes of `hv_set_simd_reg`; a wrong length or another value is HvError.Invalid.
fn simd_bytes(value: Option<&LoweredValue>) -> Result<[u8; 16], Failure> {
    match value {
        Some(LoweredValue::Bytes(bytes)) if bytes.len() == 16 => {
            let mut out = [0u8; 16];
            out.copy_from_slice(bytes);
            Ok(out)
        }
        Some(LoweredValue::Bytes(bytes)) => {
            Err(Failure::invalid(format!("the SIMD register value must be 16 bytes, not {}", bytes.len())))
        }
        Some(other) => Err(Failure::invalid(format!("the SIMD register value must be Bytes, not {}", other.type_name()))),
        None => Err(Failure::invalid("the SIMD register value is missing")),
    }
}

#[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
fn exit_value(exit: Exit) -> LoweredValue {
    let enum_name = xsh_registry::enums::HV_EXIT;
    match exit {
        Exit::Exception { syndrome, virtual_address, physical_address } => tag(
            enum_name,
            "Exception",
            smallvec::smallvec![record([
                ("syndrome", LoweredValue::Int(syndrome as i64)),
                ("virtual_address", LoweredValue::Int(virtual_address as i64)),
                ("physical_address", LoweredValue::Int(physical_address as i64)),
            ])],
        ),
        other => tag(enum_name, other.variant(), smallvec::smallvec![]),
    }
}

#[cfg(not(any(all(target_os = "macos", target_arch = "aarch64"), test)))]
fn exit_value(exit: Exit) -> LoweredValue {
    // The unsupported backend cannot successfully return a guest exit.
    match exit {}
}

fn gic_config_value(config: GicConfig) -> LoweredValue {
    record([
        ("distributor_size", LoweredValue::Int(config.distributor_size as i64)),
        ("distributor_base_alignment", LoweredValue::Int(config.distributor_base_alignment as i64)),
        ("redistributor_size", LoweredValue::Int(config.redistributor_size as i64)),
        ("redistributor_region_size", LoweredValue::Int(config.redistributor_region_size as i64)),
        ("redistributor_base_alignment", LoweredValue::Int(config.redistributor_base_alignment as i64)),
        ("spi_base", LoweredValue::Int(i64::from(config.spi_base))),
        ("spi_count", LoweredValue::Int(i64::from(config.spi_count))),
        ("timer_irq", LoweredValue::Int(i64::from(config.timer_irq))),
    ])
}

fn variant_list(enum_name: &str, names: &[&str]) -> LoweredValue {
    LoweredValue::List(
        names
            .iter()
            .map(|name| tag(enum_name, name, smallvec::smallvec![]))
            .collect(),
    )
}

impl Evaluator {
    /// Runs one `darwin.hv_*` operation. Every argument was checked by the
    /// checker, so a wrong shape here is an internal fault.
    pub(super) fn eval_lowered_darwin_hv(
        &mut self,
        op: RuntimeOp,
        values: NativeArgumentValues,
        span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = match op {
            RuntimeOp::DarwinHvVmCreate => {
                finish(OP_VM_CREATE, darwin::vm_create().map(LoweredValue::Int), span)
            }
            RuntimeOp::DarwinHvVmDestroy => {
                let vm = lowered_int_arg(values.get(0).cloned(), "darwin.hv_vm_destroy", span)?;
                finish(OP_VM_DESTROY, darwin::vm_destroy(vm).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvMaxVcpuCount => {
                finish(OP_MAX_VCPU_COUNT, darwin::max_vcpu_count().map(LoweredValue::Int), span)
            }
            RuntimeOp::DarwinHvPageSize => finish(
                OP_PAGE_SIZE,
                darwin::page_size().map(|size| LoweredValue::Int(size as i64)),
                span,
            ),
            RuntimeOp::DarwinHvVmMap => {
                const OP: &str = "darwin.hv_vm_map";
                let vm = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let offset = lowered_int_arg(values.get(2).cloned(), OP, span)?;
                let length = lowered_int_arg(values.get(3).cloned(), OP, span)?;
                let ipa = lowered_int_arg(values.get(4).cloned(), OP, span)?;
                let perms = permutation_argument(values.get(5).cloned(), OP, span)?;
                let mapping = match self.lowered_active_map(values.get(1), span)? {
                    Ok(mapping) => mapping,
                    Err(error) => return Ok(ControlFlow::Continue(lowered_result_err_value(error))),
                };
                let mapped = darwin::vm_map(vm, mapping, offset, length, ipa, perms).map(|()| LoweredValue::Unit);
                finish(OP_VM_MAP, mapped, span)
            }
            RuntimeOp::DarwinHvVmUnmap => {
                let vm = lowered_int_arg(values.get(0).cloned(), "darwin.hv_vm_unmap", span)?;
                let ipa = lowered_int_arg(values.get(1).cloned(), "darwin.hv_vm_unmap", span)?;
                let length = lowered_int_arg(values.get(2).cloned(), "darwin.hv_vm_unmap", span)?;
                finish(OP_VM_UNMAP, darwin::vm_unmap(vm, ipa, length).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvVcpuCreate => {
                let vm = lowered_int_arg(values.get(0).cloned(), "darwin.hv_vcpu_create", span)?;
                finish(OP_VCPU_CREATE, darwin::vcpu_create(vm).map(LoweredValue::Int), span)
            }
            RuntimeOp::DarwinHvVcpuDestroy => {
                let vcpu = lowered_int_arg(values.get(0).cloned(), "darwin.hv_vcpu_destroy", span)?;
                finish(OP_VCPU_DESTROY, darwin::vcpu_destroy(vcpu).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvResume => {
                let vcpu = lowered_int_arg(values.get(0).cloned(), "darwin.hv_resume", span)?;
                finish(OP_RESUME, darwin::resume(vcpu).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvExited => {
                let vcpu = lowered_int_arg(values.get(0).cloned(), "darwin.hv_exited", span)?;
                finish(
                    OP_EXITED,
                    darwin::exited_fd(vcpu).map(|fd| LoweredValue::Int(fd.into_raw_fd().into())),
                    span,
                )
            }
            RuntimeOp::DarwinHvTakeExit => {
                let vcpu = lowered_int_arg(values.get(0).cloned(), "darwin.hv_take_exit", span)?;
                finish(OP_TAKE_EXIT, darwin::take_exit(vcpu).map(exit_value), span)
            }
            RuntimeOp::DarwinHvStop => {
                let vm = lowered_int_arg(values.get(0).cloned(), "darwin.hv_stop", span)?;
                finish(OP_STOP, darwin::stop(vm).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvGetReg => {
                const OP: &str = "darwin.hv_get_reg";
                let vcpu = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let name = variant_argument(values.get(1), xsh_registry::enums::HV_REG, OP, "HvReg", span)?;
                let reg = darwin::gpr_id(name).ok_or_else(|| RuntimeError::new("type-error", format!("{OP} has no register {name}")).with_span(span))?;
                finish(OP_GET_REG, darwin::get_reg(vcpu, reg).map(|value| LoweredValue::Int(value as i64)), span)
            }
            RuntimeOp::DarwinHvSetReg => {
                const OP: &str = "darwin.hv_set_reg";
                let vcpu = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let name = variant_argument(values.get(1), xsh_registry::enums::HV_REG, OP, "HvReg", span)?;
                let reg = darwin::gpr_id(name).ok_or_else(|| RuntimeError::new("type-error", format!("{OP} has no register {name}")).with_span(span))?;
                let value = lowered_int_arg(values.get(2).cloned(), OP, span)?;
                finish(OP_SET_REG, darwin::set_reg(vcpu, reg, value as u64).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvGetSysReg => {
                const OP: &str = "darwin.hv_get_sys_reg";
                let vcpu = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let name = variant_argument(values.get(1), xsh_registry::enums::HV_SYS_REG, OP, "HvSysReg", span)?;
                let reg = darwin::sys_id(name).ok_or_else(|| RuntimeError::new("type-error", format!("{OP} has no system register {name}")).with_span(span))?;
                finish(OP_GET_SYS_REG, darwin::get_sys_reg(vcpu, reg).map(|value| LoweredValue::Int(value as i64)), span)
            }
            RuntimeOp::DarwinHvSetSysReg => {
                const OP: &str = "darwin.hv_set_sys_reg";
                let vcpu = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let name = variant_argument(values.get(1), xsh_registry::enums::HV_SYS_REG, OP, "HvSysReg", span)?;
                let reg = darwin::sys_id(name).ok_or_else(|| RuntimeError::new("type-error", format!("{OP} has no system register {name}")).with_span(span))?;
                let value = lowered_int_arg(values.get(2).cloned(), OP, span)?;
                finish(OP_SET_SYS_REG, darwin::set_sys_reg(vcpu, reg, value as u64).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvGetSimdReg => {
                const OP: &str = "darwin.hv_get_simd_reg";
                let vcpu = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let name = variant_argument(values.get(1), xsh_registry::enums::HV_SIMD_REG, OP, "HvSimdReg", span)?;
                let reg = darwin::simd_id(name).ok_or_else(|| RuntimeError::new("type-error", format!("{OP} has no SIMD register {name}")).with_span(span))?;
                finish(
                    OP_GET_SIMD_REG,
                    darwin::get_simd_reg(vcpu, reg).map(|bytes| LoweredValue::Bytes(bytes.to_vec().into())),
                    span,
                )
            }
            RuntimeOp::DarwinHvSetSimdReg => {
                const OP: &str = "darwin.hv_set_simd_reg";
                let vcpu = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let name = variant_argument(values.get(1), xsh_registry::enums::HV_SIMD_REG, OP, "HvSimdReg", span)?;
                let reg = darwin::simd_id(name).ok_or_else(|| RuntimeError::new("type-error", format!("{OP} has no SIMD register {name}")).with_span(span))?;
                let bytes = simd_bytes(values.get(2));
                let result = bytes.and_then(|bytes| darwin::set_simd_reg(vcpu, reg, bytes).map(|()| LoweredValue::Unit));
                finish(OP_SET_SIMD_REG, result, span)
            }
            RuntimeOp::DarwinHvRegisters => finish(
                "hv_registers",
                darwin::register_names(darwin::RegisterKind::General)
                    .map(|names| variant_list(xsh_registry::enums::HV_REG, &names)),
                span,
            ),
            RuntimeOp::DarwinHvSysRegisters => finish(
                "hv_sys_registers",
                darwin::register_names(darwin::RegisterKind::System)
                    .map(|names| variant_list(xsh_registry::enums::HV_SYS_REG, &names)),
                span,
            ),
            RuntimeOp::DarwinHvSimdRegisters => finish(
                "hv_simd_registers",
                darwin::register_names(darwin::RegisterKind::Simd)
                    .map(|names| variant_list(xsh_registry::enums::HV_SIMD_REG, &names)),
                span,
            ),
            RuntimeOp::DarwinHvSetPendingInterrupt => {
                const OP: &str = "darwin.hv_set_pending_interrupt";
                let vcpu = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let name = variant_argument(values.get(1), xsh_registry::enums::HV_INTERRUPT, OP, "HvInterrupt", span)?;
                let fiq = darwin::interrupt_is_fiq(name).ok_or_else(|| RuntimeError::new("type-error", format!("{OP} has no interrupt {name}")).with_span(span))?;
                let pending = lowered_bool_arg_or(values.get(2).cloned(), false, OP, span)?;
                finish(OP_SET_PENDING_INTERRUPT, darwin::set_pending_interrupt(vcpu, fiq, pending).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvGetVtimerMask => {
                let vcpu = lowered_int_arg(values.get(0).cloned(), "darwin.hv_get_vtimer_mask", span)?;
                finish(OP_GET_VTIMER_MASK, darwin::get_vtimer_mask(vcpu).map(LoweredValue::Bool), span)
            }
            RuntimeOp::DarwinHvSetVtimerMask => {
                let vcpu = lowered_int_arg(values.get(0).cloned(), "darwin.hv_set_vtimer_mask", span)?;
                let masked = lowered_bool_arg_or(values.get(1).cloned(), false, "darwin.hv_set_vtimer_mask", span)?;
                finish(OP_SET_VTIMER_MASK, darwin::set_vtimer_mask(vcpu, masked).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvGetVtimerOffset => {
                let vcpu = lowered_int_arg(values.get(0).cloned(), "darwin.hv_get_vtimer_offset", span)?;
                finish(OP_GET_VTIMER_OFFSET, darwin::get_vtimer_offset(vcpu).map(|value| LoweredValue::Int(value as i64)), span)
            }
            RuntimeOp::DarwinHvSetVtimerOffset => {
                let vcpu = lowered_int_arg(values.get(0).cloned(), "darwin.hv_set_vtimer_offset", span)?;
                let offset = lowered_int_arg(values.get(1).cloned(), "darwin.hv_set_vtimer_offset", span)?;
                let offset = u64::try_from(offset)
                    .map_err(|_| Failure::invalid("the vtimer offset must not be negative"));
                let result = offset.and_then(|offset| darwin::set_vtimer_offset(vcpu, offset).map(|()| LoweredValue::Unit));
                finish(OP_SET_VTIMER_OFFSET, result, span)
            }
            RuntimeOp::DarwinHvGetExecTime => {
                let vcpu = lowered_int_arg(values.get(0).cloned(), "darwin.hv_get_exec_time", span)?;
                finish(OP_GET_EXEC_TIME, darwin::get_exec_time(vcpu).map(|value| LoweredValue::Int(value as i64)), span)
            }
            RuntimeOp::DarwinHvGicConfig => {
                finish(OP_GIC_CONFIG, darwin::gic_config().map(gic_config_value), span)
            }
            RuntimeOp::DarwinHvGicCreate => {
                let vm = lowered_int_arg(values.get(0).cloned(), "darwin.hv_gic_create", span)?;
                let distributor = lowered_int_arg(values.get(1).cloned(), "darwin.hv_gic_create", span)?;
                let redistributor = lowered_int_arg(values.get(2).cloned(), "darwin.hv_gic_create", span)?;
                finish(OP_GIC_CREATE, darwin::gic_create(vm, distributor, redistributor).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvGicDestroy => {
                let vm = lowered_int_arg(values.get(0).cloned(), "darwin.hv_gic_destroy", span)?;
                finish(OP_GIC_DESTROY, darwin::gic_destroy(vm).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvSetSpi => {
                let vm = lowered_int_arg(values.get(0).cloned(), "darwin.hv_set_spi", span)?;
                let intid = lowered_int_arg(values.get(1).cloned(), "darwin.hv_set_spi", span)?;
                let level = lowered_bool_arg_or(values.get(2).cloned(), false, "darwin.hv_set_spi", span)?;
                finish(OP_SET_SPI, darwin::set_spi(vm, intid, level).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvSetIrq => {
                let vm = lowered_int_arg(values.get(0).cloned(), "darwin.hv_set_irq", span)?;
                let intid = lowered_int_arg(values.get(1).cloned(), "darwin.hv_set_irq", span)?;
                let level = lowered_bool_arg_or(values.get(2).cloned(), false, "darwin.hv_set_irq", span)?;
                finish(OP_SET_IRQ, darwin::set_irq(vm, intid, level).map(|()| LoweredValue::Unit), span)
            }
            RuntimeOp::DarwinHvGicGetDistributorReg => {
                const OP: &str = "darwin.hv_gic_get_distributor_reg";
                let reg = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                finish(
                    OP_GIC_GET_DISTRIBUTOR_REG,
                    darwin::gic_get_distributor_reg(reg).map(|value| LoweredValue::Int(value as i64)),
                    span,
                )
            }
            RuntimeOp::DarwinHvGicSetDistributorReg => {
                const OP: &str = "darwin.hv_gic_set_distributor_reg";
                let reg = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let value = lowered_int_arg(values.get(1).cloned(), OP, span)?;
                finish(
                    OP_GIC_SET_DISTRIBUTOR_REG,
                    darwin::gic_set_distributor_reg(reg, value as u64).map(|()| LoweredValue::Unit),
                    span,
                )
            }
            RuntimeOp::DarwinHvGicGetRedistributorReg => {
                const OP: &str = "darwin.hv_gic_get_redistributor_reg";
                let vcpu = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let reg = lowered_int_arg(values.get(1).cloned(), OP, span)?;
                finish(
                    OP_GIC_GET_REDISTRIBUTOR_REG,
                    darwin::gic_get_redistributor_reg(vcpu, reg).map(|value| LoweredValue::Int(value as i64)),
                    span,
                )
            }
            RuntimeOp::DarwinHvGicSetRedistributorReg => {
                const OP: &str = "darwin.hv_gic_set_redistributor_reg";
                let vcpu = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let reg = lowered_int_arg(values.get(1).cloned(), OP, span)?;
                let value = lowered_int_arg(values.get(2).cloned(), OP, span)?;
                finish(
                    OP_GIC_SET_REDISTRIBUTOR_REG,
                    darwin::gic_set_redistributor_reg(vcpu, reg, value as u64).map(|()| LoweredValue::Unit),
                    span,
                )
            }
            RuntimeOp::DarwinHvGicGetIccReg => {
                const OP: &str = "darwin.hv_gic_get_icc_reg";
                let vcpu = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let reg = lowered_int_arg(values.get(1).cloned(), OP, span)?;
                finish(
                    OP_GIC_GET_ICC_REG,
                    darwin::gic_get_icc_reg(vcpu, reg).map(|value| LoweredValue::Int(value as i64)),
                    span,
                )
            }
            RuntimeOp::DarwinHvGicSetIccReg => {
                const OP: &str = "darwin.hv_gic_set_icc_reg";
                let vcpu = lowered_int_arg(values.get(0).cloned(), OP, span)?;
                let reg = lowered_int_arg(values.get(1).cloned(), OP, span)?;
                let value = lowered_int_arg(values.get(2).cloned(), OP, span)?;
                finish(
                    OP_GIC_SET_ICC_REG,
                    darwin::gic_set_icc_reg(vcpu, reg, value as u64).map(|()| LoweredValue::Unit),
                    span,
                )
            }
            _ => unreachable!("unexpected darwin.hv operation"),
        };
        Ok(ControlFlow::Continue(value))
    }
}

fn finish(operation: &str, result: Result<LoweredValue, Failure>, span: Span) -> LoweredValue {
    match result {
        Ok(value) => lowered_result_ok(value),
        Err(failure) => lowered_result_err_value(darwin::failure(operation, failure, span)),
    }
}
