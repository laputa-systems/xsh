use lean_toolchain
use stdlib.source_locks

const target = "x86_64-unknown-linux-gnu"
const good = "Lean (version 1.2.3, x86_64-unknown-linux-gnu, commit abc, Release)"

pure octal(value: Int, digits: Int) -> Str {
  var rest = value
  var text = ""
  for _ in range(digits) {
    text = f"{rest % 8}{text}"
    rest /= 8
  }
  f"{text}\0"
}

type Member = {name: Str, kind: Str, link: Str, mode: Int, text: Str}

# One ustar member. `archive.create` refuses to write the names these tests need.
proc member_bytes(member: Member) [error] -> Result[Bytes] {
  let data = bytes.from_text(member.text)
  let fields = [
    [member.name, "100"], [octal(member.mode, 7), "8"], [octal(0, 7), "8"], [octal(0, 7), "8"],
    [octal(data.len(), 11), "12"], [octal(0, 11), "12"], ["        ", "8"], [member.kind, "1"],
    [member.link, "100"], ["ustar\0", "6"], ["00", "2"],
  ]
  var used = 0
  let header = collect {
    for field in fields {
      let text = bytes.from_text(field[0])
      let width = field[1] as Int
      yield @[text, bytes.zero(width - text.len())?]
      used += width
    }
  }
  let blank = bytes.concat([@header, bytes.zero(512 - used)?])
  var checksum = 0
  for index in range(512) { checksum += blank.byte_at(index) ?? 0 }
  let sum = bytes.from_text(octal(checksum, 7))
  bytes.concat([blank[..148], sum, blank[156..], data, bytes.zero((512 - data.len() % 512) % 512)?])
}

# A zstd tar of `members` below `dir`.
proc release(dir: Path, members: List[Member]) [fs, error] -> Result[Path] {
  let tar = fp"{dir}/lean.tar"
  let packed = fp"{dir}/lean.tar.zst"
  packed.remove()
  tar.write(bytes.concat([@[member_bytes(member)? for member in members], bytes.zero(1024)?]))
  archive.compress(tar, packed, .Zstd)
  packed
}

pure toolchain(reported: Str) -> List[Member] {
  let lean = f"#!/bin/sh\necho '{reported}'\n"
  [
    {name: "lean-1.2.3-linux/bin/lean", kind: "0", link: "", mode: 0o755, text: lean},
    {name: "lean-1.2.3-linux/bin/lake", kind: "0", link: "", mode: 0o755, text: "#!/bin/sh\n"},
    {name: "lean-1.2.3-linux/lib/libz.so.1", kind: "0", link: "", mode: 0o644, text: "z"},
    {name: "lean-1.2.3-linux/lib/libz.so", kind: "2", link: "libz.so.1", mode: 0o777, text: ""},
  ]
}

pure entry() -> source_locks.Input {
  {name: target, version: "1.2.3", sha256: "", urls: [], size: 1, role: null, target: target, license: null, purpose: null, data: {}}
}

test test_repository_lock_pins_the_formal_toolchain_for_both_linux_targets {
  let pinned = p"formal/lean-toolchain".read_text()?
  for host in ["aarch64-unknown-linux-gnu", target] {
    let selected = lean_toolchain.select(p"formal/lean-sources.lock.json", pinned, host)?
    assert selected.urls.len() == 1
    assert selected.urls[0].starts_with(f"https://github.com/leanprover/lean4/releases/download/v{selected.version}/")
  }
  assert lean_toolchain.select(p"formal/lean-sources.lock.json", "leanprover/lean4:v1.2.3\n", target) is Err(_)
  assert lean_toolchain.select(p"formal/lean-sources.lock.json", pinned, "riscv64-unknown-linux-gnu") is Err(_)
}

test test_install_keeps_executable_bits_and_symlinks { |ctx|
  let root = test.temp_dir(ctx, name: "keep")?
  let dest = fp"{root}/lean"
  lean_toolchain.install(entry(), release(root, toolchain(good))?, dest)
  let lean = fp"{dest}/bin/lean"
  assert (run.text $lean).trim() == good
  assert fs.stat(fp"{dest}/lib/libz.so.1")?.mode % 0o1000 == 0o644
  assert fp"{dest}/lib/libz.so".readlink()? == p"libz.so.1"
}

test test_install_refuses_members_that_leave_the_destination { |ctx|
  let root = test.temp_dir(ctx, name: "escape")?
  for bad in [
    [{name: "../../evil", kind: "0", link: "", mode: 0o644, text: "bad"}],
    [{name: "lean-1.2.3-linux/../../../evil", kind: "0", link: "", mode: 0o644, text: "bad"}],
    [{name: "/lean-1.2.3-linux/evil", kind: "0", link: "", mode: 0o644, text: "bad"}],
    [{name: "lean-1.2.3-linux/out", kind: "2", link: "../../../evil", mode: 0o777, text: ""}],
    [{name: "lean-1.2.3-linux/out", kind: "2", link: "/etc", mode: 0o777, text: ""}],
    [{name: "lean-1.2.3-linux/out", kind: "1", link: "../../evil", mode: 0o644, text: ""}],
    [
      {name: "lean-1.2.3-linux/in", kind: "2", link: "lib", mode: 0o777, text: ""},
      {name: "lean-1.2.3-linux/in/through", kind: "0", link: "", mode: 0o644, text: "bad"},
    ],
  ] {
    let members: List[Member] = bad
    let packed = release(root, [@toolchain(good), @members])?
    let dest = fp"{root}/lean"
    assert lean_toolchain.install(entry(), packed, dest) is Err(ArchiveError.Unsafe {..}), members[0].name
    assert !dest.exists()?
    assert !fp"{root}/evil".exists()?
  }
}

test test_a_failed_install_leaves_no_toolchain { |ctx|
  let root = test.temp_dir(ctx, name: "failed")?
  let dest = fp"{root}/lean"
  let packed = release(root, toolchain(good))?
  let whole = packed.read_bytes()?
  for kept in [0, 40, whole.len() / 2, whole.len() - 1] {
    packed.write(whole[..kept])
    assert lean_toolchain.install(entry(), packed, dest) is Err(_)
    assert !dest.exists()?
  }
  for other in [good.replace("1.2.3", with: "1.2.30"), good.replace("x86_64", with: "aarch64")] {
    assert lean_toolchain.install(entry(), release(root, toolchain(other))?, dest) is Err(lean_toolchain.LeanToolchainError.Mismatch {..})
    assert !dest.exists()?
  }
  assert lean_toolchain.install(entry(), release(root, toolchain(good)[1..])?, dest) is Err(_)
  assert !dest.exists()?
  assert (fs.children(root)? |> where .kind == "dir" |> count()) == 0
}
