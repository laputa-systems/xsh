# A guest that this process runs itself: 16-bit code in four pages of shared
# memory. Without /dev/kvm the tests skip.

type Registers = {rax: Int, rip: Int}
type Guest = {kvm: Int, vm: Int, vcpu: Int, memory: SharedMap, page: SharedMap, exited: Int}

const CODE = 4096
const DATA = 8192
const MEMORY = 16384

const EXIT_IO = 2
const EXIT_HLT = 5
const EXIT_MMIO = 6

# mov al, 'A'; mov dx, 0x3f8; out dx, al; in al, dx; mov [DATA], al; hlt; jmp $
const PROGRAM = b"\xb0\x41\xba\xf8\x03\xee\xec\xa2\x00\x20\xf4\xeb\xfe"
const AFTER_IN = 4103
const AT_LOOP = 4107

proc kvm_available() [process, env, fs, error] -> Result[Bool] {
  let host = system.uname()?
  guard host.sysname == "Linux" and host.machine == "x86_64" else {
    test.skip("the guest is x86-64 code and needs Linux KVM")
    return false
  }
  if let Err(_) = unix.open_fd(p"/dev/kvm", write: true) {
    test.skip("/dev/kvm cannot be opened")
    return false
  }
  true
}

proc integer(fd: Int, number: Int, value: Bytes) [process, net, error] -> Result[Int] {
  bytes.unpack_le(linux.ioctl(fd, number, value, 4)?, 4)?
}

proc shared(ctx: TestContext, name: Str, length: Int) [fs, error] -> Result[SharedMap] {
  let file = fs.open_file(fp"{test.temp_dir(ctx, name:)?}/memory", create: true)?
  file.resize(length)
  let mapped = fs.map_shared(file, length)?
  file.close()
  Ok(mapped)
}

proc start(ctx: TestContext, name: Str, program: Bytes, log_dirty = false) -> Result[Guest] {
  let c = linux.net_constants()
  let kvm = unix.open_fd(p"/dev/kvm", write: true)?
  let vm = integer(kvm, c.KVM_CREATE_VM, bytes.zero(4)?)?
  let memory = shared(ctx, name, MEMORY)?
  memory.write_at(CODE, program)
  linux.kvm_set_memory(vm, 0, 0, memory, 0, MEMORY, log_dirty:)
  let vcpu = integer(vm, c.KVM_CREATE_VCPU, bytes.zero(4)?)?
  let sregs = linux.ioctl(vcpu, c.KVM_GET_SREGS, b"", 312)?
  # cs.base and cs.selector
  let _ = linux.ioctl(vcpu, c.KVM_SET_SREGS, bytes.concat([bytes.zero(8)?, sregs[8..12], bytes.zero(2)?, sregs[14..]]), 0)?
  let _ = linux.ioctl(vcpu, c.KVM_SET_REGS, bytes.concat([bytes.zero(128)?, bytes.pack_le(CODE, 8)?, bytes.pack_le(2, 8)?]), 0)?
  let page = linux.kvm_map_vcpu(kvm, vcpu)?
  Ok({kvm, vm, vcpu, memory, page, exited: linux.kvm_exit_fd(page)?})
}

proc finish(guest: Guest) {
  guest.page.close()
  for fd in [guest.exited, guest.vcpu, guest.vm, guest.kvm] {
    unix.close_fd(fd)
  }
}

proc has_exit(guest: Guest, timeout: Duration) -> Result[Bool] {
  Ok(!unix.poll_fds([{fd: guest.exited, events: ["readable"]}], timeout:)?.is_empty())
}

# Runs the vCPU to its next exit and returns the reason.
proc next_exit(guest: Guest) -> Result[Int] {
  linux.kvm_run(guest.page)
  assert has_exit(guest, 10s)?, "the guest exits"
  assert linux.kvm_take_exit(guest.page)?
  guest.page.load_u32(8, .Acquire)?
}

proc registers(guest: Guest) -> Result[Registers] {
  let regs = linux.ioctl(guest.vcpu, linux.net_constants().KVM_GET_REGS, b"", 144)?
  Ok({rax: bytes.unpack_le(regs, 8)?, rip: bytes.unpack_le(regs, 8, offset: 128)?})
}

test test_a_guest_does_port_io_and_is_stopped_inside_a_loop { |ctx|
  guard kvm_available() else { return }
  let guest = start(ctx, "kvm-io", PROGRAM, log_dirty: true)?
  defer finish(guest)
  assert guest.page.length()? >= 4096
  assert linux.kvm_take_exit(guest.page)? == false

  assert next_exit(guest)? == EXIT_IO
  # direction, size, port, count, offset of the data
  assert guest.page.read_at(32, 8)? == b"\x01\x01\xf8\x03\x01\x00\x00\x00"
  let data = bytes.unpack_le(guest.page.read_at(40, 8)?, 8)?
  assert guest.page.read_at(data, 1)? == b"A"

  assert next_exit(guest)? == EXIT_IO
  assert guest.page.read_at(32, 4)? == b"\x00\x01\xf8\x03"
  guest.page.write_at(data, b"Z")
  # The reply reaches the guest's registers without running its next instruction.
  assert linux.kvm_stop(guest.page)? == false
  let received = registers(guest)?
  assert received == {rax: 90, rip: AFTER_IN}
  assert guest.memory.read_at(DATA, 1)? == b"\x00"

  assert next_exit(guest)? == EXIT_HLT
  assert guest.memory.read_at(DATA, 1)? == b"Z"
  # KVM may also report the code page, which it maps writable to run it.
  assert linux.kvm_dirty_log(guest.vm, 0, MEMORY / 4096)? in [b"\x04", b"\x06"]
  assert linux.kvm_dirty_log(guest.vm, 0, MEMORY / 4096)? == b"\x00"

  linux.kvm_run(guest.page)
  linux.kvm_run(guest.page)
  assert has_exit(guest, 50ms)? == false
  test.error_kind(linux.ioctl(guest.vcpu, linux.net_constants().KVM_GET_REGS, b"", 144), "invalid-argument")
  assert linux.kvm_take_exit(guest.page)? == false
  assert linux.kvm_stop(guest.page)? == false
  assert registers(guest)?.rip == AT_LOOP
  assert linux.kvm_stop(guest.page)? == false
}

test test_an_exit_that_is_not_taken_survives_a_stop_and_a_run { |ctx|
  guard kvm_available() else { return }
  let guest = start(ctx, "kvm-exit", PROGRAM)?
  defer finish(guest)
  linux.kvm_run(guest.page)
  assert has_exit(guest, 10s)?
  assert linux.kvm_stop(guest.page)?
  linux.kvm_run(guest.page)
  assert has_exit(guest, 0ms)?
  assert linux.kvm_take_exit(guest.page)?
  assert guest.page.load_u32(8, .Acquire)? == EXIT_IO
  assert linux.kvm_take_exit(guest.page)? == false
  assert has_exit(guest, 0ms)? == false
}

test test_a_reply_survives_a_run_that_is_stopped_at_once { |ctx|
  guard kvm_available() else { return }
  let guest = start(ctx, "kvm-reply", PROGRAM)?
  defer finish(guest)
  assert next_exit(guest)? == EXIT_IO
  assert next_exit(guest)? == EXIT_IO
  let data = bytes.unpack_le(guest.page.read_at(40, 8)?, 8)?
  guest.page.write_at(data, b"Z")
  linux.kvm_run(guest.page)
  let _ = linux.kvm_stop(guest.page)?
  # The thread may have entered the guest before the stop, so only the reply is certain.
  assert registers(guest)?.rax == 90
}

test test_a_vcpu_does_not_depend_on_its_descriptor_number { |ctx|
  guard kvm_available() else { return }
  let guest = start(ctx, "kvm-number", PROGRAM)?
  assert next_exit(guest)? == EXIT_IO
  let file = fp"{test.temp_dir(ctx, name: "kvm-number-file")?}/data"
  file.write("unchanged")
  let alias = unix.duplicate_fd(guest.vcpu)?
  let opened = unix.open_fd(file, write: true)?
  unix.dup_fd(opened, guest.vcpu)
  assert linux.kvm_stop(guest.page)? == false
  assert next_exit(guest)? == EXIT_IO
  assert next_exit(guest)? == EXIT_HLT
  assert file.read_text()? == "unchanged"

  test.error_kind(linux.kvm_map_vcpu(guest.kvm, alias), "linux-kvm")
  linux.kvm_run(guest.page)
  test.error_kind(linux.ioctl(alias, linux.net_constants().KVM_GET_REGS, b"", 144), "invalid-argument")
  # Closing the page of a running vCPU stops it, after which it can be mapped again.
  guest.page.close()
  assert registers({...guest, vcpu: alias})?.rip == AT_LOOP
  let again = linux.kvm_map_vcpu(guest.kvm, alias)?
  again.close()
  for fd in [alias, opened, guest.exited, guest.vcpu, guest.vm, guest.kvm] {
    unix.close_fd(fd)
  }
}

test test_no_request_waits_for_a_running_vcpu { |ctx|
  guard kvm_available() else { return }
  let guest = start(ctx, "kvm-busy", b"\xeb\xfe")?
  defer finish(guest)
  linux.kvm_run(guest.page)
  let c = linux.net_constants()
  test.error_kind(linux.ioctl(guest.vcpu, c.KVM_CHECK_EXTENSION, bytes.zero(4)?, 4), "invalid-argument")
  test.error_kind(linux.kvm_dirty_log(guest.vcpu, 0, 1), "linux-kvm")
  test.error_kind(linux.kvm_set_memory(guest.vcpu, 1, 65536, guest.memory, 0, 4096), "linux-kvm")
  test.error_kind(linux.kvm_map_vcpu(guest.vcpu, guest.vcpu), "linux-kvm")
  assert linux.kvm_stop(guest.page)? == false
}

test test_a_script_cannot_make_the_runtime_wait_for_an_exit { |ctx|
  guard kvm_available() else { return }
  let guest = start(ctx, "kvm-blocking", PROGRAM)?
  defer finish(guest)
  unix.set_fd_flags(guest.exited, [])
  linux.kvm_run(guest.page)
  assert has_exit(guest, 10s)?
  assert unix.read_fd(guest.exited, 8)?.len() == 1
  assert linux.kvm_take_exit(guest.page)?
}

test test_a_new_mapping_finishes_the_exit_of_the_old_one { |ctx|
  guard kvm_available() else { return }
  let guest = start(ctx, "kvm-again", PROGRAM)?
  assert next_exit(guest)? == EXIT_IO
  assert next_exit(guest)? == EXIT_IO
  let data = bytes.unpack_le(guest.page.read_at(40, 8)?, 8)?
  guest.page.write_at(data, b"Z")
  guest.page.close()
  let again = {...guest, page: linux.kvm_map_vcpu(guest.kvm, guest.vcpu)?}
  defer finish(again)
  assert linux.kvm_stop(again.page)? == false
  assert registers(again)? == {rax: 90, rip: AFTER_IN}
}

test test_a_script_cannot_keep_the_vcpu_from_running { |ctx|
  guard kvm_available() else { return }
  let guest = start(ctx, "kvm-immediate", PROGRAM)?
  defer finish(guest)
  guest.page.write_at(1, b"\x01")
  assert next_exit(guest)? == EXIT_IO
}

test test_a_refused_register_fails_the_whole_request { |ctx|
  guard kvm_available() else { return }
  let guest = start(ctx, "kvm-msrs", PROGRAM)?
  defer finish(guest)
  let c = linux.net_constants()
  let time_stamp = bytes.concat([bytes.pack_le(16, 4)?, bytes.zero(12)?])
  let absent = bytes.concat([b"\xef\xbe\xad\xde", bytes.zero(12)?])
  let one = bytes.concat([b"\x01\x00\x00\x00", bytes.zero(4)?, time_stamp])
  let two = bytes.concat([b"\x02\x00\x00\x00", bytes.zero(4)?, time_stamp, absent])
  let _ = linux.ioctl(guest.vcpu, c.KVM_SET_MSRS, one, 0)?
  assert linux.ioctl(guest.vcpu, c.KVM_GET_MSRS, one, 24)?[8..12] == b"\x10\x00\x00\x00"
  test.error_kind(linux.ioctl(guest.vcpu, c.KVM_SET_MSRS, two, 0), "invalid-argument")
  test.error_kind(linux.ioctl(guest.vcpu, c.KVM_GET_MSRS, two, 40), "invalid-argument")
}

test test_memory_slots_check_their_range_and_keep_their_pages { |ctx|
  guard kvm_available() else { return }
  # mov al, [DATA]; mov [DATA], al; hlt
  let guest = start(ctx, "kvm-slots", b"\xa0\x00\x20\xa2\x00\x20\xf4")?
  defer finish(guest)
  test.error_kind(linux.kvm_set_memory(guest.vm, 1, 65536, guest.memory, 8192, MEMORY), "fs-map")
  test.error_kind(linux.kvm_set_memory(guest.vm, 1, 65536, guest.memory, 0, 100), "linux-kvm")
  test.error_kind(linux.kvm_set_memory(guest.vm, 1, 0, guest.memory, 0, 4096), "linux-kvm")
  test.error_kind(linux.kvm_dirty_log(guest.vm, 0, MEMORY / 4096), "linux-kvm")
  test.error_kind(linux.kvm_dirty_log(guest.vm, 0, 1073741824), "linux-kvm")

  test.error_kind(linux.kvm_set_memory(guest.vm, 1, 65536, guest.page, 0, 4096), "fs-map")

  linux.kvm_set_memory(guest.vm, 0, 0, guest.memory, 0, 0)
  linux.kvm_set_memory(guest.vm, 0, 0, guest.memory, 0, DATA)
  linux.kvm_set_memory(guest.vm, 1, DATA, guest.memory, DATA, 4096, read_only: true)
  guest.memory.write_at(DATA, b"R")
  let pinned = "the mapping holds guest memory registered by a KVM slot"
  test.error_kind(guest.memory.close(), "fs-map", message: pinned)
  assert next_exit(guest)? == EXIT_MMIO
  # physical address, data, length, is_write
  assert guest.page.read_at(32, 21)? == bytes.concat([bytes.pack_le(DATA, 8)?, b"R", bytes.zero(7)?, b"\x01\x00\x00\x00\x01"])
  assert next_exit(guest)? == EXIT_HLT
  linux.kvm_set_memory(guest.vm, 0, 0, guest.memory, 0, 0)
  linux.kvm_set_memory(guest.vm, 1, 0, guest.memory, 0, 0)
  guest.memory.close()
}

test test_deleting_a_slot_releases_its_mapping_for_close { |ctx|
  guard kvm_available() else { return }
  let guest = start(ctx, "kvm-delete-slot", PROGRAM)?
  defer finish(guest)
  test.error_kind(guest.memory.close(), "fs-map", message: "the mapping holds guest memory registered by a KVM slot")
  linux.kvm_set_memory(guest.vm, 0, 0, guest.memory, 0, 0)
  guest.memory.close()
}

test test_closing_the_vm_releases_its_mappings_for_close { |ctx|
  guard kvm_available() else { return }
  let guest = start(ctx, "kvm-close-vm", PROGRAM)?
  test.error_kind(guest.memory.close(), "fs-map", message: "the mapping holds guest memory registered by a KVM slot")
  guest.page.close()
  unix.close_fd(guest.exited)
  unix.close_fd(guest.vcpu)
  test.error_kind(guest.memory.close(), "fs-map", message: "the mapping holds guest memory registered by a KVM slot")
  unix.close_fd(guest.vm)
  guest.memory.close()
  unix.close_fd(guest.kvm)
}

test test_a_failed_start_after_the_first_slot_can_start_again { |ctx|
  guard kvm_available() else { return }
  let failed = start(ctx, "kvm-failed", PROGRAM)?
  # A build failure after the first slot registration tears the VM down as
  # kvm.destroy does, closing the VM descriptor and then releasing the RAM map.
  failed.page.close()
  for fd in [failed.exited, failed.vcpu, failed.vm] {
    unix.close_fd(fd)
  }
  failed.memory.close()
  unix.close_fd(failed.kvm)

  # The same process starts another VM; the earlier mapping does not pin it.
  let guest = start(ctx, "kvm-restart", PROGRAM)?
  defer finish(guest)
  assert next_exit(guest)? == EXIT_IO
  assert next_exit(guest)? == EXIT_IO
  assert next_exit(guest)? == EXIT_HLT
}

test test_replacing_a_slot_moves_the_pin_to_the_new_mapping { |ctx|
  guard kvm_available() else { return }
  let c = linux.net_constants()
  let kvm = unix.open_fd(p"/dev/kvm", write: true)?
  let vm = integer(kvm, c.KVM_CREATE_VM, bytes.zero(4)?)?
  let first = shared(ctx, "kvm-replace-first", MEMORY)?
  let rejected = shared(ctx, "kvm-replace-rejected", MEMORY)?
  let pinned = "the mapping holds guest memory registered by a KVM slot"
  linux.kvm_set_memory(vm, 0, 0, first, 0, MEMORY)
  let held_first = first
  test.error_kind(held_first.close(), "fs-map", message: pinned)
  # KVM rejects changing the host address of a live slot. Delete it before reusing its number.
  test.error_kind(linux.kvm_set_memory(vm, 0, 0, rejected, 0, MEMORY), "linux-kvm")
  rejected.close()
  test.error_kind(held_first.close(), "fs-map", message: pinned)
  let second = shared(ctx, "kvm-replace-second", MEMORY)?
  linux.kvm_set_memory(vm, 0, 0, first, 0, 0)
  linux.kvm_set_memory(vm, 0, 0, second, 0, MEMORY)
  first.close()
  let held_second = second
  test.error_kind(held_second.close(), "fs-map", message: pinned)
  unix.close_fd(vm)
  second.close()
  unix.close_fd(kvm)
}

test test_only_the_run_page_of_a_vcpu_is_run { |ctx|
  guard kvm_available() else { return }
  let guest = start(ctx, "kvm-kinds", PROGRAM)?
  defer finish(guest)
  for fd in [guest.vm, guest.kvm] {
    test.error_kind(linux.kvm_map_vcpu(guest.kvm, fd), "linux-kvm")
  }
  test.error_kind(linux.kvm_map_vcpu(guest.kvm, guest.vcpu), "linux-kvm")
  test.error_kind(linux.kvm_run(guest.memory), "fs-map")
  test.error_kind(linux.kvm_stop(guest.memory), "fs-map")
}

test test_a_seccomp_filter_refuses_a_call_and_must_be_valid { |ctx|
  let host = system.uname()?
  guard host.sysname == "Linux" and host.machine == "x86_64" else {
    test.skip("the filter names x86-64 call numbers")
    return
  }
  # load the call number; answer mkdir and mkdirat with ENOTSUP; allow the rest
  let script = fp"{test.temp_dir(ctx, name: "seccomp")?}/main.xsh"
  script.write(r"""linux.set_no_new_privs()
exit 4 unless linux.set_seccomp_filter(b"\x06\x00\x00\x00") is Err(_)
let load = b"\x20\x00\x00\x00\x00\x00\x00\x00"
let is_mkdir = b"\x15\x00\x01\x00\x53\x00\x00\x00"
let is_mkdirat = b"\x15\x00\x00\x01\x02\x01\x00\x00"
let refuse = b"\x06\x00\x00\x00\x5f\x00\x05\x00"
let allow = b"\x06\x00\x00\x00\x00\x00\xff\x7f"
linux.set_seccomp_filter(bytes.concat([load, is_mkdir, is_mkdirat, refuse, allow]))
match fp"{args[0]}".mkdir() {
  Ok(_) => exit 5
  Err(failure) => print f"errno {failure.errno ?? 0}"
}
""")
  let xsh = fp"{env.get_or("XSH_TEST_XSH_BIN", ctx.xsh_bin.display())?}"
  let output = run.text $xsh $script -- f"{script}.made"
  assert output == "errno 95\n"
}
