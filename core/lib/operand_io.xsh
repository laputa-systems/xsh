##! Shared operand I/O primitives.

## The size of one chunked read.
export const CHUNK = 65536

## The descriptor path of standard input (0) or output (1) when it is a regular
## file, else "".
export proc standard_file(fd: Int) [fs, error] -> Str {
  let target = fp"/dev/fd/{fd}"
  guard let entry = fs.stat(target, follow_symlinks: true) else {
    return ""
  }

  return "" when entry.kind != "file"

  target.display()
}
