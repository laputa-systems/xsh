##! Reads what a program wrote to a terminal.

# The kernel hands a terminal's output over in pieces, and the last of them can arrive after the writer has ended.
const QUIET_MS = 200

## The text that a program, which has ended, left at the terminal whose other end is `master`, with plain line ends. It is over once nothing more
## arrives. Hold a replica open meanwhile, because macOS drops the unread output with the last one.
export proc text_left(master: Int) [net, process, error] -> Result[Str, Error] {
  var captured = b""
  while "readable" in unix.poll_fd(master, ["readable"], timeout_ms: QUIET_MS)? {
    captured = bytes.concat([captured, unix.read_fd(master, 8192)?])
  }
  Ok(captured.utf8()?.replace("\r\n", with: "\n"))
}
