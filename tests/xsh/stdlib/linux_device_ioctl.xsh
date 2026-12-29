# The sound and seat-device requests of the guarded ioctl. /dev/null answers
# every admitted request with ENOTTY, so these tests touch no device: a refusal
# is the guard's, and ENOTTY means the request reached the kernel.

pure errno_of(result: Result[Any, Error]) -> Int {
  if let Err(failure) = result {
    return failure.errno ?? -1
  } else {
    return 0
  }
}

type Request = {name: Str, number: Int, size: Int}

# Numbers and sizes printed by a C program built against the kernel headers for
# x86_64 and aarch64, which agree on all of them.
pure structures(c: LinuxNetConstants) -> List[Request] {
  [
    {name: "CARD_INFO", number: c.SNDRV_CTL_IOCTL_CARD_INFO, size: 376},
    {name: "ELEM_INFO", number: c.SNDRV_CTL_IOCTL_ELEM_INFO, size: 272},
    {name: "ELEM_READ", number: c.SNDRV_CTL_IOCTL_ELEM_READ, size: 1224},
    {name: "ELEM_WRITE", number: c.SNDRV_CTL_IOCTL_ELEM_WRITE, size: 1224},
    {name: "ELEM_REMOVE", number: c.SNDRV_CTL_IOCTL_ELEM_REMOVE, size: 64},
    {name: "SUBSCRIBE_EVENTS", number: c.SNDRV_CTL_IOCTL_SUBSCRIBE_EVENTS, size: 4},
    {name: "PCM_PREFER_SUBDEVICE", number: c.SNDRV_CTL_IOCTL_PCM_PREFER_SUBDEVICE, size: 4},
    {name: "HW_REFINE", number: c.SNDRV_PCM_IOCTL_HW_REFINE, size: 608},
    {name: "HW_PARAMS", number: c.SNDRV_PCM_IOCTL_HW_PARAMS, size: 608},
    {name: "SW_PARAMS", number: c.SNDRV_PCM_IOCTL_SW_PARAMS, size: 136},
    {name: "STATUS", number: c.SNDRV_PCM_IOCTL_STATUS, size: 152},
    {name: "DELAY", number: c.SNDRV_PCM_IOCTL_DELAY, size: 8},
    {name: "VT_GETSTATE", number: c.VT_GETSTATE, size: 6},
    {name: "VT_GETMODE", number: c.VT_GETMODE, size: 8},
    {name: "VT_SETMODE", number: c.VT_SETMODE, size: 8},
    {name: "KDGETMODE", number: c.KDGETMODE, size: 4},
    {name: "KDGKBMODE", number: c.KDGKBMODE, size: 4},
  ]
}

test test_device_requests_have_the_kernel_numbers {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.ioctl requires Linux")
    return
  }
  let c = linux.net_constants()
  assert [request.number for request in structures(c)] == [
    2172146945, 3239073041, 3301463314, 3301463315, 3225441561, 3221509398, 1074025778,
    3261088016, 3261088017, 3230155027, 2157461792, 2148024609,
    22019, 22017, 22018, 19259, 19268,
  ]
  assert c.SNDRV_CTL_IOCTL_ELEM_ADD == 3239073047
  assert c.SNDRV_CTL_IOCTL_TLV_READ == 3221771546 and c.SNDRV_CTL_IOCTL_TLV_WRITE == 3221771547
  assert c.SNDRV_PCM_IOCTL_PREPARE == 16704 and c.SNDRV_PCM_IOCTL_START == 16706
  assert c.SNDRV_PCM_IOCTL_DROP == 16707 and c.SNDRV_PCM_IOCTL_DRAIN == 16708
  assert c.DRM_IOCTL_SET_MASTER == 25630 and c.DRM_IOCTL_DROP_MASTER == 25631
  assert c.EVIOCREVOKE == 1074021777
  assert c.VT_RELDISP == 22021 and c.VT_ACTIVATE == 22022 and c.VT_WAITACTIVE == 22023
  assert c.KDSETMODE == 19258 and c.KDSKBMODE == 19269
}

test test_device_structures_are_bounded_by_their_kernel_size {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.ioctl requires Linux")
    return
  }
  let c = linux.net_constants()
  let fd = unix.open_fd(p"/dev/null")?
  defer unix.close_fd(fd)
  for request in structures(c) {
    let full = bytes.zero(request.size)?
    assert errno_of(linux.ioctl(fd, request.number, full, request.size)) == 25, request.name
    assert errno_of(linux.ioctl(fd, request.number, b"", 0)) == 25, request.name
    test.error_kind(linux.ioctl(fd, request.number, bytes.zero(request.size + 1)?, 0), "invalid-argument")
    test.error_kind(linux.ioctl(fd, request.number, full, request.size + 1), "invalid-argument")
    test.error_kind(linux.ioctl(fd, request.number, full, -1), "invalid-argument")
  }
  # Neighbours of admitted requests: ELEM_LIST and WRITEI_FRAMES carry a
  # pointer, TLV_COMMAND is not needed.
  for number in [3226490128, 1075331408, 3221771548] {
    test.error_kind(linux.ioctl(fd, number, b"", 0), "invalid-argument")
  }
}

test test_element_requests_refuse_structures_that_carry_a_pointer {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.ioctl requires Linux")
    return
  }
  let c = linux.net_constants()
  let fd = unix.open_fd(p"/dev/null")?
  defer unix.close_fd(fd)
  for kind in [1, 2, 4, 5, 6] {
    let info = bytes.concat([bytes.zero(64)?, bytes.pack_le(kind, 4)?, bytes.zero(204)?])
    assert errno_of(linux.ioctl(fd, c.SNDRV_CTL_IOCTL_ELEM_ADD, info, 272)) == 25
    test.error_kind(
      linux.ioctl(fd, c.SNDRV_CTL_IOCTL_ELEM_ADD, bytes.concat([info, b"\x00"]), 272),
      "invalid-argument",
    )
  }
  # 3 is ENUMERATED; 0 and 7 are no type of the kernel's.
  for kind in [0, 3, 7, 4294967295] {
    let info = bytes.concat([bytes.zero(64)?, bytes.pack_le(kind, 4)?, bytes.zero(204)?])
    test.error_kind(linux.ioctl(fd, c.SNDRV_CTL_IOCTL_ELEM_ADD, info, 272), "invalid-argument")
  }
  test.error_kind(linux.ioctl(fd, c.SNDRV_CTL_IOCTL_ELEM_ADD, bytes.zero(67)?, 272), "invalid-argument")

  let indirect = bytes.concat([bytes.zero(64)?, b"\x01"])
  for number in [c.SNDRV_CTL_IOCTL_ELEM_READ, c.SNDRV_CTL_IOCTL_ELEM_WRITE] {
    test.error_kind(linux.ioctl(fd, number, indirect, 1224), "invalid-argument")
  }
}

# A `struct snd_ctl_tlv` before its data: element number 1 and the data length.
proc tlv_header(length: Int) [error] -> Result[Bytes] {
  bytes.concat([bytes.pack_le(1, 4)?, bytes.pack_le(length, 4)?])
}

test test_tlv_length_must_fit_the_buffer {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.ioctl requires Linux")
    return
  }
  let c = linux.net_constants()
  let fd = unix.open_fd(p"/dev/null")?
  defer unix.close_fd(fd)
  for number in [c.SNDRV_CTL_IOCTL_TLV_READ, c.SNDRV_CTL_IOCTL_TLV_WRITE] {
    assert errno_of(linux.ioctl(fd, number, tlv_header(16)?, 24)) == 25
    assert errno_of(linux.ioctl(fd, number, bytes.concat([tlv_header(16)?, bytes.zero(16)?]), 0)) == 25
    assert errno_of(linux.ioctl(fd, number, tlv_header(65536)?, 65544)) == 25
    test.error_kind(linux.ioctl(fd, number, tlv_header(17)?, 24), "invalid-argument")
    test.error_kind(linux.ioctl(fd, number, bytes.concat([tlv_header(17)?, bytes.zero(16)?]), 8), "invalid-argument")
    test.error_kind(linux.ioctl(fd, number, tlv_header(4294967295)?, 24), "invalid-argument")
    test.error_kind(linux.ioctl(fd, number, tlv_header(16)?, 65545), "invalid-argument")
    test.error_kind(linux.ioctl(fd, number, b"\x01\x00\x00\x00", 24), "invalid-argument")
    test.error_kind(linux.ioctl(fd, number, tlv_header(0)?, -1), "invalid-argument")
  }
}

test test_requests_without_a_structure_take_an_integer_or_nothing {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.ioctl requires Linux")
    return
  }
  let c = linux.net_constants()
  let fd = unix.open_fd(p"/dev/null")?
  defer unix.close_fd(fd)
  let one = bytes.pack_le(1, 4)?
  for number in [c.VT_ACTIVATE, c.VT_WAITACTIVE, c.VT_RELDISP, c.KDSETMODE, c.KDSKBMODE] {
    assert errno_of(linux.ioctl(fd, number, one, 0)) == 25
    test.error_kind(linux.ioctl(fd, number, bytes.pack_le(4294967295, 4)?, 0), "invalid-argument")
    test.error_kind(linux.ioctl(fd, number, b"", 0), "invalid-argument")
    test.error_kind(linux.ioctl(fd, number, bytes.zero(8)?, 0), "invalid-argument")
    test.error_kind(linux.ioctl(fd, number, one, 4), "invalid-argument")
  }
  for number in [
    c.SNDRV_PCM_IOCTL_PREPARE, c.SNDRV_PCM_IOCTL_START, c.SNDRV_PCM_IOCTL_DROP, c.SNDRV_PCM_IOCTL_DRAIN,
    c.DRM_IOCTL_SET_MASTER, c.DRM_IOCTL_DROP_MASTER, c.EVIOCREVOKE,
  ] {
    assert errno_of(linux.ioctl(fd, number, b"", 0)) == 25
    test.error_kind(linux.ioctl(fd, number, one, 0), "invalid-argument")
    test.error_kind(linux.ioctl(fd, number, b"", 1), "invalid-argument")
  }
}

test test_kvm_queries_require_exact_integer_widths {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.ioctl requires Linux")
    return
  }
  let c = linux.net_constants()
  let fd = unix.open_fd(p"/dev/null")?
  defer unix.close_fd(fd)
  let capability = bytes.pack_le(3, 4)?
  assert [c.KVM_GET_API_VERSION, c.KVM_CHECK_EXTENSION, c.KVM_GET_VCPU_MMAP_SIZE] == [44544, 44547, 44548]
  for number in [c.KVM_GET_API_VERSION, c.KVM_GET_VCPU_MMAP_SIZE] {
    assert errno_of(linux.ioctl(fd, number, b"", 4)) == 25
    test.error_kind(linux.ioctl(fd, number, capability, 4), "invalid-argument")
    test.error_kind(linux.ioctl(fd, number, b"", 0), "invalid-argument")
  }
  assert errno_of(linux.ioctl(fd, c.KVM_CHECK_EXTENSION, capability, 4)) == 25
  test.error_kind(linux.ioctl(fd, c.KVM_CHECK_EXTENSION, b"", 4), "invalid-argument")
  test.error_kind(linux.ioctl(fd, c.KVM_CHECK_EXTENSION, bytes.pack_le(4294967295, 4)?, 4), "invalid-argument")
  test.error_kind(linux.ioctl(fd, c.KVM_CHECK_EXTENSION, capability, 8), "invalid-argument")
  test.error_kind(linux.ioctl(fd, 44545, b"", 4), "invalid-argument")
}
