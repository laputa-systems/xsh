##! Shared operand I/O primitives.

## The size of one chunked read.
export const CHUNK = 65536

## The descriptor path of standard input (0) or output (1) when it is a regular
## file, else "". The type comes from fstat on the descriptor: on macOS,
## stat("/dev/fd/N") can fail with EBADF under load while fstat(N) succeeds.
export proc standard_file(fd: Int) [fs, error, process] -> Str {
  guard let entry = unix.fd_info(fd) else {
    return ""
  }

  return "" when entry.kind != "file"

  fp"/dev/fd/{fd}".display()
}
