##! usr `tools/sync/sync_ownership.xsh` fingerprint shape: spool every header and body, then hash the spool.

error OwnershipError = Invalid

proc octal(mode: Int) -> Str {
  let digits = "01234567".split("")
  var n = mode.bit_and(4095)
  var text = digits[n % 8]
  while n >= 8 {
    n = n / 8
    text = digits[n % 8] + text
  }
  text
}

proc fingerprint_input(item: Path, label: Str, sparse: Bool, spool: Path, header: Path, offset: Int) -> Result[Int, Error] {
  let stat = fs.stat(item, follow_symlinks: false)?
  let mode = octal(stat.mode)
  let line = match stat.kind {
    "symlink" => f"L {label} {mode} {item.readlink()?}\n"
    "dir" => f"D {label} {mode}\n"
    "file" => f"F {label} {mode} {stat.size}\n"
    else => { return Err(OwnershipError.Invalid(f"unverifiable special file: {item}")) }
  }
  header.write(line)?
  let copied = bytes.copy_file(header, spool, dest_offset: offset, truncate: false)?
  var end = offset + copied.bytes
  if stat.kind == "dir" {
    for child in fs.children(item, ordered: true)? {
      end = fingerprint_input(child.path, f"{label}/{child.name}", sparse, spool, header, end)?
    }
  } else if stat.kind == "file" and !sparse {
    let body = bytes.copy_file(item, spool, dest_offset: end, truncate: false)?
    end += body.bytes
  }
  Ok(end)
}

cli main(item: Path, kind: Str, scratch: Path) {
  let spool = fp"{scratch}/fingerprint"
  spool.write("")?
  let _ = fingerprint_input(item, ".", kind == "S", spool, fp"{scratch}/header", 0)?
  let digest = hash.sha256(spool)?.hex()
  print $digest
}
