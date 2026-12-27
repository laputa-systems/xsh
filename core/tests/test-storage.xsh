use core.lib.storage
use support.requires

type ListedPartition = {start: Int, size: Int}
type ListedTable = {label: Str, partitions: List[ListedPartition]}
type ListedDisk = {partitiontable: ListedTable}

type StorageRun = {success: Bool, status: Int, stdout: Str, stderr: Str, stdout_bytes: Bytes, stderr_bytes: Bytes}

proc run_storage(ctx: TestContext, name: Str, args: List[Str], log: Path) -> StorageRun {
  test.linux_fake(ctx, {log: log})
  let source = fp"{ctx.core_dir}/{name}.xsh".read_text()?
  test.run_script(ctx, source, args, {XSH_MODULE_PATH: ctx.core_dir}, b"", name)?
}

test test_storage_blkid_uses_conventional_tags_and_native_probe { |ctx|
  let log = test.temp_file(ctx, name: "blkid-log", contents: b"")?
  let output = run_storage(ctx, "blkid", ["-s", "TYPE", "-o", "value", "/owned/image"], log)
  assert output.success, output.stderr
  assert output.stdout == "ext4\n"
  assert "\"op\":\"blkid\"" in log.read_text()?
}

test test_storage_help_has_no_native_effects { |ctx|
  let log = test.temp_file(ctx, name: "storage-help-log", contents: b"")?
  for name in ["lsblk", "blkid", "findmnt", "mount", "umount", "losetup", "blockdev", "wipefs", "partx", "partprobe", "fstrim", "fsfreeze", "sfdisk", "fdisk", "swapon", "swapoff", "mkswap"] {
    let output = run_storage(ctx, name, ["--help"], log)
    assert output.success, f"{name}: {output.stderr}"
    assert f"Usage: {name}" in output.stdout
  }
  assert log.read_text()? == ""
}

test test_storage_unknown_options_fail_before_mutation { |ctx|
  let log = test.temp_file(ctx, name: "storage-invalid-log", contents: b"")?
  for name in ["mount", "losetup", "mkswap", "swapon", "swapoff", "sfdisk", "wipefs"] {
    let output = run_storage(ctx, name, ["--not-supported", "/dev/example"], log)
    assert ! output.success
    assert "not supported" in output.stderr or "unrecognized option" in output.stderr
  }
  assert log.read_text()? == ""
}

test test_storage_mount_and_swap_translate_named_targets { |ctx|
  let log = test.temp_file(ctx, name: "storage-control-log", contents: b"")?
  let mounted = run_storage(ctx, "mount", ["-t", "tmpfs", "-o", "nosuid,nodev", "tmpfs", "/owned/mount"], log)
  assert mounted.success, mounted.stderr
  let swap = run_storage(ctx, "swapon", ["-p", "7", "/owned/swap"], log)
  assert swap.success, swap.stderr
  let output = log.read_text()?
  assert "\"op\":\"mount\"" in output
  assert "nosuid" in output and "nodev" in output
  assert "\"op\":\"swapon\"" in output
}

test test_storage_filesystem_type_filter_supports_exclusions {
  assert storage.type_matches("ext4", "ext4,xfs")
  assert ! storage.type_matches("tmpfs", "ext4,xfs")
  assert storage.type_matches("ext4", "notmpfs,proc")
  assert ! storage.type_matches("tmpfs", "notmpfs,proc")
  assert ! storage.type_matches("proc", "notmpfs,proc")
}

test test_storage_lsblk_rooted_json_preserves_partition_identity { |ctx|
  let dir = test.temp_dir(ctx, name: "lsblk-root")?
  let root = fs.open_root(dir)?
  root.mkdir(p"sys/class/block", parents: true)
  for name in ["disk", "disk1"] {
    let device_path = fp"sys/devices/disk/{if name == "disk" { "" } else { "disk1" }}".require(RelPath)?
    root.mkdir(fp"{device_path}/queue", parents: true)
    let device_name = fp"{name}".require(RelPath)?
    let at: RelPath = if name == "disk" { p"sys/devices/disk" } else { p"sys/devices/disk/disk1" }
    root.write(fp"{at}/dev", if name == "disk" { "8:0\n" } else { "8:1\n" })
    root.write(fp"{at}/size", if name == "disk" { "100\n" } else { "50\n" })
    root.write(fp"{at}/ro", "0\n")
    root.write(fp"{at}/removable", "0\n")
    root.symlink(target: fp"../../devices/disk/{if name == "disk" { "" } else { "disk1" }}", path: fp"sys/class/block/{device_name}")
  }
  root.write(p"sys/devices/disk/disk1/partition", "1\n")
  root.mkdir(p"proc/self", parents: true)
  root.write(p"proc/self/mountinfo", "1 0 8:1 / /owned/mount rw - ext4 /dev/alias rw\n")
  let source = "use lib.storage\nproc main(...argv: List[Str]) { let root = fs.open_root(fp\"{argv[0]}\")?; defer root.close(); storage.lsblk_from_root(root, [\"-Jb\", \"-o\", \"NAME,SIZE,TYPE,MOUNTPOINT\"]) }"
  test.expect(
    ctx,
    source,
    status: 0,
    stdout: ["\"children\"", "\"size\":51200", "\"size\":25600", "\"mountpoint\":\"/owned/mount\""],
    args: [f"{dir}"],
    env: {XSH_MODULE_PATH: ctx.core_dir},
    stdin: b"",
    name: "lsblk",
  )?
}

test test_storage_sfdisk_rejects_overlapping_input_before_write { |ctx|
  let log = test.temp_file(ctx, name: "sfdisk-overlap-log", contents: b"")?
  test.linux_fake(ctx, {log: log})
  let source = fp"{ctx.core_dir}/sfdisk.xsh".read_text()?
  let output = test.run_script(ctx, source, ["/owned/disk"], {XSH_MODULE_PATH: ctx.core_dir}, b"label: gpt\nstart=2048,size=4096\nstart=4096,size=4096\n", "sfdisk")?
  assert ! output.success
  assert "overlap" in output.stderr
  assert log.read_text()? == ""
}

test test_storage_sfdisk_writes_conventional_named_ranges { |ctx|
  let log = test.temp_file(ctx, name: "sfdisk-write-log", contents: b"")?
  test.linux_fake(ctx, {log: log})
  let source = fp"{ctx.core_dir}/sfdisk.xsh".read_text()?
  test.expect(
    ctx,
    source,
    status: 0,
    args: ["/owned/disk"],
    env: {XSH_MODULE_PATH: ctx.core_dir},
    stdin: b"label: gpt\nunit: sectors\nstart=2048,size=8M,type=L,name=\"root\"\n",
    name: "sfdisk",
  )?
  let recorded = log.read_text()?
  assert "\"op\":\"write_partition_table\"" in recorded
  test.expect(
    ctx,
    source,
    status: 0,
    stdout: ["root", "16384"],
    args: ["--no-act", "/owned/disk"],
    env: {XSH_MODULE_PATH: ctx.core_dir},
    stdin: b"label: gpt\nunit: sectors\nstart=2048,size=8M,type=L,name=\"root\"\n",
    name: "sfdisk",
  )?
  assert log.read_text()? == recorded
}

test test_storage_findmnt_rooted_json_filters_type_and_source { |ctx|
  let dir = test.temp_dir(ctx, name: "findmnt-root")?
  let root = fs.open_root(dir)?
  root.mkdir(p"proc/self", parents: true)
  root.write(p"proc/self/mountinfo", "1 0 0:1 / / rw - rootfs rootfs rw\n2 1 8:1 / /owned/a\\040b rw - ext4 /dev/disk1 rw,errors=remount-ro\n3 1 0:3 / /proc rw - proc proc rw\n")
  let source = "use lib.storage\nproc main(...argv: List[Str]) { let root = fs.open_root(fp\"{argv[0]}\")?; defer root.close(); storage.findmnt_from_root(root, [\"-J\", \"-t\", \"ext4\", \"-S\", \"/dev/disk1\", \"-o\", \"TARGET,FSTYPE,MAJ:MIN\"]) }"
  let output = test.expect(
    ctx,
    source,
    status: 0,
    stdout: ["\"filesystems\"", "\"target\":\"/owned/a b\"", "\"maj:min\":\"8:1\""],
    args: [f"{dir}"],
    env: {XSH_MODULE_PATH: ctx.core_dir},
    stdin: b"",
    name: "findmnt",
  )?
  assert "rootfs" not in output.stdout and "proc" not in output.stdout
}

test test_storage_wipefs_selectively_erases_owned_signature_only { |ctx|
  requires.linux_kernel("storage probing requires Linux primitives")
  let image = test.temp_file(ctx, name: "wipefs.img", contents: b"XFSBpayload-preserved")?
  let source = fp"{ctx.core_dir}/wipefs.xsh".read_text()?
  test.expect(
    ctx,
    source,
    status: 0,
    stdout: ["\"offset\": \"0x0\"", "\"type\": \"xfs\"", "\"uuid\": null"],
    args: ["--json", f"{image}"],
    env: {XSH_MODULE_PATH: ctx.core_dir},
    stdin: b"",
    name: "wipefs",
  )?
  test.expect(
    ctx,
    source,
    status: 0,
    args: ["--no-act", "--offset", "0x0", f"{image}"],
    env: {XSH_MODULE_PATH: ctx.core_dir},
    stdin: b"",
    name: "wipefs",
  )?
  assert image.read_bytes()? == b"XFSBpayload-preserved"
  test.expect(
    ctx,
    source,
    status: 0,
    args: ["--offset", "0x0", f"{image}"],
    env: {XSH_MODULE_PATH: ctx.core_dir},
    stdin: b"",
    name: "wipefs",
  )?
  assert image.read_bytes()? == b"\0\0\0\0payload-preserved"
}

# A FAT boot sector carries three magics: the FATnn type string, the jump byte
# at offset 0 and the 0x55aa trailer. Erasing only the type string leaves the
# trailer, which a probe then reports as a DOS partition table.
test test_storage_wipefs_erases_every_magic_of_a_fat_filesystem { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  let image = test.temp_file(ctx, name: "wipefs-fat.img", contents: b"")?
  image.truncate(2097152)
  let made = run_real(ctx, "mkfs.fat", ["-F", "12", "-n", "TESTFAT", f"{image}"])
  assert made.success, made.stderr
  let listed = run_real(ctx, "wipefs", [f"{image}"])
  assert listed.success, listed.stderr
  let rows = [line.words() for line in listed.stdout.lines()]
  assert rows[0] == ["DEVICE", "OFFSET", "TYPE", "UUID", "LABEL"]
  assert [rows[at][1] for at in range(1, rows.len())] == ["0x36", "0x0", "0x1fe"]
  assert [rows[at][2] for at in range(1, rows.len())] == ["vfat", "vfat", "vfat"]
  assert rows[1][4] == "TESTFAT"

  let expected = test.temp_file(ctx, name: "wipefs-fat-expected.img", contents: image.read_bytes()?)?
  let _ = bytes.zero_at(expected, 54, 8)?
  let _ = bytes.zero_at(expected, 0, 1)?
  let _ = bytes.zero_at(expected, 510, 2)?
  let dry = run_real(ctx, "wipefs", ["-n", "-a", f"{image}"])
  assert dry.success, dry.stderr
  assert dry.stdout.lines().len() == 3
  assert image.read_bytes()? != expected.read_bytes()?

  let erased = run_real(ctx, "wipefs", ["-a", f"{image}"])
  assert erased.success, erased.stderr
  assert erased.stdout.lines() == [
    f"{image}: 8 bytes were erased at offset 0x00000036 (vfat): 46 41 54 31 32 20 20 20",
    f"{image}: 1 byte was erased at offset 0x00000000 (vfat): eb",
    f"{image}: 2 bytes were erased at offset 0x000001fe (vfat): 55 aa",
  ]
  assert image.read_bytes()? == expected.read_bytes()?
  let probed = run_real(ctx, "blkid", [f"{image}"])
  assert probed.status == 2
  assert probed.stdout == ""
  assert run_real(ctx, "wipefs", [f"{image}"]).stdout == ""
}

test test_storage_wipefs_lists_gpt_headers_before_the_protective_mbr { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  let image = partitioned_image(ctx, "gpt")
  let listed = run_real(ctx, "wipefs", ["-O", "OFFSET,TYPE,LENGTH,USAGE", f"{image}"])
  assert listed.success, listed.stderr
  assert [line.words() for line in listed.stdout.lines()] == [
    ["OFFSET", "TYPE", "LENGTH", "USAGE"],
    ["0x200", "gpt", "8", "partition-table"],
    ["0x7ffe00", "gpt", "8", "partition-table"],
    ["0x1fe", "PMBR", "2", "partition-table"],
  ]
  let erased = run_real(ctx, "wipefs", ["--all", f"{image}"])
  assert erased.success, erased.stderr
  assert erased.stdout.lines() == [
    f"{image}: 8 bytes were erased at offset 0x00000200 (gpt): 45 46 49 20 50 41 52 54",
    f"{image}: 8 bytes were erased at offset 0x007ffe00 (gpt): 45 46 49 20 50 41 52 54",
    f"{image}: 2 bytes were erased at offset 0x000001fe (PMBR): 55 aa",
  ]
  assert run_real(ctx, "blkid", [f"{image}"]).status == 2
}

test test_storage_wipefs_names_an_unreadable_operand { |ctx|
  let dir = test.temp_dir(ctx, name: "wipefs-missing")?
  let missing = fp"{dir}/missing.img"
  let result = run_real(ctx, "wipefs", [f"{missing}"])
  assert result.status == 1
  assert result.stdout == ""
  assert diagnostics(result)[0].starts_with(f"error: {missing}: probing initialization failed: ")
}

test test_storage_wipefs_rejects_invalid_modes_before_erasing { |ctx|
  let image = test.temp_file(ctx, name: "wipefs-invalid.img", contents: b"XFSBowned-payload")?
  let source = fp"{ctx.core_dir}/wipefs.xsh".read_text()?
  for args in [["-a", "-J"], ["-o", "0xnothex"], ["-o", "99"]] {
    let output = test.run_script(ctx, source, [@args, f"{image}"], {XSH_MODULE_PATH: ctx.core_dir}, b"", "wipefs")?
    assert ! output.success
    assert image.read_bytes()? == b"XFSBowned-payload"
  }
}

test test_storage_blockdev_rejects_regular_files_without_changing_them { |ctx|
  let image = test.temp_file(ctx, name: "blockdev-invalid.img", contents: b"owned-payload")?
  let source = fp"{ctx.core_dir}/blockdev.xsh".read_text()?
  for operation in ["--getsize64", "--setro", "--rereadpt", "--flushbufs"] {
    let output = test.run_script(ctx, source, [operation, f"{image}"], {XSH_MODULE_PATH: ctx.core_dir}, b"", "blockdev")?
    assert ! output.success
    assert image.read_bytes()? == b"owned-payload"
  }
}

test test_storage_fsfreeze_rejects_conflicting_modes_before_controller { |ctx|
  let log = test.temp_file(ctx, name: "fsfreeze-invalid-log", contents: b"")?
  let output = run_storage(ctx, "fsfreeze", ["-f", "-u", "/owned/mount"], log)
  assert ! output.success
  assert "exactly one" in output.stderr
  assert log.read_text()? == ""
}

test test_storage_sfdisk_roundtrips_owned_gpt_and_dos_images { |ctx|
  requires.linux_kernel("partition table operations require Linux primitives")
  let source = fp"{ctx.core_dir}/sfdisk.xsh".read_text()?
  for label in ["gpt", "dos"] {
    let image = test.temp_file(ctx, name: f"sfdisk-{label}.img", contents: b"")?
    image.truncate(8388608)
    let input = f"label: {label}\nunit: sectors\nstart=2048,size=4096,type=L\n"
    test.expect(
      ctx,
      source,
      status: 0,
      args: [f"{image}"],
      env: {XSH_MODULE_PATH: ctx.core_dir},
      stdin: bytes.from_text(input),
      name: "sfdisk",
    )?
    let table = linux.partition_table(image)?
    assert table.label == label
    assert table.partitions.len() == 1
    assert table.partitions[0].start == 2048
    assert table.partitions[0].size == 4096
    if label == "gpt" {
      assert table.id != "00000000-0000-0000-0000-000000000000"
      assert table.partitions[0].uuid != "00000000-0000-0000-0000-000000000000"
    }
    let dump = test.expect(
      ctx,
      source,
      status: 0,
      args: ["--dump", f"{image}"],
      env: {XSH_MODULE_PATH: ctx.core_dir},
      stdin: b"",
      name: "sfdisk",
    )?
    test.expect(
      ctx,
      source,
      status: 0,
      args: [f"{image}"],
      env: {XSH_MODULE_PATH: ctx.core_dir},
      stdin: dump.stdout_bytes,
      name: "sfdisk",
    )?
    assert linux.partition_table(image)? == table
  }
}

test test_storage_mkswap_initializes_owned_file_and_rejects_fifo { |ctx|
  requires.linux_kernel("swap initialization requires Linux primitives")
  let image = test.temp_file(ctx, name: "owned-swap.img", contents: b"")?
  image.truncate(1048576)
  let source = fp"{ctx.core_dir}/mkswap.xsh".read_text()?
  test.expect(
    ctx,
    source,
    status: 0,
    args: [f"{image}"],
    env: {XSH_MODULE_PATH: ctx.core_dir},
    stdin: b"",
    name: "mkswap",
  )?
  assert linux.blkid(image)?.type == "swap"
  let dir = test.temp_dir(ctx, name: "swap-fifo")?
  let fifo = fp"{dir}/pipe"
  fs.mkfifo(fifo, 0o600)
  let refused = test.run_script(ctx, source, [f"{fifo}"], {XSH_MODULE_PATH: ctx.core_dir}, b"", "mkswap")?
  assert ! refused.success
  assert "regular file or block device" in refused.stderr
  assert fs.stat(fifo)?.kind == "fifo"
}

# Runs an applet against the real host primitives. Nothing here may reach a
# block device or mount point: every operand is an image file, a scratch
# directory or a path that cannot exist.
proc run_real(ctx: TestContext, name: Str, args: List[Str], stdin = b"") -> StorageRun {
  let source = fp"{ctx.core_dir}/{name}.xsh".read_text()?
  test.run_script(ctx, source, args, {XSH_MODULE_PATH: ctx.core_dir}, stdin, name)?
}

# The diagnostics of one run with the leading `PROGRAM: ` removed; the test
# harness suffixes the program name with a run counter.
proc diagnostics(output: StorageRun) -> List[Str] {
  [line.split(": ", maxsplit: 1)[1] for line in output.stderr.lines()]
}

# Both layouts hold partitions at sectors 2048-6143 and 8192-10239 of an
# 8 MiB image, and their identifiers are fixed so listings are reproducible.
# The extents, ids and type codes are the values util-linux fdisk, sfdisk and
# partx report for the same written image.
proc partitioned_image(ctx: TestContext, label: Str) -> Path {
  let image = test.temp_file(ctx, name: f"{label}-listing.img", contents: b"")?
  image.truncate(8388608)
  let input = if label == "gpt" {
    "label: gpt\nlabel-id: 11111111-2222-3333-4444-555555555555\nunit: sectors\nstart=2048,size=4096,type=L,uuid=aaaaaaaa-0000-0000-0000-000000000001,name=\"root\"\nstart=8192,size=2048,type=U,uuid=aaaaaaaa-0000-0000-0000-000000000002\n"
  } else {
    "label: dos\nlabel-id: 0x1234abcd\nunit: sectors\nstart=2048,size=4096,type=L\nstart=8192,size=2048,type=ef\n"
  }
  let written = run_real(ctx, "sfdisk", [f"{image}"], bytes.from_text(input))
  assert written.success, written.stderr
  image
}

# The text util-linux fdisk prints above a table for the 8 MiB images of
# `partitioned_image`.
pure disk_heading(image: Path, label: Str, identifier: Str) -> List[Str] {
  [
    f"Disk {image}: 8 MiB, 8388608 bytes, 16384 sectors",
    "Units: sectors of 1 * 512 = 512 bytes",
    "Sector size (logical/physical): 512 bytes / 512 bytes",
    "I/O size (minimum/optimal): 512 bytes / 512 bytes",
    f"Disklabel type: {label}",
    f"Disk identifier: {identifier}",
  ]
}

# The device column is as wide as its longest node once that outgrows the
# heading, and every other field keeps util-linux's fixed alignment. Test image
# names end in a digit, so their partition nodes carry the `p` separator.
test test_storage_fdisk_list_reports_the_util_linux_layout_for_gpt_and_dos { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("fdisk needs Linux disk primitives")
    return
  }
  let gpt = partitioned_image(ctx, "gpt")
  let before = gpt.read_bytes()?
  let listed = run_real(ctx, "fdisk", ["-l", f"{gpt}"])
  assert listed.success, listed.stderr
  assert listed.stdout.lines() == [@disk_heading(gpt, "gpt", "11111111-2222-3333-4444-555555555555"), "", tui.right_pad("Device", f"{gpt}p1".count_chars()) + " Start   End Sectors Size Type", f"{gpt}p1" + "  2048  6143    4096   2M Linux filesystem", f"{gpt}p2" + "  8192 10239    2048   1M EFI System"]
  assert gpt.read_bytes()? == before

  let dos = partitioned_image(ctx, "dos")
  let boot = run_real(ctx, "fdisk", ["-l", f"{dos}"])
  assert boot.success, boot.stderr
  assert boot.stdout.lines() == [@disk_heading(dos, "dos", "0x1234abcd"), "", tui.right_pad("Device", f"{dos}p1".count_chars()) + " Boot Start   End Sectors Size Id Type", f"{dos}p1" + "       2048  6143    4096   2M 83 Linux", f"{dos}p2" + "       8192 10239    2048   1M ef EFI (FAT-12/16/32)"]
}

test test_storage_fdisk_list_selects_columns_and_names_the_ones_a_label_lacks { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("fdisk needs Linux disk primitives")
    return
  }
  let gpt = partitioned_image(ctx, "gpt")
  let identity = run_real(ctx, "fdisk", ["-l", "-o", "device,name,UUID,Type-UUID", f"{gpt}"])
  assert identity.success, identity.stderr
  let rows = identity.stdout.lines()
  assert rows.len() == 10
  assert rows[7].words() == ["Device", "Name", "UUID", "Type-UUID"]
  assert rows[8].words() == [f"{gpt}p1", "root", "AAAAAAAA-0000-0000-0000-000000000001", "0FC63DAF-8483-4772-8E79-3D69D8477DE4"]
  assert rows[9].words() == [f"{gpt}p2", "AAAAAAAA-0000-0000-0000-000000000002", "C12A7328-F81F-11D2-BA4B-00A0C93EC93B"]
  let extended = run_real(ctx, "fdisk", ["-l", "-o", "+Name", f"{gpt}"])
  assert extended.stdout.lines()[7].words() == ["Device", "Start", "End", "Sectors", "Size", "Type", "Name"]

  let dos = partitioned_image(ctx, "dos")
  let types = run_real(ctx, "fdisk", ["-l", "-o", "Device,Id,Type", f"{dos}"])
  assert types.success, types.stderr
  assert types.stdout.lines()[8].words() == [f"{dos}p1", "83", "Linux"]
  assert types.stdout.lines()[9].words() == [f"{dos}p2", "ef", "EFI", "(FAT-12/16/32)"]
  # The heading is printed before a column the label cannot supply is refused.
  let lacking = run_real(ctx, "fdisk", ["-l", "-o", "Device,Name", f"{dos}"])
  assert ! lacking.success
  assert lacking.stdout.lines() == disk_heading(dos, "dos", "0x1234abcd")
  assert diagnostics(lacking)[0] == "dos unknown column: Name"
}

test test_storage_fdisk_sizes_use_the_util_linux_unit_rounding { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  let image = test.temp_file(ctx, name: "fdisk-sizes.img", contents: b"")?
  image.truncate(1048576)
  let written = run_real(ctx, "sfdisk", [f"{image}"], b"label: dos\nunit: sectors\nstart=1,size=1\nstart=10,size=5\nstart=20,size=6\nstart=100,size=1000\n")
  assert written.success, written.stderr
  let listed = run_real(ctx, "fdisk", ["-l", "-o", "Sectors,Size", f"{image}"])
  assert listed.success, listed.stderr
  assert listed.stdout.lines()[0] == f"Disk {image}: 1 MiB, 1048576 bytes, 2048 sectors"
  let rows = listed.stdout.lines()
  assert [rows[at].words().join(" ") for at in range(8, rows.len())] == ["1 512B", "5 2.5K", "6 3K", "1000 500K"]
}

test test_storage_partition_listings_agree_on_extents { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  for label in ["gpt", "dos"] {
    let image = partitioned_image(ctx, label)
    let fdisk = run_real(ctx, "fdisk", ["-l", "-o", "START,SECTORS", f"{image}"])
    let partx = run_real(ctx, "partx", ["-s", "--noheadings", "-o", "START,SECTORS", f"{image}"])
    assert fdisk.success, fdisk.stderr
    assert partx.success, partx.stderr
    assert partx.stdout == "2048 4096\n8192 2048\n"
    let fdisk_rows = fdisk.stdout.lines()
    assert fdisk_rows.len() == 10
    assert [fdisk_rows[8].words().join(" "), fdisk_rows[9].words().join(" ")] == partx.stdout.lines()
    let json_listing = run_real(ctx, "sfdisk", ["-J", f"{image}"])
    assert json_listing.success, json_listing.stderr
    let table = json.decode(json_listing.stdout)?.require(ListedDisk)?
    assert table.partitiontable.label == label
    assert [item.start for item in table.partitiontable.partitions] == [2048, 8192]
    assert [item.size for item in table.partitiontable.partitions] == [4096, 2048]
  }
}

test test_storage_fdisk_lists_unpartitioned_image_without_rows { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("fdisk needs Linux disk primitives")
    return
  }
  let image = test.temp_file(ctx, name: "fdisk-blank.img", contents: b"")?
  image.truncate(1048576)
  let listed = run_real(ctx, "fdisk", ["-l", f"{image}"])
  assert listed.success, listed.stderr
  assert listed.stdout == f"Disk {image}: 1 MiB, 1048576 bytes, 2048 sectors\nUnits: sectors of 1 * 512 = 512 bytes\nSector size (logical/physical): 512 bytes / 512 bytes\nI/O size (minimum/optimal): 512 bytes / 512 bytes\n"
}

test test_storage_fdisk_separates_several_devices_with_two_blank_lines { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  let gpt = partitioned_image(ctx, "gpt")
  let dos = partitioned_image(ctx, "dos")
  let listed = run_real(ctx, "fdisk", ["-l", f"{gpt}", f"{dos}"])
  assert listed.success, listed.stderr
  let rows = listed.stdout.lines()
  assert rows[10] == "" and rows[11] == ""
  assert rows[12] == f"Disk {dos}: 8 MiB, 8388608 bytes, 16384 sectors"
}

# sfdisk --dump is the text sfdisk reads back, so its field layout is exact:
# only the headers a label has, start and size padded to twelve columns, and
# only the per-partition fields that exist.
test test_storage_sfdisk_dump_matches_the_util_linux_layout { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  let gpt = partitioned_image(ctx, "gpt")
  let dump = run_real(ctx, "sfdisk", ["--dump", f"{gpt}"])
  assert dump.success, dump.stderr
  assert dump.stdout == f"label: gpt\nlabel-id: 11111111-2222-3333-4444-555555555555\ndevice: {gpt}\nunit: sectors\nfirst-lba: 34\nlast-lba: 16350\nsector-size: 512\n\n{gpt}p1 : start=        2048, size=        4096, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, uuid=AAAAAAAA-0000-0000-0000-000000000001, name=\"root\"\n{gpt}p2 : start=        8192, size=        2048, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, uuid=AAAAAAAA-0000-0000-0000-000000000002\n"

  let dos = partitioned_image(ctx, "dos")
  let _ = bytes.write_at(dos, 446, b"\x80")?
  let flagged = run_real(ctx, "sfdisk", ["-d", f"{dos}"])
  assert flagged.success, flagged.stderr
  assert flagged.stdout == f"label: dos\nlabel-id: 0x1234abcd\ndevice: {dos}\nunit: sectors\nsector-size: 512\n\n{dos}p1 : start=        2048, size=        4096, type=83, bootable\n{dos}p2 : start=        8192, size=        2048, type=ef\n"
  let table = run_real(ctx, "fdisk", ["-l", "-o", "Device,Boot", f"{dos}"])
  assert table.stdout.lines()[8].words() == [f"{dos}p1", "*"]
  assert table.stdout.lines()[9].words() == [f"{dos}p2"]
}

test test_storage_sfdisk_dump_records_the_small_disk_grain { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  let image = test.temp_file(ctx, name: "sfdisk-grain.img", contents: b"")?
  image.truncate(2097152)
  let written = run_real(ctx, "sfdisk", [f"{image}"], b"label: dos\nlabel-id: 0x00c0ffee\nunit: sectors\nstart=34,size=100,type=c\n")
  assert written.success, written.stderr
  let dump = run_real(ctx, "sfdisk", ["-d", f"{image}"])
  assert dump.stdout == f"label: dos\nlabel-id: 0x00c0ffee\ndevice: {image}\nunit: sectors\ngrain: 512\nsector-size: 512\n\n{image}p1 : start=          34, size=         100, type=c\n"
  let json_dump = run_real(ctx, "sfdisk", ["--json", f"{image}"])
  assert json_dump.stdout == f"{{\n   \"partitiontable\": {{\n      \"label\": \"dos\",\n      \"id\": \"0x00c0ffee\",\n      \"device\": {json.encode(f"{image}")?},\n      \"unit\": \"sectors\",\n      \"grain\": \"512\",\n      \"sectorsize\": 512,\n      \"partitions\": [\n         {{\n            \"node\": {json.encode(f"{image}p1")?},\n            \"start\": 34,\n            \"size\": 100,\n            \"type\": \"c\"\n         }}\n      ]\n   }}\n}}\n"
  # Restoring a dump of a small disk must accept its grain header.
  let restored = run_real(ctx, "sfdisk", [f"{image}"], dump.stdout_bytes)
  assert restored.success, restored.stderr
  assert run_real(ctx, "sfdisk", ["-d", f"{image}"]).stdout == dump.stdout
}

test test_storage_sfdisk_json_is_the_util_linux_machine_interface { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  let gpt = partitioned_image(ctx, "gpt")
  let listed = run_real(ctx, "sfdisk", ["--json", f"{gpt}"])
  assert listed.success, listed.stderr
  assert listed.stdout == f"{{\n   \"partitiontable\": {{\n      \"label\": \"gpt\",\n      \"id\": \"11111111-2222-3333-4444-555555555555\",\n      \"device\": {json.encode(f"{gpt}")?},\n      \"unit\": \"sectors\",\n      \"firstlba\": 34,\n      \"lastlba\": 16350,\n      \"sectorsize\": 512,\n      \"partitions\": [\n         {{\n            \"node\": {json.encode(f"{gpt}p1")?},\n            \"start\": 2048,\n            \"size\": 4096,\n            \"type\": \"0FC63DAF-8483-4772-8E79-3D69D8477DE4\",\n            \"uuid\": \"AAAAAAAA-0000-0000-0000-000000000001\",\n            \"name\": \"root\"\n         }},{{\n            \"node\": {json.encode(f"{gpt}p2")?},\n            \"start\": 8192,\n            \"size\": 2048,\n            \"type\": \"C12A7328-F81F-11D2-BA4B-00A0C93EC93B\",\n            \"uuid\": \"AAAAAAAA-0000-0000-0000-000000000002\"\n         }}\n      ]\n   }}\n}}\n"
}

test test_storage_sfdisk_dump_refuses_an_image_without_a_partition_table { |ctx|
  requires.linux_kernel("partition table operations require Linux primitives")
  let image = test.temp_file(ctx, name: "sfdisk-blank.img", contents: b"")?
  image.truncate(1048576)
  for flag in ["-d", "-J"] {
    let refused = run_real(ctx, "sfdisk", [flag, f"{image}"])
    assert refused.status == 1
    assert refused.stdout == ""
    assert diagnostics(refused) == [f"{image}: does not contain a recognized partition table"]
  }
}

test test_storage_fdisk_refuses_editing_and_unsupported_listing_modes_without_writing { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("fdisk needs Linux disk primitives")
    return
  }
  let image = partitioned_image(ctx, "gpt")
  let before = image.read_bytes()?
  let session = run_real(ctx, "fdisk", [f"{image}"], b"d\n1\nw\n")
  assert ! session.success
  assert "interactive fdisk editing" in session.stderr
  assert image.read_bytes()? == before
  for flag in ["-lu", "-x", "-lx"] {
    let refused = run_real(ctx, "fdisk", [flag, f"{image}"])
    assert ! refused.success
    assert "is not supported" in refused.stderr
    assert refused.stdout == ""
  }
  let unknown = run_real(ctx, "fdisk", ["-l", "-o", "BOGUS", f"{image}"])
  assert ! unknown.success
  assert "unknown column: BOGUS" in unknown.stderr
  assert image.read_bytes()? == before
}

test test_storage_fdisk_names_the_operand_it_cannot_open { |ctx|
  let dir = test.temp_dir(ctx, name: "fdisk-operands")?
  let missing = fp"{dir}/missing.img"
  let result = run_real(ctx, "fdisk", ["-l", f"{missing}"])
  assert ! result.success
  assert diagnostics(result)[0].starts_with(f"cannot open {missing}: ")
  assert result.stdout == ""
  let directory = run_real(ctx, "fdisk", ["-l", f"{dir}"])
  assert ! directory.success
  assert f"{dir}" in directory.stderr
  let empty = run_real(ctx, "fdisk", ["-l"])
  assert ! empty.success
  assert "missing operand" in empty.stderr
}

test test_storage_partx_lists_and_shows_the_same_reference_extents { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  for label in ["gpt", "dos"] {
    let image = partitioned_image(ctx, label)
    for mode in ["-l", "-s"] {
      let shown = run_real(ctx, "partx", [mode, "-o", "NR,START,END,SECTORS", f"{image}"])
      assert shown.success, shown.stderr
      assert shown.stdout == "NR START END SECTORS\n1 2048 6143 4096\n2 8192 10239 2048\n"
    }
    let bare = run_real(ctx, "partx", ["--noheadings", "-o", "NR,START", f"{image}"])
    assert bare.success, bare.stderr
    assert bare.stdout == "1 2048\n2 8192\n"
  }
}

test test_storage_partx_carries_gpt_partition_identity { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  let image = partitioned_image(ctx, "gpt")
  let shown = run_real(ctx, "partx", ["-s", "--noheadings", "-o", "NR,NAME,UUID", f"{image}"])
  assert shown.success, shown.stderr
  let rows = shown.stdout.lines()
  assert rows[0] == "1 root aaaaaaaa-0000-0000-0000-000000000001"
  assert rows[1].ends_with("aaaaaaaa-0000-0000-0000-000000000002")
}

test test_storage_partx_requires_a_partition_table_and_names_the_operand { |ctx|
  requires.linux_kernel("partition table operations require Linux primitives")
  let blank = test.temp_file(ctx, name: "partx-blank.img", contents: b"")?
  blank.truncate(1048576)
  let unpartitioned = run_real(ctx, "partx", ["-l", f"{blank}"])
  assert ! unpartitioned.success
  assert diagnostics(unpartitioned) == [f"{blank}: failed to read partition table"]
  assert unpartitioned.stdout == ""

  let dir = test.temp_dir(ctx, name: "partx-operands")?
  let missing = fp"{dir}/missing.img"
  let absent = run_real(ctx, "partx", ["-s", f"{missing}"])
  assert ! absent.success
  assert diagnostics(absent)[0].starts_with(f"{missing}: ")
  assert "No such file or directory" in absent.stderr

  let tiny = test.temp_file(ctx, name: "partx-tiny.img", contents: b"")?
  let too_small = run_real(ctx, "partx", ["-l", f"{tiny}"])
  assert ! too_small.success
  assert diagnostics(too_small)[0].starts_with(f"{tiny}: ")
}

test test_storage_partx_refuses_kernel_update_modes_before_reading { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  let image = partitioned_image(ctx, "gpt")
  for flag in ["-g", "-a", "-d", "-u", "-n"] {
    let refused = run_real(ctx, "partx", [flag, f"{image}"])
    assert ! refused.success, flag
    assert "not supported" in refused.stderr
    assert refused.stdout == ""
  }
}

test test_storage_partprobe_dry_run_summarizes_partition_numbers { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  for label in ["gpt", "dos"] {
    let image = partitioned_image(ctx, label)
    let before = image.read_bytes()?
    let summary = run_real(ctx, "partprobe", ["-d", "-s", f"{image}"])
    assert summary.success, summary.stderr
    assert summary.stdout == f"{image}: {label} partitions 1 2\n"
    let silent = run_real(ctx, "partprobe", ["-d", f"{image}"])
    assert silent.success, silent.stderr
    assert silent.stdout == ""
    assert image.read_bytes()? == before
  }
}

test test_storage_partprobe_summary_of_unpartitioned_image_has_no_partition_numbers { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  let blank = test.temp_file(ctx, name: "partprobe-blank.img", contents: b"")?
  blank.truncate(1048576)
  let summary = run_real(ctx, "partprobe", ["-d", "-s", f"{blank}"])
  assert summary.success, summary.stderr
  assert summary.stdout == f"{blank}: none partitions\n"
}

test test_storage_partprobe_refuses_non_block_files_without_summary { |ctx|
  requires.linux_kernel("real linux.* primitives are Linux-only")
  let image = partitioned_image(ctx, "gpt")
  let before = image.read_bytes()?
  let refused = run_real(ctx, "partprobe", ["-s", f"{image}"])
  assert ! refused.success
  # The kernel's wording for a reread request on a regular file depends on
  # the libc that renders ENOTTY.
  assert diagnostics(refused)[0].starts_with(f"{image}: ")
  assert "Not a tty" in refused.stderr or "Inappropriate ioctl for device" in refused.stderr
  assert refused.stdout == ""
  assert image.read_bytes()? == before

  let dir = test.temp_dir(ctx, name: "partprobe-operands")?
  let missing = fp"{dir}/missing.img"
  let absent = run_real(ctx, "partprobe", ["-d", f"{missing}"])
  assert ! absent.success
  assert diagnostics(absent)[0].starts_with(f"{missing}: ")
  assert "No such file or directory" in absent.stderr
  let nothing = run_real(ctx, "partprobe", ["-d"])
  assert ! nothing.success
  assert "missing operand" in nothing.stderr
}

test test_storage_fstrim_names_missing_mountpoint_with_kernel_wording { |ctx|
  requires.linux_kernel("FITRIM requires Linux primitives")
  let dir = test.temp_dir(ctx, name: "fstrim-operands")?
  let missing = fp"{dir}/missing"
  let result = run_real(ctx, "fstrim", ["-v", f"{missing}"])
  assert ! result.success
  assert diagnostics(result) == [f"stat of {missing} failed: No such file or directory"]
  assert result.stdout == ""
}

test test_storage_fstrim_reports_filesystems_without_discard_support { |ctx|
  guard p"/proc/self".exists() else {
    test.skip("needs procfs, which has no discard ioctl")
    return
  }
  # procfs rejects the discard request itself, so no real filesystem is
  # trimmed and the result does not depend on privilege.
  let result = run_real(ctx, "fstrim", ["-v", "/proc/self"])
  assert ! result.success
  assert diagnostics(result) == ["/proc/self: the discard operation is not supported"]
  assert result.stdout == ""
}

test test_storage_fstrim_rejects_bad_operands_before_the_kernel { |ctx|
  let dir = test.temp_dir(ctx, name: "fstrim-invalid")?
  let none = run_real(ctx, "fstrim", [])
  assert ! none.success
  assert diagnostics(none) == ["no mountpoint specified"]
  let extra = run_real(ctx, "fstrim", [f"{dir}", f"{dir}"])
  assert ! extra.success
  assert "unexpected number of arguments" in extra.stderr
  for case in [["-l", "abc"], ["-o", "-1"], ["-m", "12x"]] {
    let invalid = run_real(ctx, "fstrim", [@case, f"{dir}"])
    assert ! invalid.success
    assert diagnostics(invalid) == [f"failed to parse {if case[0] == "-l" { "length" } else if case[0] == "-o" { "offset" } else { "minimum extent length" }}: '{case[1]}': Invalid argument"]
    assert invalid.stdout == ""
  }
  let unknown = run_real(ctx, "fstrim", ["--all", f"{dir}"])
  assert ! unknown.success
  assert "not supported" in unknown.stderr
}

test test_storage_umount_names_every_operand_that_is_not_a_mount_point { |ctx|
  requires.linux_kernel("unmount diagnostics require Linux primitives")
  let dir = test.temp_dir(ctx, name: "umount-operands")?
  let file = test.temp_file(ctx, name: "umount-file", contents: b"retained")?
  let missing = fp"{dir}/missing"
  let result = run_real(ctx, "umount", [f"{dir}", f"{file}", f"{missing}"])
  assert ! result.success
  assert result.stdout == ""
  let lines = diagnostics(result)
  assert lines == [f"{dir}: not mounted.", f"{file}: not mounted.", f"{missing}: No such file or directory"]
  assert file.read_bytes()? == b"retained"
  assert dir.exists()?
}

# The link leads to the root file system, so this runs without the real
# operations: an unmount is refused there, and never made, whoever runs it.
test test_storage_umount_without_resolving_looks_at_no_name { |ctx|
  requires.linux_kernel("the table of mounts comes from Linux")
  let log = test.temp_file(ctx, name: "umount-as-typed-log", contents: b"")?
  let dir = test.temp_dir(ctx, name: "umount-as-typed")?
  let root = fp"{dir}/root"
  root.symlink(to: p"/")
  let followed = run_storage(ctx, "umount", [f"{root}"], log)
  assert ! followed.success and "no Linux fake implementation" in followed.stderr, followed.stderr
  let result = run_storage(ctx, "umount", ["-c", f"{root}", f"{dir}/missing"], log)
  assert ! result.success
  assert diagnostics(result) == [f"{root}: not mounted.", f"{dir}/missing: not mounted."]
}

test test_storage_umount_lazy_and_force_keep_the_diagnostic_shape { |ctx|
  let dir = test.temp_dir(ctx, name: "umount-modes")?
  for flag in ["-l", "-f"] {
    let result = run_real(ctx, "umount", [flag, f"{dir}"])
    assert ! result.success
    assert diagnostics(result)[0].starts_with(f"{dir}: ")
    assert result.stdout == ""
  }
}

test test_storage_umount_refuses_unsupported_selections_before_acting { |ctx|
  let log = test.temp_file(ctx, name: "umount-refused-log", contents: b"")?
  let dir = test.temp_dir(ctx, name: "umount-refused")?
  for args in [["-a", "-l"], ["-a", "-f"], ["-a", f"{dir}"], ["-t", "ext4", f"{dir}"], [], ["--bogus", f"{dir}"]] {
    let result = run_storage(ctx, "umount", args, log)
    assert ! result.success
    assert result.stdout == ""
  }
  assert log.read_text()? == ""
}

test test_storage_umount_all_filters_by_type_through_the_fake { |ctx|
  let log = test.temp_file(ctx, name: "umount-all-log", contents: b"")?
  let result = run_storage(ctx, "umount", ["-a", "-t", "ext4,xfs"], log)
  assert result.success, result.stderr
  let recorded = log.read_text()?
  assert "\"op\":\"umount_all\"" in recorded
  assert "ext4" in recorded and "xfs" in recorded
}

# An empty image of SIZE with the table that sfdisk makes of INPUT.
proc partitioned(ctx: TestContext, name: Str, size: Int, input: Str, args: List[Str] = []) -> Path {
  let image = test.temp_file(ctx, name:, contents: b"")?
  image.truncate(size)
  let made = run_real(ctx, "sfdisk", [@args, f"{image}"], bytes.from_text(input))
  assert made.success and made.stdout == "", f"{input}: {made.stderr}"
  image
}

# The partition lines of a dump without the device, the spaces and the identifiers.
proc parts_of(ctx: TestContext, image: Path) -> List[Str] {
  let dump = run_real(ctx, "sfdisk", ["-d", f"{image}"])
  assert dump.success, dump.stderr
  collect {
    for line in dump.stdout.lines() {
      let found = rx"([0-9]+) : (.*)$".captures(line)
      yield f"{found[1]}:{rx",uuid=[^,]*".replace(found[2].replace(" ", with: ""), with: "")}" when !found.is_empty()
    }
  }
}

# What util-linux 2.39 made of the same input on a disk of 200 MiB.
test test_storage_sfdisk_places_what_a_line_leaves_out { |ctx|
  requires.linux_kernel("partition table operations require Linux primitives")
  let plain = "type=0FC63DAF-8483-4772-8E79-3D69D8477DE4"
  let cases = [
    {input: ",64M,c,*\n,,L", parts: ["1:start=2048,size=131072,type=c,bootable", "2:start=133120,size=276480,type=83"]},
    {input: ",10M\n,20M,S\n;", parts: ["1:start=2048,size=20480,type=83", "2:start=22528,size=40960,type=82", "3:start=63488,size=346112,type=83"]},
    {input: "2048 10M c", parts: ["1:start=2048,size=20480,type=c"]},
    {input: "size=10M, type=c, bootable\ntype=83", parts: ["1:start=2048,size=20480,type=c,bootable", "2:start=22528,size=387072,type=83"]},
    {input: "3000,5M", parts: ["1:start=3000,size=9288,type=83"]},
    {input: ",10MB\n,1000", parts: ["1:start=2048,size=20480,type=83", "2:start=22528,size=1000,type=83"]},
    {input: "50M,10M\n,20M\n,", parts: ["1:start=102400,size=20480,type=83", "2:start=2048,size=40960,type=83", "3:start=43008,size=59392,type=83"]},
    {input: "# a comment\n\n/dev/sda3 : size=5M\n/dev/sda1 : size=5M\nwrite\n,5M", parts: ["1:start=12288,size=10240,type=83", "3:start=2048,size=10240,type=83"]},
    {input: "label: gpt\n,10M,U\n,", parts: ["1:start=2048,size=20480,type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B", f"2:start=22528,size=385024,{plain}"]},
    {input: "label: gpt\n50M,10M\n,20M\n,", parts: [f"1:start=102400,size=20480,{plain}", f"2:start=122880,size=40960,{plain}", f"3:start=163840,size=243712,{plain}"]},
    {input: "label: gpt\nsize=10M,type=uefi,name=boot\nsize=+,type=linux,name=\"root fs\"", parts: ["1:start=2048,size=20480,type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B,name=\"boot\"", f"2:start=22528,size=385024,{plain},name=\"rootfs\""]},
    {input: "label: gpt\nsize=5M,attrs=\"LegacyBIOSBootable\"\nsize=5M,attrs=\"RequiredPartition GUID:63\"", parts: [f"1:start=2048,size=10240,{plain},attrs=\"LegacyBIOSBootable\"", f"2:start=12288,size=10240,{plain},attrs=\"RequiredPartitionGUID:63\""]},
  ]
  for index, case in cases {
    let image = partitioned(ctx, f"sfdisk-place-{index}.img", 209715200, case.input + "\n", ["-q"])
    assert parts_of(ctx, image) == case.parts, f"{case.input}: {parts_of(ctx, image).join("\n")}"
    # A dump makes the same table on another disk.
    let copy = test.temp_file(ctx, name: f"sfdisk-copy-{index}.img", contents: b"")?
    copy.truncate(209715200)
    let dump = run_real(ctx, "sfdisk", ["-d", f"{image}"]).stdout_bytes
    let copied = run_real(ctx, "sfdisk", [f"{copy}"], dump)
    assert copied.success, copied.stderr
    assert linux.partition_table(copy)? == linux.partition_table(image)?, case.input
  }
}

test test_storage_sfdisk_refuses_input_that_does_not_fit { |ctx|
  requires.linux_kernel("partition table operations require Linux primitives")
  for index, case in [
    {input: ",300M", error: "line 1: no free space for partition 1"},
    {input: ",10M\n,10M,nonsense", error: "line 2: nonsense: not a partition type of a dos table"},
    {input: ",+\n,10M", error: "line 2: no free space for partition 2"},
    {input: ",50%", error: "line 1: 50%: not a number of sectors or a size such as 64M"},
    {input: "2048,20M\n4096,1M", error: "line 2: partition 2 would overlap partition 1"},
    {input: "", error: "partition input is empty"},
  ] {
    let image = test.temp_file(ctx, name: f"sfdisk-bad-{index}.img", contents: b"")?
    image.truncate(209715200)
    let refused = run_real(ctx, "sfdisk", [f"{image}"], bytes.from_text(case.input + "\n"))
    assert ! refused.success and case.error in refused.stderr, f"{case.input}: {refused.stderr}"
    assert linux.partition_table(image)?.label == "none", case.input
  }
}

test test_storage_sfdisk_changes_one_partition { |ctx|
  requires.linux_kernel("partition table operations require Linux primitives")
  let cases = [
    {args: ["-N", "2"], input: ",+", second: "2:start=43008,size=366592,type=83"},
    {args: ["-N", "2"], input: ",+10M", second: "2:start=43008,size=81920,type=83"},
    {args: ["-N", "2"], input: ",-10M", second: "2:start=43008,size=40960,type=83"},
    {args: ["--partno", "2"], input: ",,swap", second: "2:start=43008,size=61440,type=82"},
  ]
  for index, case in cases {
    let image = partitioned(ctx, f"sfdisk-change-{index}.img", 209715200, "label-id: 0x11223344\n,20M,c,*\n,30M\n")
    let changed = run_real(ctx, "sfdisk", case.args.extend([f"{image}"]), bytes.from_text(case.input + "\n"))
    assert changed.success, changed.stderr
    assert parts_of(ctx, image) == ["1:start=2048,size=40960,type=c,bootable", case.second], case.input
    assert run_real(ctx, "sfdisk", ["--disk-id", f"{image}"]).stdout == "0x11223344\n"
  }
  let image = partitioned(ctx, "sfdisk-edit.img", 209715200, "label: gpt\n,20M,,\n,30M\n")
  let before = linux.partition_table(image)?
  assert run_real(ctx, "sfdisk", ["--append", f"{image}"], b",5M,swap\n").success
  assert [part.uuid for part in linux.partition_table(image)?.partitions][..2] == [part.uuid for part in before.partitions]
  assert run_real(ctx, "sfdisk", ["--part-label", f"{image}", "3", "spare, big"]).success
  assert run_real(ctx, "sfdisk", ["--part-label", f"{image}", "3"]).stdout == "spare, big\n"
  assert run_real(ctx, "sfdisk", ["--delete", f"{image}", "2"]).success
  assert [part.index for part in linux.partition_table(image)?.partitions] == [1, 3]
  let missing = run_real(ctx, "sfdisk", ["--delete", f"{image}", "2"])
  assert ! missing.success and "no partition 2" in missing.stderr
  assert run_real(ctx, "sfdisk", ["--delete", f"{image}"]).success
  let empty = linux.partition_table(image)?
  assert empty.label == "gpt" and empty.partitions.is_empty() and empty.id == before.id
}

test test_storage_errors_name_the_file { |ctx|
  requires.linux_kernel("the storage commands require Linux primitives")
  let dir = test.temp_dir(ctx, name: "storage-missing")?
  let missing = f"{dir}/missing"
  for case in [
    {tool: "swapon", args: [missing], status: 1, error: f"{missing}: No such file or directory\n"},
    {tool: "mkswap", args: [missing], status: 1, error: f"{missing}: No such file or directory\n"},
    {tool: "losetup", args: ["-d", missing, f"{missing}2"], status: 1, error: f"{missing}: No such file or directory\n{missing}2: No such file or directory\n"},
    {tool: "blockdev", args: ["--getsize64", missing], status: 1, error: f"{missing}: No such file or directory\n"},
    {tool: "fsfreeze", args: ["-f", missing], status: 1, error: f"{missing}: No such file or directory\n"},
    {tool: "mount", args: [missing, f"{dir}"], status: 32, error: f"{dir}: special device {missing} does not exist.\n"},
    {tool: "blkid", args: ["-o", "value", "-s", "TYPE", missing], status: 2, error: ""},
  ] {
    let failed = run_real(ctx, case.tool, case.args)
    # The test copies a script under a name with a number, which stands before the message.
    let error = rx"(?m)^[a-z]+(-[0-9]+)?: ".replace(failed.stderr, with: "")
    assert failed.status == case.status and error == case.error, f"{case.tool}: {failed.status} {failed.stderr}"
  }
}

test test_storage_letters_share_a_word_with_the_last_value { |ctx|
  requires.linux_kernel("findmnt reads the mounts of a Linux kernel")
  let apart = run_real(ctx, "findmnt", ["-n", "-o", "FSTYPE", "/proc"])
  assert apart.stdout == "proc\n", apart.stderr
  for args in [["-no", "FSTYPE", "/proc"], ["-noFSTYPE", "/proc"]] {
    let together = run_real(ctx, "findmnt", args)
    assert together.stdout == apart.stdout, together.stderr
  }
  let refused = run_real(ctx, "findmnt", ["-nZ", "/proc"])
  assert ! refused.success and "'-nZ' is not supported" in refused.stderr, refused.stderr
}

test test_storage_mount_takes_one_operand_from_fstab { |ctx|
  let fstab = test.temp_file(ctx, name: "mount-fstab", contents: b"# disks\n/dev/disk1 /data ext4 noatime,noauto 0 2\ntmpfs /with\\040blank tmpfs size=1M\n/data /bound none bind,ro 0 0\n/dev/disk1 none swap sw 0 0\n")?
  for case in [
    {args: ["/data"], source: "/dev/disk1", target: "/data", type: "ext4", options: "noatime,noauto"},
    {args: ["/data/"], source: "/dev/disk1", target: "/data", type: "ext4", options: "noatime,noauto"},
    {args: ["-r", "/dev/disk1"], source: "/dev/disk1", target: "/data", type: "ext4", options: "noatime,noauto,ro"},
    {args: ["-o", "size=2M", "/with blank"], source: "tmpfs", target: "/with blank", type: "tmpfs", options: "size=1M,size=2M"},
    {args: ["/bound"], source: "/data", target: "/bound", type: "none", options: "bind,ro"},
  ] {
    let log = test.temp_file(ctx, name: "mount-fstab-log", contents: b"")?
    let result = run_storage(ctx, "mount", ["-T", f"{fstab}", @case.args], log)
    assert result.success, result.stderr
    let entry = json.decode(log.read_lines()?[-1])?
    let seen = [json.get(entry, [key])?.require(Str)? for key in ["target", "fstype", "options"]]
    assert seen == [case.target, case.type, case.options], log.read_text()?
    assert f"\"source\":{json.encode([bytes.from_text(case.source).byte_at(at) for at in range(case.source.byte_len())])?}" in log.read_text()?
  }
  let log = test.temp_file(ctx, name: "mount-unknown-log", contents: b"")?
  let unknown = run_storage(ctx, "mount", ["-T", f"{fstab}", "/other"], log)
  assert ! unknown.success and log.read_text()? == ""
  assert diagnostics(unknown) == [f"/other: can't find in {fstab}."]
}

test test_storage_findmnt_shows_sizes_and_what_is_mounted_below { |ctx|
  requires.linux_kernel("findmnt reads the mounts of a Linux kernel")
  let free = run_real(ctx, "findmnt", ["-D"])
  assert free.success, free.stderr
  assert free.stdout.lines()[0].words().collect() == ["SOURCE", "FSTYPE", "SIZE", "USED", "AVAIL", "USE%", "TARGET"]
  assert ! (free.stdout.lines() |> any { |line| line.words().collect()[1] == "proc" })
  let root = run_real(ctx, "findmnt", ["-M", "/", "-bnro", "SIZE,USED,AVAIL,USE%"])
  let numbers = root.stdout.words().collect()
  assert numbers.len() == 4 and numbers[0] as Int >= numbers[1] as Int, root.stdout
  # Only /proc itself, or also what is mounted in it.
  let one = run_real(ctx, "findmnt", ["-no", "TARGET", "/proc"])
  assert "/proc" in one.stdout.lines() and "─" not in one.stdout, one.stdout
  let all = run_real(ctx, "findmnt", ["-Rrno", "TARGET", "/proc"])
  assert ! (all.stdout.lines() |> any { |line| ! line.starts_with("/proc") }), all.stdout
}

test test_storage_findmnt_draws_the_tree { |ctx|
  let dir = test.temp_dir(ctx, name: "findmnt-tree")?
  let root = fs.open_root(dir)?
  root.mkdir(p"proc/self", parents: true)
  root.write(p"proc/self/mountinfo", "1 0 0:1 / / rw - rootfs rootfs rw\n2 1 0:2 / /a rw - tmpfs t rw\n3 2 0:3 / /a/b rw - tmpfs t rw\n4 1 0:4 / /c rw - tmpfs t rw\n5 4 0:5 / /c/d rw - tmpfs t rw\n")
  let source = "use lib.storage\nproc main(...argv: List[Str]) { let root = fs.open_root(fp\"{argv[0]}\")?; defer root.close(); storage.findmnt_from_root(root, [\"-no\", \"TARGET\"]) }"
  for case in [
    {locale: "C.UTF-8", lines: ["/", "├─/a", "│ └─/a/b", "└─/c", "  └─/c/d"]},
    {locale: "C", lines: ["/", "|-/a", "| `-/a/b", "`-/c", "  `-/c/d"]},
  ] {
    let output = test.run_script(ctx, source, [f"{dir}"], {XSH_MODULE_PATH: ctx.core_dir, LC_ALL: case.locale}, b"", "findmnt")?
    assert [line.trim_end() for line in output.stdout.lines()] == case.lines, output.stdout + output.stderr
  }
}

test test_storage_lists_what_is_swapped_to { |ctx|
  requires.linux_kernel("swap areas are listed by a Linux kernel")
  let areas = p"/proc/swaps".read_lines()?[1..]
  let shown = run_real(ctx, "swapon", ["--show=NAME", "--noheadings"])
  assert shown.success, shown.stderr
  assert shown.stdout.lines().collect() == [area.words().collect()[0] for area in areas]
  let summary = run_real(ctx, "swapon", ["-s"])
  assert summary.stdout.lines()[0].words().collect() == ["Filename", "Type", "Size", "Used", "Priority"]
}
