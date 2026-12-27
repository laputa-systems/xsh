##! Binary-safe operand reading shared by cat, tac, head, and tail.
##!
##! A `Source` is one input operand (`-` is standard input). Callers read it
##! with `read_chunk` until an empty chunk and report a failure by its errno:
##! `is_directory` marks the read error GNU words differently from an open
##! failure. Regular files and standard input are read in bounded chunks;
##! other non-seekable file operands are read whole.

use gnu
use operand_io

## The largest count GNU `head` and `tail` clamp an overflowing number to.
export const MAX_COUNT = 9223372036854775807

# Bound reads from unbounded device operands so consumers that must retain a
# whole input, such as tac, do not accumulate data indefinitely.
const DEVICE_LIMIT = 67108864

## `mode` is `stdin` (read incrementally), `file` (nonempty regular file,
## chunked and seekable), `device` (character or block device read in chunks),
## or `whole` (read in one call). `kind` is the file type nibble of `st_mode`
## (8 regular, 4 directory, 1 FIFO).
export type Source = {name: Str, path: Path, mode: Str, kind: Int, size: Int}

## Position, append flag, and file identity of a standard descriptor.
export type Fd = {pos: Int, append: Bool, ino: Int, dev: Int}

## PATH with its symlinks resolved. A shell names a pipe `/dev/fd/63`, and the
## link there leads to no path at all, so such a name stays as it is.
export proc followed(path: Path) [fs, error] -> Result[Path, Error] {
  let resolved = path.resolve()
  return resolved when resolved is Ok(_)

  let _ = fs.stat(path, follow_symlinks: true)?
  Ok(path)
}

## Open an operand: resolve symlinks and classify the file. A failure is the
## operating-system error of the missing, looping, unreachable, or unreadable name.
export proc open_source(name: Str) [fs, error] -> Result[Source, Error] {
  return Ok({name: name, path: p"/dev/stdin", mode: "stdin", kind: 0, size: 0}) when name == "-"

  source_of(name, followed(fp"{name}")?)
}

## Open an existing named pipe for writing only, which waits for its reader.
## `unix.open_fd` opens for reading as well, so nothing would wait, and what was
## written would be lost with the close when no reader had come yet.
export proc open_pipe_writer(path: Path) [process, error] -> Result[Int, Error] {
  let fd = unix.open_fd(p"/dev/null")?
  if let Err(failure) = unix.redirect_fd(fd, path, write: true) {
    unix.close_fd(fd)
    return Err(failure)
  }
  Ok(fd)
}

## Classify an already resolved path as `open_source` does. A regular file that
## cannot be opened is an operand error. A regular file whose stat size its
## contents do not reach is `whole`: sysfs attributes report a page, and chunked
## reads would start from that size and find no data.
export proc source_of(name: Str, target: Path) [fs, error] -> Result[Source, Error] {
  let entry = fs.stat(target, follow_symlinks: true)?
  let kind = entry.mode / 4096 % 16
  let reached = if kind == 8 { size_is_reached(target, entry.size)? } else { true }
  let mode = if kind == 8 and reached and entry.size > 0 {
    "file"
  } else if kind == 2 or kind == 6 {
    "device"
  } else {
    "whole"
  }

  Ok({name: name, path: target, mode: mode, kind: kind, size: entry.size})
}

# Whether the last byte at the stat size can be read; an empty file reads zero
# bytes at offset 0. A short read reports a size the file does not have. Other
# failures, such as an unreadable file, are the operand's error and are returned.
# Only regular files are probed, since opening a FIFO for reading can block.
proc size_is_reached(target: Path, size: Int) [fs, error] -> Result[Bool, Error] {
  let offset = if size > 0 { size - 1 } else { 0 }
  let count = if size > 0 { 1 } else { 0 }

  match bytes.read_at(target, offset, count) {
    Ok(_) => Ok(true)
    Err(failure) => if failure.message.find("failed to fill") != null { Ok(false) } else { Err(failure) }
  }
}

## The bytes of `source` from `offset`, at most `count` for chunked sources
## and everything for the others. An empty result is the end of the input.
export proc read_chunk(source: Source, offset: Int, count = operand_io.CHUNK) [fs, error, io] -> Result[Bytes, Error] {
  return io.stdin_read(count) when source.mode == "stdin"

  if source.mode == "whole" {
    return if offset == 0 { source.path.read_bytes() } else { Ok(b"") }
  }

  if source.mode == "file" {
    return Ok(b"") when offset >= source.size

    let left = source.size - offset

    # A regular file can report a stat size larger than the bytes it yields (sysfs
    # attributes report 4096), so the full-count read fails near its real end. The
    # file is then read to its end and sliced, as a read(2) loop would see it.
    match bytes.read_at(source.path, offset, if left < count { left } else { count }) {
      Ok(data) => return Ok(data)
      Err(failure) => return Err(failure) when failure.message.find("failed to fill") == null
    }

    let whole = source.path.read_bytes()?

    return Ok(if offset >= whole.len() { b"" } else { whole[offset..] })
  }

  if offset >= DEVICE_LIMIT {
    fail "input is unbounded and stdout is not flushed incrementally"
  }

  return read_block_device(source.path, offset, count) when source.kind == 6

  match bytes.read_at(source.path, 0, count) {
    Ok(data) => Ok(data)
    Err(failure) => if failure.message.find("failed to fill") != null { Ok(b"") } else { Err(failure) }
  }
}

# A read that runs past the end of a block device fails as a whole, so shorter
# reads collect what is left before the end.
proc read_block_device(path: Path, offset: Int, count: Int) [fs, error] -> Result[Bytes, Error] {
  var done = 0
  var want = count

  let parts = collect {
    while want > 0 and done < count {
      match bytes.read_at(path, offset + done, want) {
        Ok(data) => {
          yield data
          done += want
        }
        Err(failure) => {
          return Err(failure) when failure.message.find("failed to fill") == null
          want = want / 2
        }
      }
    }
  }

  Ok(bytes.concat(parts))
}

## An input that is taken in whole records, ended by the byte `mark`, as they
## come. `held` is the start of a record whose end has not been read yet.
export type Feed = {source: Source, offset: Int, held: List[Bytes], mark: Int}

## The records that one step brought, and whether the input is at its end.
export type Fed = {feed: Feed, data: Bytes, ended: Bool}

## Opens an operand by its bytes for `next_records`; `-` is standard input.
export proc open_feed(name: Bytes, mark = 10) [fs, error] -> Result[Feed, Error] {
  let source = if name == b"-" { open_source("-")? } else { source_of("", followed(name as Path)?)? }
  Ok({source: source, offset: 0, held: [], mark: mark})
}

## Waits for whole records and returns all that are there, up to about one
## chunk, so that what a pipe brings is passed on while the pipe stays open.
## The last step returns the record without its end, if there is one.
export proc next_records(feed: Feed) [fs, error, io] -> Result[Fed, Error] {
  var held = feed.held
  var offset = feed.offset
  loop {
    let chunk = read_chunk(feed.source, offset)?
    if chunk.is_empty() { return Ok({feed: {...feed, offset: offset, held: []}, data: bytes.concat(held), ended: true}) }
    offset += chunk.len()
    var end = chunk.len()
    while end > 0 and chunk.byte_at(end - 1) != feed.mark { end -= 1 }
    if end > 0 {
      let rest = if end < chunk.len() { [chunk[end..]] } else { [] }
      return Ok({feed: {...feed, offset: offset, held: rest}, data: bytes.concat([@held, chunk[..end]]), ended: false})
    }
    held += [chunk]
  }
}

## Whether a read failed because the operand is a directory.
export pure is_directory(failure: Error) -> Bool {
  gnu.errno(failure) == 21
}

proc fd_info(fd: Int) [fs, error, process] -> Result[Fd] {
  let info = unix.fd_info(fd)?
  let pos = unix.seek_fd(fd, 0, whence: "current")?
  Ok({pos: pos, append: "append" in info.flags, ino: info.ino, dev: info.dev})
}

## The byte offset of standard input, which each read advances. It is only
## meaningful when `standard_file(0)` is not empty.
export proc stdin_offset() [fs, error, process] -> Result[Int, Error] {
  let info = fd_info(0)?

  Ok(info.pos)
}

## GNU `cat` refuses to copy a nonempty regular file onto itself when reading
## would reach bytes the output wrote: the input offset is not past the output
## offset (or, for an appending output, not at the end of the file). Both
## offsets come from the descriptors; a file operand starts at offset 0 and
## `written` counts the bytes buffered for output so far. `out` is
## `standard_file(1)`.
export proc is_unsafe_overwrite(source: Source, out: Str, written: Int) [fs, error, process] -> Result[Bool, Error] {
  return Ok(false) when out == "" or (source.mode != "file" and source.mode != "stdin")

  guard let output = fd_info(1) else {
    return Ok(false)
  }

  let size = fs.stat(fp"{out}", follow_symlinks: true)?.size
  var position = 0

  if source.mode == "stdin" {
    guard let input = fd_info(0) else {
      return Ok(false)
    }

    return Ok(false) when input.ino != output.ino or input.dev != output.dev or size == 0

    position = input.pos
  } else {
    let input = fs.stat(source.path, follow_symlinks: true)?
    return Ok(false) when input.ino != output.ino or input.dev != output.dev or source.size == 0
  }

  Ok(if output.append { position < size } else { position < output.pos + written })
}

## Parse an unsigned count with a GNU size suffix (`b`, `K`, `KiB`, `kB`, `M`,
## ..., `Q`); an overflowing value clamps to `MAX_COUNT`. Returns null for
## text that is not a count.
export pure parse_count(text: Str) -> Int? {
  let parts = rx"\A([0-9]*)([^\n]*)\z".captures(text)
  return null when parts.is_empty()
  let digits = parts[1]
  let suffix = parts[2]

  return null when digits == "" and suffix == ""

  let number = if digits == "" { 1 } else if digits.byte_len() > 18 { MAX_COUNT } else { digits.parse_int() ?? 0 }
  var factor = 1

  if suffix == "b" {
    factor = 512
  } else if suffix != "" {
    let lead = suffix[0..1]
    let rest = suffix[1..]
    let known = lead in ["K", "k", "M", "m", "G", "T", "P", "E", "Z", "Y", "R", "Q"] and rest in ["", "iB", "B", "D"]

    return null when ! known

    let exponent = ("KMGTPEZYRQ".find(lead.upper()) ?? 0) + 1
    let base = if rest == "B" or rest == "D" { 1000 } else { 1024 }

    return MAX_COUNT when number > 0 and exponent > 6

    for _ in range(exponent) {
      factor *= base
    }
  }

  return MAX_COUNT when number > MAX_COUNT / factor

  number * factor
}

## Offsets just past each line separator in `data`: newline by default, NUL
## with `zero`. `lines()` drops the CR of a CRLF, so a newline is recognized
## from the bytes after each line.
export pure line_ends(data: Bytes, zero: Bool) -> List[Int] {
  var ends = []

  if zero {
    for index in range(data.len()) {
      if data.byte_at(index) == 0 {
        ends += [index + 1]
      }
    }

    return ends
  }

  var position = 0

  for item in data.lines() {
    let end = position + item.len()
    let after = data.byte_at(end) ?? -1
    let crlf = after == 13 and (data.byte_at(end + 1) ?? -1) == 10

    if after == 10 or crlf {
      ends += [if crlf { end + 2 } else { end + 1 }]
    }

    position = end + (if crlf { 2 } else { 1 })
  }

  ends
}

## Drop GNU's undocumented `---presume-input-pipe` (it only selects the
## algorithm for seekable input, never the result); the cli grammar cannot
## declare an option name that starts with a dash.
export pure without_presume_pipe(argv: List[Str]) -> List[Str] {
  var options = true

  let kept: List[Str] = collect {
    for item in argv {
      if item == "--" {
        options = false
      }

      yield item unless options and item == "---presume-input-pipe"
    }
  }

  kept
}
