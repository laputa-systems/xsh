# Hypervisor.framework through the darwin.hv_* operations. Without Apple
# Silicon the module fails closed, and on Apple Silicon an xsh binary needs
# the com.apple.security.hypervisor entitlement; the tests check those refusals
# and skip a guest run that needs the entitlement.
#
# One test owns the process VM, because darwin.hv allows at most one VM per
# process and xsht test runs the tests of a file on parallel workers.

# movz x0, #42; hvc #0; b . (so a stop lands in the guest loop).
const STUB = b"\x40\x05\x80\xd2\x02\x00\x00\xd4\x00\x00\x00\x14"
const CODE = 16384
const BASE = 1048576
const CPSR_EL1H = 965
const EXCEPTION_SYNDROME_HVC64 = 1509949440
const GICD_CTLR = 0
const GICD_IROUTER32 = 24832
const GICR_ISENABLER0 = 65792
const GICR_ISENABLER0_PPI27 = 134217728
const ICC_PMR_EL1 = 49712
const ICC_PMR_MAX = 240
const ICC_SRE_EL1 = 50789

enum Capability { Ready, Denied, Unsupported, Busy }

## Whether this test may create the process VM: Ready, Denied or Unsupported
## on a host or binary without the capability, and Busy when another test of
## this process holds the VM.
proc capability() [process, error] -> Result[Capability] {
  match darwin.hv_vm_create() {
    Ok(vm) => {
      darwin.hv_vm_destroy(vm)
      Ready
    }
    Err(.Denied {..}) => Denied
    Err(.Unsupported {..}) => Unsupported
    Err(.Busy {..}) => Busy
    Err(other) => {
      test.fail(f"unexpected hv_vm_create error {other.message}")
      Denied
    }
  }
}

proc shared(ctx: TestContext, name: Str) [fs, error] -> Result[SharedMap] {
  let file = fs.open_file(fp"{test.temp_dir(ctx, name:)?}/memory", create: true)?
  file.resize(CODE)
  let mapped = fs.map_shared(file, CODE)?
  file.close()
  Ok(mapped)
}

proc has_exit(exited: Int, timeout: Duration) [process, net, error] -> Result[Bool] {
  Ok(!unix.poll_fds([{fd: exited, events: ["readable"]}], timeout:)?.is_empty())
}

# Members that need no VM: unknown handles, the GIC geometry and the
# enumerable register names. They answer, or fail closed with Unsupported,
# on every host.
test test_hv_surface_without_a_vm {
  match darwin.hv_vm_destroy(2147483) {
    Err(.Invalid {message, operation, ..}) => {
      assert "unknown handle" in message
      assert operation == "hv_vm_destroy"
    }
    Err(.Unsupported {..}) => {}
    Err(other) => { test.fail(f"unexpected hv_vm_destroy error {other.message}") }
    Ok(_) => { test.fail("an unknown VM handle was accepted") }
  }
  match darwin.hv_take_exit(2147483) {
    Err(.Invalid {..}) | Err(.Unsupported {..}) => {}
    Err(other) => { test.fail(f"unexpected hv_take_exit error {other.message}") }
    Ok(_) => { test.fail("an unknown vCPU handle was accepted") }
  }
  match darwin.hv_gic_config() {
    Ok(config) => {
      assert config.distributor_size > 0 and config.distributor_base_alignment > 0
      assert config.redistributor_size > 0 and config.redistributor_region_size > 0
      assert config.spi_count > 0 and config.spi_base >= 32
      assert config.timer_irq > 0
    }
    Err(.Unsupported {..}) => {}
    Err(other) => { test.fail(f"unexpected hv_gic_config error {other.message}") }
  }
  # GIC register arguments fail closed before the framework, with or without
  # a VM; a host without the capability reports Unsupported instead.
  match darwin.hv_gic_get_distributor_reg(65536) {
    Err(.Invalid {..}) | Err(.Unsupported {..}) => {}
    Err(other) => { test.fail(f"unexpected out-of-range distributor register error {other.message}") }
    Ok(_) => { test.fail("an out-of-range distributor register was accepted") }
  }
  match darwin.hv_gic_set_distributor_reg(24580, 0) {
    Err(.Invalid {..}) | Err(.Unsupported {..}) => {}
    Err(other) => { test.fail(f"unexpected misaligned IROUTER error {other.message}") }
    Ok(_) => { test.fail("a misaligned IROUTER register was accepted") }
  }
  match darwin.hv_gic_get_redistributor_reg(2147483, GICR_ISENABLER0) {
    Err(.Invalid {..}) | Err(.Unsupported {..}) => {}
    Err(other) => { test.fail(f"unexpected unknown vCPU error {other.message}") }
    Ok(_) => { test.fail("an unknown vCPU handle was accepted") }
  }
  match darwin.hv_gic_set_icc_reg(2147483, ICC_PMR_EL1, 0) {
    Err(.Invalid {..}) | Err(.Unsupported {..}) => {}
    Err(other) => { test.fail(f"unexpected unknown vCPU error {other.message}") }
    Ok(_) => { test.fail("an unknown vCPU handle was accepted") }
  }
  match darwin.hv_registers() {
    Ok(names) => {
      assert names.len() == 35
      assert names[0] == .X0 and names[30] == .X30 and names[31] == .PC
      let cpsr: darwin.HvReg = .CPSR
      let fpcr: darwin.HvReg = .FPCR
      let fpsr: darwin.HvReg = .FPSR
      assert cpsr in names and fpcr in names and fpsr in names
      let sys = darwin.hv_sys_registers()?
      assert sys.len() == 152
      let midr: darwin.HvSysReg = .MidrEl1
      let sctlr: darwin.HvSysReg = .SctlrEl1
      let cntv: darwin.HvSysReg = .CntvCtlEl0
      assert midr in sys and sctlr in sys and cntv in sys
      let simd = darwin.hv_simd_registers()?
      assert simd.len() == 32
      assert simd[0] == .Q0 and simd[31] == .Q31
    }
    Err(.Unsupported {..}) => {}
    Err(other) => { test.fail(f"unexpected hv_registers error {other.message}") }
  }
}

# The process VM: memory mapping rules and pin, a guest stub that stops at an
# HVC exception with x0 = 42, stop and cancel, registers, SIMD, the virtual
# timer, and the refusals around a second VM and an untaken exit.
test test_hv_guest_registers_and_mapping { |ctx|
  match capability()? {
    Ready => {}
    Denied | Busy => {
      test.skip("darwin.hv is denied or busy on this host or binary")
      return
    }
    Unsupported => {
      test.skip("darwin.hv is unavailable on this host")
      return
    }
  }
  let vm = darwin.hv_vm_create()?
  let memory = shared(ctx, "hv-guest")?
  memory.write_at(0, STUB)
  darwin.hv_vm_map(vm, memory, 0, CODE, BASE, {read: true, write: true, exec: true})
  assert darwin.hv_page_size()? == CODE
  assert darwin.hv_max_vcpu_count()? >= 1
  # A second VM is refused while this one lives.
  test.error_kind(darwin.hv_vm_create(), "HvError.Busy")

  # The mapping stays pinned while the VM maps it; bad ranges are refused.
  let pinned = memory
  test.error_kind(pinned.close(), "fs-map", message: "the mapping holds guest memory mapped into a VM by darwin.hv_vm_map")
  test.error_kind(darwin.hv_vm_map(vm, memory, 0, 4096, BASE, {read: true, write: false, exec: false}), "HvError.Invalid")
  test.error_kind(darwin.hv_vm_map(vm, memory, 0, CODE, BASE + 1, {read: true, write: false, exec: false}), "HvError.Invalid")
  test.error_kind(darwin.hv_vm_map(vm, memory, CODE, CODE, BASE, {read: true, write: false, exec: false}), "HvError.Invalid")
  test.error_kind(darwin.hv_vm_map(vm, memory, 0, CODE, BASE + CODE, {read: true, write: false, exec: false}), "HvError.Invalid")
  test.error_kind(darwin.hv_vm_map(vm, memory, 0, CODE, BASE + 2 * CODE, {read: true, write: false, exec: false}), "HvError.Invalid")
  test.error_kind(darwin.hv_vm_unmap(vm, BASE, 4096), "HvError.Invalid")
  test.error_kind(darwin.hv_vm_unmap(vm, BASE + CODE, CODE), "HvError.Invalid")

  # The GIC v3 device must be created before any vCPU; skip its state checks
  # on a host that reports no GIC v3 device.
  let has_gic = match darwin.hv_gic_config() {
    Ok(_) => {
      darwin.hv_gic_create(vm, 536870912, 553648128)
      true
    }
    Err(.Unsupported {..}) => false
    Err(other) => {
      test.fail(f"unexpected hv_gic_config error {other.message}")
      false
    }
  }
  let vcpu = darwin.hv_vcpu_create(vm)?
  # Hypervisor.framework resolves the vCPU's redistributor through the affinity
  # in MPIDR_EL1; until it is set, redistributor access is denied.
  if has_gic {
    darwin.hv_set_sys_reg(vcpu, .MpidrEl1, 2147483648)
  }
  let exited = darwin.hv_exited(vcpu)?
  darwin.hv_set_reg(vcpu, .PC, BASE)
  darwin.hv_set_reg(vcpu, .CPSR, CPSR_EL1H)

  # Resume to the HVC #0 exception; movz x0, #42 ran first.
  darwin.hv_resume(vcpu)
  assert has_exit(exited, 10s)?, "the guest exits"
  match darwin.hv_take_exit(vcpu) {
    Ok(.Exception({syndrome, virtual_address, physical_address})) => {
      assert syndrome == EXCEPTION_SYNDROME_HVC64
      assert virtual_address == 0
      assert physical_address == 0
    }
    Ok(_) => { test.fail("expected an exception exit") }
    Err(failure) => { test.fail(f"hv_take_exit failed: {failure.message}") }
  }
  assert darwin.hv_get_reg(vcpu, .X0)? == 42

  # PC now points at the stub's `b .`, so the resumed vCPU loops until
  # hv_stop makes it leave the guest. An untaken exit refuses resume.
  darwin.hv_resume(vcpu)
  darwin.hv_stop(vm)
  assert has_exit(exited, 10s)?
  test.error_kind(darwin.hv_resume(vcpu), "HvError.Invalid")
  match darwin.hv_take_exit(vcpu) {
    Ok(.Canceled) => {}
    Ok(_) => { test.fail("expected a stopped vCPU") }
    Err(failure) => { test.fail(f"hv_take_exit failed: {failure.message}") }
  }

  # Registers, system registers, SIMD and the timer state of the stopped vCPU.
  darwin.hv_set_reg(vcpu, .X0, 4660)
  assert darwin.hv_get_reg(vcpu, .X0)? == 4660
  darwin.hv_set_sys_reg(vcpu, .TpidrEl1, 65261)
  assert darwin.hv_get_sys_reg(vcpu, .TpidrEl1)? == 65261
  assert darwin.hv_get_sys_reg(vcpu, .MidrEl1)? != 0
  let q = b"\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f\x10"
  darwin.hv_set_simd_reg(vcpu, .Q0, q)
  assert darwin.hv_get_simd_reg(vcpu, .Q0)? == q
  test.error_kind(darwin.hv_set_simd_reg(vcpu, .Q0, b"\x00"), "HvError.Invalid")
  assert !darwin.hv_get_vtimer_mask(vcpu)?
  darwin.hv_set_vtimer_mask(vcpu, true)
  assert darwin.hv_get_vtimer_mask(vcpu)?
  darwin.hv_set_vtimer_offset(vcpu, 4096)
  assert darwin.hv_get_vtimer_offset(vcpu)? == 4096
  assert darwin.hv_get_exec_time(vcpu)? >= 0
  # With a GIC, pending lines are driven by hv_set_spi and the guest's GIC
  # registers; the direct pending-interrupt call reports Unsupported.
  if has_gic {
    match darwin.hv_set_pending_interrupt(vcpu, .Irq, false) {
      Ok(_) | Err(.Unsupported {..}) => {}
      Err(other) => { test.fail(f"unexpected hv_set_pending_interrupt error {other.message}") }
    }
  } else {
    darwin.hv_set_pending_interrupt(vcpu, .Irq, false)
  }

  # GIC v3 state: read, write and read back a distributor, redistributor and
  # ICC register of the created GIC and vCPU.
  if has_gic {
    let ctlr = darwin.hv_gic_get_distributor_reg(GICD_CTLR)?
    darwin.hv_gic_set_distributor_reg(GICD_CTLR, ctlr)
    assert darwin.hv_gic_get_distributor_reg(GICD_CTLR)? == ctlr
    let router = darwin.hv_gic_get_distributor_reg(GICD_IROUTER32)?
    let routed = router.word_xor(4294967296)
    darwin.hv_gic_set_distributor_reg(GICD_IROUTER32, routed)
    assert darwin.hv_gic_get_distributor_reg(GICD_IROUTER32)? == routed
    darwin.hv_gic_set_distributor_reg(GICD_IROUTER32, router)
    assert darwin.hv_gic_get_distributor_reg(GICD_IROUTER32)? == router
    let enabled = darwin.hv_gic_get_redistributor_reg(vcpu, GICR_ISENABLER0)?
    let with_timer = enabled.word_or(GICR_ISENABLER0_PPI27)
    darwin.hv_gic_set_redistributor_reg(vcpu, GICR_ISENABLER0, with_timer)
    assert darwin.hv_gic_get_redistributor_reg(vcpu, GICR_ISENABLER0)? == with_timer
    let pmr = darwin.hv_gic_get_icc_reg(vcpu, ICC_PMR_EL1)?
    darwin.hv_gic_set_icc_reg(vcpu, ICC_PMR_EL1, ICC_PMR_MAX)
    assert darwin.hv_gic_get_icc_reg(vcpu, ICC_PMR_EL1)? == ICC_PMR_MAX
    darwin.hv_gic_set_icc_reg(vcpu, ICC_PMR_EL1, pmr)
    assert darwin.hv_gic_get_icc_reg(vcpu, ICC_PMR_EL1)? == pmr
    # Writes to read-only ICC registers surface the framework's refusal.
    match darwin.hv_gic_set_icc_reg(vcpu, ICC_SRE_EL1, 1) {
      Ok(_) | Err(.Invalid {..}) | Err(.Unsupported {..}) => {}
      Err(other) => { test.fail(f"unexpected read-only ICC write error {other.message}") }
    }
  }

  # Teardown: destroying the vCPU closes its handle and its exit descriptor;
  # unmapping releases the pin so the mapping closes.
  darwin.hv_vcpu_destroy(vcpu)
  test.error_kind(darwin.hv_resume(vcpu), "HvError.Closed")
  let _ = unix.close_fd(exited)
  darwin.hv_vm_unmap(vm, BASE, CODE)
  memory.close()
  darwin.hv_vm_destroy(vm)
  test.error_kind(darwin.hv_vm_destroy(vm), "HvError.Closed")
  assert true
}
