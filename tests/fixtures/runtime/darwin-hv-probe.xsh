# Boots xvmm's AArch64 probe image on Apple Silicon through the darwin.hv_*
# operations, emulating Firecracker's arm64 ns16550a serial port, and writes
# what the guest printed to OUTPUT. args: IMAGE OUTPUT. IMAGE is the flat
# probe-arm64.S image (loaded at 0x80200000) padded to 245760 bytes.
#
# The script shows the VMM loop the module serves: resume, wait for hv_exited,
# take the exception, decode the stage-2 data abort into a serial register
# access, advance the guest PC and resume. A PSCI SYSTEM_OFF HVC ends the
# guest. Without Apple Silicon, or without the hypervisor entitlement, the
# script prints the refusal and exits 77.

let image = fp"{args[0]}"
let output = fp"{args[1]}"

const BASE = 2149580800
const MAPPED = 245760
const COUNT_AT = 32784
const SERIAL_AT = 32792
const RECORD_AT = 32800
const BLOB_AT = 98336
const RECORD = 32

# Firecracker's arm64 board: ns16550a at 0x40002000, bit 32 of the script's
# serial word clear.
const SERIAL = 1073750016
const SERIAL_LSR = 1073750021
const EC_HVC64 = 22
const EC_DATA_ABORT_LOWER = 36
const PSCI_SYSTEM_OFF = 2214592520
const PSCI_VERSION = 2214592514
const PSCI_VERSION_1_1 = 65537
const XZR = 31

proc write_op(memory: SharedMap, index: Int, code: Int, tag: Int, a: Int, b: Int) [fs, error] {
  let at = RECORD_AT + index * RECORD
  memory.write_at(at, bytes.pack_le(code, 2)?)
  memory.write_at(at + 4, bytes.pack_le(tag, 4)?)
  memory.write_at(at + 8, bytes.pack_le(a, 8)?)
  memory.write_at(at + 16, bytes.pack_le(b, 8)?)
}

# The stage-2 data abort of one MMIO access, decoded from its ISS.
type Mmio = {address: Int, write: Bool, width: Int, register: Int}

proc decode_mmio(syndrome: Int, address: Int) [error] -> Result[Mmio, Error] {
  let isv = syndrome.word_shr(24).word_and(1)
  guard isv == 1 else { fail f"the data abort does not carry an instruction syndrome: {syndrome}" }
  let width = syndrome.word_shr(22).word_and(3)
  let srt = syndrome.word_shr(16).word_and(31)
  let write = syndrome.word_shr(6).word_and(1) == 1
  Ok(Mmio(address:, write:, width:, register: srt))
}

proc boot(vcpu: Int, exited: Int) [process, net, fs, error] -> Result[Bytes, Error] {
  let registers = darwin.hv_registers()?
  var printed = b""
  darwin.hv_resume(vcpu)
  loop {
    guard !unix.poll_fds([{fd: exited, events: ["readable"]}], timeout: 10s)?.is_empty() else {
      fail "the guest did not exit within 10s"
    }
    let exit = darwin.hv_take_exit(vcpu)
    let fault = match exit {
      Ok(.Exception(found)) => found
      Ok(.Canceled) => {
        fail "the guest was stopped unexpectedly"
      }
      Ok(.VtimerActivated) => {
        fail "the virtual timer fired"
      }
      Ok(.Unknown) => {
        fail "the guest reported an unknown exit"
      }
      Ok(_) => {
        fail "the guest reported an exit this monitor does not serve"
      }
      Err(other) => {
        fail f"hv_take_exit failed: {other.message}"
      }
    }
    let ec = fault.syndrome.word_shr(26)
    if ec == EC_HVC64 {
      let call = darwin.hv_get_reg(vcpu, .X0)?
      break when call == PSCI_SYSTEM_OFF
      if call == PSCI_VERSION {
        # PSCI 1.1 over hvc, as Linux KVM and firecracker-macos report.
        darwin.hv_set_reg(vcpu, .X0, PSCI_VERSION_1_1)
      } else {
        fail f"unexpected HVC call {call}"
      }
    }
    guard ec == EC_DATA_ABORT_LOWER else { fail f"unexpected exception syndrome {fault.syndrome}" }
    let access = decode_mmio(fault.syndrome, fault.physical_address)?
    guard access.address >= SERIAL and access.address < SERIAL + 8 else {
      fail f"guest accessed unmapped address {access.address} at {fault.virtual_address}"
    }
    if access.write {
      guard access.address == SERIAL else { fail f"unexpected serial write at {access.address}" }
      let value = if access.register == XZR { 0 } else { darwin.hv_get_reg(vcpu, registers[access.register])? }
      printed = bytes.concat([printed, bytes.pack_le(value, 1.word_shl(access.width))?])
    } else {
      guard access.address == SERIAL_LSR else { fail f"unexpected serial read at {access.address}" }
      # THRE | TEMT: the transmitter is always empty and ready for a byte.
      if access.register != XZR {
        darwin.hv_set_reg(vcpu, registers[access.register], 96)
      }
    }
    darwin.hv_set_reg(vcpu, .PC, darwin.hv_get_reg(vcpu, .PC)? + 4)
    darwin.hv_resume(vcpu)
  }
  Ok(printed)
}

proc main() [process, net, fs, error] {
  let vm = match darwin.hv_vm_create() {
    Ok(vm) => vm
    Err(.Denied {..}) => {
      print "darwin-hv: denied"
      exit 77
    }
    Err(.Unsupported {..}) => {
      print "darwin-hv: unsupported"
      exit 77
    }
    Err(other) => { return Err(other) }
  }
  # Tear the VM down on any early return too; a second destroy is ignored.
  defer { let _ = darwin.hv_vm_destroy(vm) }
  let file = fs.open_file(image)?
  let memory = fs.map_shared(file, MAPPED)?
  file.close()
  # Two operations: PRINT "ready", then SLEEP 1 ms; the guest then prints
  # "end" and asks PSCI to power off. The script's serial word selects the
  # ns16550a at 0x40002000.
  memory.write_at(COUNT_AT, bytes.pack_le(2, 8)?)
  memory.write_at(SERIAL_AT, bytes.pack_le(SERIAL, 8)?)
  write_op(memory, 0, 1, 1, 0, 5)
  write_op(memory, 1, 16, 2, 1, 0)
  memory.write_at(BLOB_AT, bytes.from_text("ready"))
  darwin.hv_vm_map(vm, memory, 0, MAPPED, BASE, {read: true, write: true, exec: true})
  let vcpu = darwin.hv_vcpu_create(vm)?
  let exited = darwin.hv_exited(vcpu)?
  darwin.hv_set_reg(vcpu, .PC, BASE)
  darwin.hv_set_reg(vcpu, .CPSR, 965)
  let printed = boot(vcpu, exited)?
  let _ = unix.close_fd(exited)
  darwin.hv_vcpu_destroy(vcpu)
  darwin.hv_vm_destroy(vm)
  memory.close()
  guard b"probe" in printed else { fail "the guest did not start" }
  guard b"ready" in printed else { fail "the guest did not print ready" }
  guard b"end" in printed else { fail "the guest did not finish" }
  output.write(printed)
  Ok(())
}

main()
