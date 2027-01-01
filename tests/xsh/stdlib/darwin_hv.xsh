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

pure exit_name(value: darwin.HvExit) -> Str {
  match value {
    darwin.HvExit.Canceled => "Canceled"
    darwin.HvExit.VtimerActivated => "VtimerActivated"
    darwin.HvExit.Unknown => "Unknown"
    else => "Exception"
  }
}

## "ok" when this test may create the process VM, otherwise why not:
## "Denied" or "Unsupported" on a host or binary without the capability, and
## "Busy" when another test of this process holds the VM.
proc capability() [process, error] -> Result[Str] {
  match darwin.hv_vm_create() {
    Ok(vm) => {
      darwin.hv_vm_destroy(vm)
      "ok"
    }
    Err(.Denied {message, ..}) => {
      assert "com.apple.security.hypervisor" in message
      "Denied"
    }
    Err(.Unsupported {message, ..}) => {
      assert "Hypervisor.framework" in message
      "Unsupported"
    }
    Err(.Invalid {message, ..}) => {
      assert "already has a VM" in message
      "Busy"
    }
    Err(other) => {
      test.fail(f"unexpected hv_vm_create error {other.message}")
      "Unsupported"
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
  let probe = capability()?
  if probe != "ok" {
    test.skip(f"darwin.hv is {probe} on this host or binary")
    return
  }
  let vm = darwin.hv_vm_create()?
  let memory = shared(ctx, "hv-guest")?
  memory.write_at(0, STUB)
  darwin.hv_vm_map(vm, memory, 0, CODE, BASE, {read: true, write: true, exec: true})
  assert darwin.hv_page_size()? == CODE
  assert darwin.hv_max_vcpu_count()? >= 1
  # A second VM is refused while this one lives.
  test.error_kind(darwin.hv_vm_create(), "HvError.Invalid")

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

  let vcpu = darwin.hv_vcpu_create(vm)?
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
    Ok(other) => { test.fail(f"expected an exception exit, got {exit_name(other)}") }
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
    Ok(other) => { test.fail(f"expected a stopped vCPU, got {exit_name(other)}") }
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
  darwin.hv_set_pending_interrupt(vcpu, .Irq, false)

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
