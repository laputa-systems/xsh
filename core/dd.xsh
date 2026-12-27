#!/bin/xsh
use lib.bytes_enc_dd as charset
use lib.gnu
use lib.monotonic
use lib.textio_a1 as tio

type Options = {input: Path?, output: Path?, ibs: Int, obs: Int, cbs: Int, count: Int, skip: Int, seek: Int, count_bytes: Bool, skip_bytes: Bool, seek_bytes: Bool, conv: List[Str], status: Str, fullblock: Bool, input_directory: Bool, bs: Int, input_flags: List[Str], output_flags: List[Str], input_nocache: Bool, output_nocache: Bool}
type BlockOutput = {data: Bytes, padding: Int, pad_byte: Int}
type Converted = {data: Bytes, blocks: List[BlockOutput], truncated: Int}

# XSH allocates each transfer buffer eagerly, so a block size above this bound is
# refused before the copy starts. It is the largest size the reference host gives
# GNU dd a buffer for, and larger sizes end in the runtime's allocation failure.
const BUFFER_LIMIT = 68719476736

# O_DIRECT transfers whole sectors, so a transfer's partial last sector goes
# through a descriptor opened without the flag, the way GNU dd drops it for
# that one write.
const DIRECT_SECTOR = 512

# How much one call copies when there is progress to show between them.
const PROGRESS_CHUNK = 67108864

pure amount(text: Str) -> Int? {
  let factors = text.split("x")
  var result = 1
  for factor in factors {
    let bytes_suffix = factor.ends_with("B") and rx"^[0-9]+B$".matches(factor)
    let raw = if bytes_suffix { factor.byte_slice(0, factor.byte_len() - 1) } else { factor }
    let number = if raw.ends_with("w") { (raw.byte_slice(0, raw.byte_len() - 1).parse_int() ?? -1) * 2 } else if raw.ends_with("c") { raw.byte_slice(0, raw.byte_len() - 1).parse_int() ?? -1 } else { tio.parse_count(raw) ?? -1 }
    return null when number < 0 or (number > 0 and result > 9223372036854775807 / number)
    result *= number
  }
  result
}

proc rich_diagnostics_enabled() [env, process] -> Bool {
  let requested = env.get_or("UUTILS_DIAG", "") ?? ""
  return true when requested == "always"
  return false when requested == "never"
  unix.isatty(2)
}

## Reconstruct the operand location because dd parses each KEY=VALUE argument directly.
proc render_operand_error(argv: List[Bytes], arg_index: Int, message: Str, span_start: Int, span_length: Int, label: Str?, help: Str, usage: Bool, status: Int) [env, process, error] {
  guard rich_diagnostics_enabled() else {
    gnu.error(message)
    if usage { gnu.try_help() }
    exit status
  }

  gnu.error(message)
  let program = gnu.prog()
  let command = [program].extend([argument.utf8() ?? gnu.quote_bytes(argument) for argument in argv]).join(" ")
  var column = program.byte_len() + 1
  for index in range(arg_index) { column += argv[index].len() + 1 }
  column += span_start
  let marker = if label == null { ["─" for _ in range(span_length)].join("") } else { "─┬" }
  let spacing = [" " for _ in range(column)].join("")
  eprint f"   ╭─[ {program}:1:{column + 1} ]"
  eprint "   │"
  eprint f" 1 │ {command}"
  eprint f"   │ {spacing}{marker}"
  if let note = label {
    eprint f"   │ {spacing} ╰─ {note}"
  } else {
    eprint "   │"
  }
  if help != "" { eprint f"   │ Help: {help}" }
  eprint "───╯"
  if usage { gnu.try_help() }
  exit status
}

# The shared count parser clamps a decimal that overflows Int to the largest Int.
# Block sizes can be one less than that, so a plain decimal is read again exactly.
pure exact_plain_decimal(text: Str, clamped: Int) -> Int {
  return clamped when clamped != 9223372036854775807 or ! rx"^[0-9]+$".matches(text)
  text.parse_int() ?? clamped
}

pure assignment_separator(arg: Bytes) -> Int? {
  for at in range(arg.len()) { return at when arg.byte_at(at) == 61 }
  null
}

proc parse(argv: List[Bytes]) [process, env, io, error] -> Options {
  var opts: Options = Options(input: null, output: null, ibs: 512, obs: 512, cbs: 0, count: -1, skip: 0, seek: 0, count_bytes: false, skip_bytes: false, seek_bytes: false, conv: [], status: "default", fullblock: false, input_directory: false, bs: 0, input_flags: [], output_flags: [], input_nocache: false, output_nocache: false)
  for arg_index in range(argv.len()) {
    let raw_arg = argv[arg_index]
    continue when arg_index == 0 and raw_arg == b"--"
    let separator = assignment_separator(raw_arg)
    let byte_key = if let at = separator { raw_arg[0..at].utf8() ?? "" } else { "" }
    if let at = separator {
      if byte_key in ["if", "of"] {
        let value = raw_arg[at + 1..]
        let operand_path: Path? = if value == b"-" { null } else { value as Path }
        opts = if byte_key == "if" { {...opts, input: operand_path} } else { {...opts, output: operand_path} }
        continue
      }
    }
    guard let arg = raw_arg.utf8() else {
      render_operand_error(argv, arg_index, f"invalid UTF-8 in operand: {gnu.quote_bytes(raw_arg)}", 0, raw_arg.len(), null, "file names may contain arbitrary bytes", false, 1)
      exit 1
    }
    let parts = arg.split("=")
    if parts.len() < 2 { render_operand_error(argv, arg_index, f"unrecognized operand {gnu.quote(arg)}", 0, arg.byte_len(), null, "an operand is KEY=VALUE, as in if=file bs=4k count=10", true, 1) }
    let key = parts[0]
    let text = arg.byte_slice(key.byte_len() + 1)
    if key in ["ibs", "obs", "bs", "cbs", "count", "skip", "seek", "iseek", "oseek"] {
      let factors = text.split("x")
      for index in range(factors.len() - 1) {
        if factors[index] == "0" { gnu.error("warning: '0x' is a zero multiplier; use '00x' if that is intended"); break }
      }
      let number_start = key.byte_len() + 1
      let number_help = "a number may be followed by a multiplier: c, w, b, then K, M, G and so on for 1024, kB, MB, GB for 1000"
      guard let clamped = amount(text) else { render_operand_error(argv, arg_index, f"invalid number: {gnu.quote(text)}", number_start, text.byte_len(), null, number_help, false, 1); exit 1 }
      let n = if key in ["ibs", "obs", "bs"] { exact_plain_decimal(text, clamped) } else { clamped }
      # amount() clamps an overflowing count to the largest Int, so only text that is
      # not exactly that value is an overflow. Block sizes stop one short of it, as
      # GNU bounds them below SSIZE_MAX, so the exact value is an overflow for them.
      if n == 9223372036854775807 and (key in ["ibs", "obs", "bs"] or ! rx"^9223372036854775807$".matches(text)) { render_operand_error(argv, arg_index, f"invalid number: {gnu.quote(text)}: Value too large for defined data type", number_start, text.byte_len(), null, number_help, false, 1) }
      if n == 0 and key in ["ibs", "obs", "bs", "cbs"] { render_operand_error(argv, arg_index, f"invalid number: {gnu.quote(text)}", number_start, text.byte_len(), null, number_help, false, 1) }
      let byte_count = ! [factor for factor in text.split("x") if rx"^[0-9]+B$".matches(factor)].is_empty()
      if key == "bs" { opts = {...opts, ibs: n, obs: n, bs: n} } else if key == "ibs" { opts = {...opts, ibs: n} } else if key == "obs" { opts = {...opts, obs: n} } else if key == "cbs" { opts = {...opts, cbs: n} } else if key == "count" { opts = {...opts, count: n, count_bytes: byte_count} } else if key in ["skip", "iseek"] { opts = {...opts, skip: n, skip_bytes: byte_count} } else { opts = {...opts, seek: n, seek_bytes: byte_count} }
    } else if key == "status" {
      if ! (text in ["none", "noxfer", "progress"]) { gnu.usage_error(f"invalid status level: {gnu.quote(text)}") }
      opts = {...opts, status: text}
    } else if key in ["conv", "iflag", "oflag"] {
      for flag in text.split(",") {
        if key == "conv" {
          if flag in ["lcase", "ucase", "swab", "sync", "block", "unblock", "notrunc", "nocreat", "ascii", "ebcdic", "ibm", "sparse", "excl", "fdatasync", "fsync"] { opts = {...opts, conv: opts.conv.extend([flag])} } else if flag == "noerror" { gnu.usage_error(f"unsupported conversion {gnu.quote(flag)}: native descriptor support required") } else {
            var start = key.byte_len() + 1
            for list_flag in text.split(",") {
              break when list_flag == flag
              start += list_flag.byte_len() + 1
            }
            render_operand_error(argv, arg_index, f"invalid conversion: {gnu.quote(flag)}", start, flag.byte_len(), "not a known conversion", "conv= is one of ascii, ebcdic, ibm, lcase, ucase, block, unblock, swab, sync, noerror, sparse, excl, nocreat, notrunc, fdatasync or fsync", true, 1)
          }
        } else {
          if key in ["iflag", "oflag"] and flag == "count_bytes" { opts = {...opts, count_bytes: true} } else if key == "iflag" and flag == "skip_bytes" { opts = {...opts, skip_bytes: true} } else if key == "iflag" and flag == "fullblock" { opts = {...opts, fullblock: true} } else if key == "iflag" and flag == "directory" { opts = {...opts, input_directory: true} } else if key == "oflag" and flag == "seek_bytes" { opts = {...opts, seek_bytes: true} } else if key == "oflag" and flag == "append" { opts = {...opts, output_flags: opts.output_flags.extend([flag])} } else if flag in ["direct", "noatime", "dsync", "sync", "nofollow"] { opts = if key == "iflag" { {...opts, input_flags: opts.input_flags.extend([flag])} } else { {...opts, output_flags: opts.output_flags.extend([flag])} } } else if flag == "nocache" { opts = if key == "iflag" { {...opts, input_nocache: true} } else { {...opts, output_nocache: true} } } else if flag in ["directory", "append", "nonblock", "nolinks", "cio", "text", "binary", "excl"] { gnu.usage_error(f"unsupported {key} {gnu.quote(flag)}: native descriptor support required") } else {
            var start = key.byte_len() + 1
            for list_flag in text.split(",") {
              break when list_flag == flag
              start += list_flag.byte_len() + 1
            }
            let direction = if key == "iflag" { "input" } else { "output" }
            let label = if key == "iflag" { "not a known input flag" } else { "not a known output flag" }
            let help = if key == "iflag" { "iflag= is one of direct, directory, dsync, sync, nocache, nonblock, noatime, noctty, nofollow, fullblock, count_bytes or skip_bytes" } else { "oflag= is one of direct, directory, dsync, sync, nocache, nonblock, noatime, noctty, nofollow, append or seek_bytes" }
            render_operand_error(argv, arg_index, f"invalid {direction} flag: {gnu.quote(flag)}", start, flag.byte_len(), label, help, true, 1)
          }
        }
      }
    } else { render_operand_error(argv, arg_index, f"unrecognized operand {gnu.quote(arg)}", 0, key.byte_len(), null, "an operand is KEY=VALUE, as in if=file bs=4k count=10", true, 1) }
  }
  if "lcase" in opts.conv and "ucase" in opts.conv { gnu.usage_error("cannot combine lcase and ucase") }
  if "block" in opts.conv and "unblock" in opts.conv { gnu.usage_error("cannot combine block and unblock") }
  if "direct" in opts.output_flags and ("block" in opts.conv or "unblock" in opts.conv) { gnu.usage_error("oflag=direct cannot be combined with conv=block or conv=unblock") }
  if ("block" in opts.conv or "unblock" in opts.conv) and opts.cbs == 0 { gnu.usage_error("conversion block size must be specified") }
  let sets = [name for name in opts.conv if name in ["ascii", "ebcdic", "ibm"]]
  if sets.len() > 1 { gnu.usage_error("cannot combine any two of {ascii,ebcdic,ibm}") }
  if "excl" in opts.conv and "nocreat" in opts.conv { gnu.usage_error("cannot combine excl and nocreat") }
  if opts.cbs > 0 and "ascii" in opts.conv and ! ("block" in opts.conv or "unblock" in opts.conv) { opts = {...opts, conv: opts.conv.extend(["unblock"])} }
  if opts.cbs > 0 and ("ebcdic" in opts.conv or "ibm" in opts.conv) and ! ("block" in opts.conv or "unblock" in opts.conv) { opts = {...opts, conv: opts.conv.extend(["block"])} }
  if opts.bs > 0 { opts = {...opts, ibs: opts.bs, obs: opts.bs} }
  opts
}

# Keep dd's path operands byte-native while matching textio's source classification.
proc open_dd_source(source_path: Path) [fs, error] -> Result[tio.Source] {
  let target = tio.followed(source_path)?
  let entry = fs.stat(target, follow_symlinks: true)?
  let kind = entry.mode / 4096 % 16
  let mode = if kind == 8 and entry.size > 0 { "file" } else if kind == 2 or kind == 6 { "device" } else { "whole" }
  Ok({name: target.display(), path: target, mode: mode, kind: kind, size: entry.size})
}

proc quoted_path(file_path: Path) [env] -> Str {
  gnu.quote_bytes(file_path.bytes())
}

pure encode_charset(data: Bytes, opts: Options) -> Result[Bytes] {
  return Ok(data) when ! ("ebcdic" in opts.conv or "ibm" in opts.conv)
  let direction = if "ibm" in opts.conv { "ibm" } else { "ebcdic" }
  bytes.from_ints([charset.character(data.byte_at(i) ?? 0, direction) for i in range(data.len())])
}

pure transform(records: List[Bytes], opts: Options, latin1: Bool) -> Result[Converted] {
  let pieces = collect {
    for block in records {
      var values = [block.byte_at(i) ?? 0 for i in range(block.len())]
      if "sync" in opts.conv and block.len() < opts.ibs {
        values += [if "block" in opts.conv or "unblock" in opts.conv { 32 } else { 0 } for _ in range(opts.ibs - block.len())]
      }
      if "swab" in opts.conv {
        for pair in range(values.len() / 2) {
          let first = values[pair * 2]
          values[pair * 2] = values[pair * 2 + 1]
          values[pair * 2 + 1] = first
        }
      }
      if "ascii" in opts.conv { values = [charset.character(value, "ascii") for value in values] }
      if "lcase" in opts.conv { values = [if (value >= 65 and value <= 90) or (latin1 and ((value >= 192 and value <= 214) or (value >= 216 and value <= 222))) { value + 32 } else { value } for value in values] }
      if "ucase" in opts.conv { values = [if (value >= 97 and value <= 122) or (latin1 and ((value >= 224 and value <= 246) or (value >= 248 and value <= 254))) { value - 32 } else { value } for value in values] }
      yield bytes.from_ints(values)?
    }
  }
  let mapped = bytes.concat(pieces)
  if "block" in opts.conv {
    var truncated = 0
    var start = 0
    let block_outputs: List[BlockOutput] = collect {
      for at in range(mapped.len() + 1) {
        if at == mapped.len() or mapped.byte_at(at) == 10 {
          break when at == mapped.len() and start == at
          let length = at - start
          if length > opts.cbs { truncated += 1 }
          let width = if length < opts.cbs { length } else { opts.cbs }
          let data = encode_charset(mapped[start..start + width], opts)?
          let pad_byte = if "ebcdic" in opts.conv or "ibm" in opts.conv { charset.character(32, if "ibm" in opts.conv { "ibm" } else { "ebcdic" }) } else { 32 }
          yield {data: data, padding: opts.cbs - width, pad_byte: pad_byte}
          start = at + 1
        }
      }
    }
    return Ok({data: b"", blocks: block_outputs, truncated: truncated})
  }
  if "unblock" in opts.conv {
    let out = collect {
      for block in mapped.chunks(opts.cbs) {
        var end = block.len()
        while end > 0 and block.byte_at(end - 1) == 32 { end -= 1 }
        yield @[block[0..end], b"\n"]
      }
    }
    return Ok({data: encode_charset(bytes.concat(out), opts)?, blocks: [], truncated: 0})
  }
  Ok({data: encode_charset(mapped, opts)?, blocks: [], truncated: 0})
}

# A buffer size in GNU's allocation-failure form: binary units, one decimal place
# below ten units, rounded to nearest with ties to even. VALUE is at least one
# kibibyte; the carry from a rounded 1023.x unit moves into the next unit.
pure buffer_size(value: Int) -> Str {
  let letters = ["", "K", "M", "G", "T", "P", "E"]
  var exponent = 0
  var unit = 1
  while exponent < 6 and value >= unit * 1024 {
    unit *= 1024
    exponent += 1
  }
  var whole = value / unit
  let rest = value % unit
  if whole >= 10 {
    if rest * 2 > unit or (rest * 2 == unit and whole % 2 == 1) { whole += 1 }
    return f"1.0 {letters[exponent + 1]}iB" when whole == 1024 and exponent < 6
    return f"{whole} {letters[exponent]}iB"
  }
  let half = unit / 2
  let scaled = rest * 5
  var tenths = scaled / half
  let left = scaled % half
  if left * 2 > half or (left * 2 == half and tenths % 2 == 1) { tenths += 1 }
  if tenths == 10 {
    tenths = 0
    whole += 1
  }
  return f"{whole} {letters[exponent]}iB" when whole >= 10
  f"{whole}.{tenths} {letters[exponent]}iB"
}

pure human_size(size: Int, base: Int, binary: Bool) -> Str {
  var power = 1
  var exponent = 0
  while exponent < 6 and size / power >= base { power *= base; exponent += 1 }
  return f"{size} B" when exponent == 0
  let whole = size / power
  let suffix = ["", "k", "M", "G", "T", "P", "E"][exponent]
  let unit = if binary { (if exponent == 1 { "K" } else { suffix }) + "iB" } else { suffix + "B" }
  let tenth = (size % power * 10 + power / 2) / power
  return f"{whole + tenth / 10}.{tenth % 10} {unit}" when whole < 10
  f"{whole + (if size % power >= power / 2 { 1 } else { 0 })} {unit}"
}

type WriteOutcome = {written: Int, failure: Str?}
type Copied = {complete: Int, partial: Int, written: Int, failure: Str?, discard_failed: Bool, progress: Progress}

# How far status=progress has got: when it last wrote, in seconds since the start, and how wide its line was.
type Progress = {seconds: Int, width: Int}

proc write_fd_all(fd: Int, data: Bytes) [process, net] -> WriteOutcome {
  var offset = 0
  while offset < data.len() {
    guard let written = unix.write_fd(fd, data[offset..]) else { |failure|
      return {written: offset, failure: gnu.strerror(failure)}
    }
    return {written: offset, failure: "descriptor write made no progress"} when written == 0
    offset += written
  }
  {written: offset, failure: null}
}

# A byte loop here costs seconds per MiB of sparse input, so count the zero
# prefix natively instead.
pure all_zero(data: Bytes) -> Result[Bool] {
  Ok(bytes.repeat_prefix_count(data, b"\0")? == data.len())
}

proc write_output_chunk(fd: Int, data: Bytes, offset: Int, sparse: Bool) [error, process, net] -> Result[WriteOutcome] {
  return Ok({written: data.len(), failure: null}) when sparse and all_zero(data)
  if sparse { let _ = unix.seek_fd(fd, offset)? }
  Ok(write_fd_all(fd, data))
}

proc write_path_chunk(dest: Path, offset: Int, data: Bytes, create: Bool) [fs, process] -> WriteOutcome {
  guard let written = bytes.write_at(dest, offset, data, create:) else { |failure|
    return {written: 0, failure: gnu.strerror(failure)}
  }
  return {written: written, failure: "short file write"} when written < data.len()
  {written: written, failure: null}
}

# Seeking the inherited descriptor preserves existing output bytes and lets the
# kernel reject pipes before any input record is consumed.
proc prepare_stdout_seek(offset: Int) [process] -> Result[Int] {
  return Ok(0) when offset == 0
  unix.seek_fd(1, offset, whence: "current")
}

proc seek_output_fifo(dest: Path, offset: Int, block_size: Int) [fs, process, net, error] {
  let fd = unix.open_fd(dest, nonblock: false)?
  var discarded = 0
  while discarded < offset {
    let width = if offset - discarded < block_size { offset - discarded } else { block_size }
    let block = unix.read_fd(fd, width)?
    break when block.is_empty()
    discarded += block.len()
  }
  unix.close_fd(fd)
  Ok()
}

## iflag=nocache and oflag=nocache drop the file's pages from the cache once
## the transfer is done (an advice length of zero means to the end of the
## file). A failure is reported and fails the run, but the transfer stands.
## Standard streams are advised through their descriptors, a named file
## through a descriptor opened for the purpose. A character device such as
## /dev/null holds no cache and is not a failure, except as standard input,
## which dd requires to be a seekable file.
proc discard_cache(target: Path?, standard_fd: Int, label: Str) [fs, process, env] -> Bool {
  let inspected: Path? = if let file = target { file } else if standard_fd == 1 { fp"/dev/stdout" } else { null }
  if let device = inspected {
    if let Ok(info) = device.metadata() {
      return false when info.mode / 4096 % 16 == 2
    }
  }
  var fd = standard_fd
  var opened = false
  if let file = target {
    match unix.open_fd(file, nonblock: true) {
      Ok(handle) => { fd = handle; opened = true }
      Err(failure) => {
        gnu.error(f"failed to discard cache for: {quoted_path(file)}: {gnu.strerror(failure)}")
        return true
      }
    }
  }
  let advised = unix.fadvise(fd, 0, 0, "dontneed")
  if opened { let _ = unix.close_fd(fd) }
  if let Err(failure) = advised {
    gnu.error(f"failed to discard cache for: {label}: {gnu.strerror(failure)}")
    return true
  }
  false
}

proc discard_caches(opts: Options) [fs, process, env] -> Bool {
  var failed = false
  if opts.input_nocache {
    let label = if let input = opts.input { quoted_path(input) } else { gnu.quote("standard input") }
    if discard_cache(opts.input, 0, label) { failed = true }
  }
  if opts.output_nocache {
    let label = if let output = opts.output { quoted_path(output) } else { gnu.quote("standard output") }
    if discard_cache(opts.output, 1, label) { failed = true }
  }
  failed
}

proc reopen_without_direct(fd: Int, dest: Path, offset: Int, flags: List[Str]) [process, error] -> Result[Int] {
  unix.close_fd(fd)
  let kept = [flag for flag in flags if flag != "direct"]
  let reopened = unix.open_fd(dest, write: true, nonblock: false, flags: kept)?
  let _ = unix.seek_fd(reopened, offset)?
  Ok(reopened)
}

proc skip_block_input(fd: Int, offset: Int, opts: Options, started: monotonic.Reading) [process, time, io, env, error] {
  if offset > 0 {
    if let Err(failure) = unix.seek_fd(fd, offset, whence: "current") {
      let label = if let input = opts.input { gnu.quote_bytes(input.bytes(), always: false) } else { "'standard input'" }
      gnu.error(f"{label}: cannot skip: {gnu.strerror(failure)}")
      report(opts, 0, 0, 0, 0, started)
      exit 1
    }
  }
  Ok()
}

proc skip_stdin_block(offset: Int, opts: Options, started: monotonic.Reading) [fs, process, time, io, env, error] -> Result[Bool] {
  if offset > 0 {
    if let Ok(entry) = fs.stat(p"/dev/stdin", follow_symlinks: true) {
      if entry.kind == "block" {
        skip_block_input(0, offset, opts, started)
        return Ok(true)
      }
    }
  }
  Ok(false)
}

proc plain_copy(opts: Options, skip: Int, seek: Int, limit: Int, started: monotonic.Reading) [fs, error, io, process, env, time] -> Result[Copied] {
  let dest = if let output = opts.output { output } else { fp"/dev/stdout" }
  var progress: Progress = Progress(seconds: 0, width: 0)
  var output_fd = null
  var output_kind = 0
  if opts.output != null {
    if "nocreat" in opts.conv and ! dest.exists() { fail "No such file or directory" }
    if ! dest.exists() and ! ("nocreat" in opts.conv) { dest.write(b"") }
    output_kind = dest.metadata()?.mode / 4096 % 16
    if output_kind == 1 and seek > 0 { seek_output_fifo(dest, seek, opts.obs) }
    if output_kind in [1, 2, 6, 8] and ! (output_kind == 1 and opts.count == 0) {
      output_fd = if output_kind == 1 and [name for name in opts.output_flags if name != "append"].is_empty() { tio.open_pipe_writer(dest)? } else { unix.open_fd(dest, write: true, nonblock: false, flags: opts.output_flags)? }
    }
    if output_kind == 8 {
      if ! ("notrunc" in opts.conv) { dest.truncate(seek) }
      if let fd = output_fd { let _ = unix.seek_fd(fd, seek)? }
    }
  } else if ! opts.output_flags.is_empty() {
    let current = unix.fd_info(1)?
    unix.set_fd_flags(1, current.flags + opts.output_flags)
    output_fd = 1
    if let Ok(entry) = unix.fd_stat(1) {
      if entry.kind == "file" { output_kind = 8 }
    }
  }
  var source: tio.Source? = null
  if let input = opts.input { source = open_dd_source(input)? }
  var input_fd = null
  if let file = source {
    if file.kind in [1, 2, 6] or ! opts.input_flags.is_empty() { input_fd = unix.open_fd(file.path, nonblock: false, flags: opts.input_flags)? }
    if file.mode == "file" and opts.output != null and output_kind == 8 and ! ("sparse" in opts.conv) and opts.input_flags.is_empty() and opts.output_flags.is_empty() {
      let size = file.path.metadata()?.size
      if skip > size and opts.status != "none" {
        let input = opts.input ?? p""
        gnu.error(f"{quoted_path(input)}: cannot skip to specified offset")
      }
      let available = if size > skip { size - skip } else { 0 }
      let length = if available < limit { available } else { limit }
      if let fd = output_fd { unix.close_fd(fd); output_fd = null }
      let target = dest.resolve()?
      var copied = 0
      # The kernel copies the whole file in one call, and in pieces when there is progress to show between them.
      loop {
        let rest = length - copied
        let width = if opts.status == "progress" and rest > PROGRESS_CHUNK { PROGRESS_CHUNK } else { rest }
        let part = bytes.copy_file(file.path, target, source_offset: skip + copied, dest_offset: seek + copied, length: width, create: ! ("nocreat" in opts.conv))?.bytes
        copied += part
        progress = show_progress(opts, copied, started, progress)
        break when part < width or copied >= length
      }
      return Ok({complete: copied / opts.ibs, partial: if copied % opts.ibs == 0 { 0 } else { 1 }, written: copied, failure: null, discard_failed: discard_caches(opts), progress})
    }
  }
  let large_input = if let file = source { opts.ibs > 67108864 and file.kind != 1 } else { false }
  if let fd = input_fd {
    let kind = if let file = source { file.kind } else { 0 }
    if kind == 6 {
      skip_block_input(fd, skip, opts, started)
    } else if kind == 8 {
      if skip > 0 { let _ = unix.seek_fd(fd, skip)? }
    } else {
      var discarded = 0
      while discarded < skip {
        let requested = if skip - discarded < opts.ibs { skip - discarded } else { opts.ibs }
        let want = if requested > 65536 { 65536 } else { requested }
        let block = unix.read_fd(fd, want)?
        break when block.is_empty()
        discarded += block.len()
      }
    }
  } else if source == null and !skip_stdin_block(skip, opts, started) {
    var discarded = 0
    while discarded < skip {
      let requested = if skip - discarded < opts.ibs { skip - discarded } else { opts.ibs }
      let want = if requested > 65536 { 65536 } else { requested }
      let block = io.stdin_read(want)?
      break when block.is_empty()
      discarded += block.len()
    }
    if discarded < skip and opts.status != "none" { gnu.error("'standard input': cannot skip to specified offset") }
  }
  var total = 0
  var complete = 0
  var partial = 0
  var written = 0
    var failure = null
    var output_chunks = []
  var output_length = 0
  var output_position = 0
  # A NUL output block is skipped by seeking, which leaves existing bytes in place
  # under notrunc, so notrunc does not disable it.
  let sparse_output = "sparse" in opts.conv and output_kind == 8
  while failure == null {
    let finished_count = if large_input { total / opts.ibs >= opts.count } else { complete + partial >= opts.count }
    break when total >= limit or (opts.count >= 0 and ! opts.count_bytes and finished_count)
    let requested = if limit - total < opts.ibs { limit - total } else { opts.ibs }
    let want = if large_input and requested > 65536 { 65536 } else { requested }
    var block = b""
    if let fd = input_fd {
      block = unix.read_fd(fd, want)?
    } else if let file = source {
      block = if file.mode == "device" { bytes.read_at(file.path, 0, want)? } else { tio.read_chunk(file, skip + total, want)? }
      block = block[0..want]
    } else {
      block = io.stdin_read(want)?
    }
    if opts.fullblock and ! block.is_empty() {
      var pieces = [block]
      var length = block.len()
      while length < want {
        let part = if let fd = input_fd { unix.read_fd(fd, want - length)? } else if let file = source {
          tio.read_chunk(file, skip + total + length, want - length)?
        } else { io.stdin_read(want - length)? }
        break when part.is_empty()
        pieces += [part]
        length += part.len()
      }
      block = bytes.concat(pieces)
    }
    break when block.is_empty()
    let offset = total
    total += block.len()
    if large_input {
      complete = total / opts.ibs
      partial = if total % opts.ibs == 0 { 0 } else { 1 }
    } else if block.len() == opts.ibs { complete += 1 } else { partial += 1 }
    if opts.output == null and output_fd == null {
      gnu.write_bytes(block)
      io.flush_stdout()
      written += block.len()
    } else if let fd = output_fd {
      var rest = block
      while ! rest.is_empty() and failure == null {
        # The limit is measured from where the pending chunk starts, so it stays fixed
        # while the chunk fills. Sparse output decides per output block, so a sparse
        # block is never split.
        let record_remaining = opts.obs - (output_position - output_length) % opts.obs
        let chunk_limit = if sparse_output or record_remaining < 65536 { record_remaining } else { 65536 }
        let needed = chunk_limit - output_length
        let width = if rest.len() < needed { rest.len() } else { needed }
        output_chunks += [rest[0..width]]
        output_length += width
        output_position += width
        rest = rest[width..]
        if output_length == chunk_limit {
          let output_chunk = bytes.concat(output_chunks)
          let outcome = write_output_chunk(fd, output_chunk, seek + output_position - output_length, sparse_output)?
          output_chunks = []
          output_length = 0
          written += outcome.written
          failure = outcome.failure
        }
      }
    } else {
      let outcome = write_path_chunk(dest, seek + offset, block, ! ("nocreat" in opts.conv))
      written += outcome.written
      failure = outcome.failure
    }
    progress = show_progress(opts, written, started, progress)
  }
  if let fd = output_fd {
    if output_length > 0 and failure == null {
      let output_chunk = bytes.concat(output_chunks)
      let tail_offset = seek + output_position - output_length
      var tail_fd = fd
      if "direct" in opts.output_flags and output_length % DIRECT_SECTOR != 0 {
        if fd == 1 {
          let current = unix.fd_info(fd)?
          unix.set_fd_flags(fd, [flag for flag in current.flags if flag != "direct"])
        } else {
          tail_fd = reopen_without_direct(fd, dest, tail_offset, opts.output_flags)?
          output_fd = tail_fd
        }
      }
      let outcome = write_output_chunk(tail_fd, output_chunk, tail_offset, sparse_output)?
      written += outcome.written
      failure = outcome.failure
    }
  }
  # A trailing NUL block was skipped by seeking, so the file may need extending,
  # but never shrinking: notrunc keeps any bytes past the copy.
  if sparse_output and opts.output != null and failure == null {
    let end = seek + output_position
    if dest.metadata()?.size < end { dest.truncate(end) }
  }
  if let fd = input_fd { unix.close_fd(fd) }
  if let fd = output_fd { if fd != 1 { unix.close_fd(fd) } }
  Ok({complete: complete, partial: partial, written: written, failure: failure, discard_failed: discard_caches(opts), progress})
}

## iflag=directory has no XSH open flag. Checking the file type before any read
## gives the outcome of GNU's O_DIRECTORY open. Standard input is inspected
## through /dev/stdin because the descriptor is already open.
proc require_directory_input(input: Path?) [fs, process, env, error, io] {
  let target = input ?? p"/dev/stdin"
  guard let meta = fs.stat(target, follow_symlinks: true) else { |failure|
    if let input_path = input {
      gnu.error(f"failed to open {quoted_path(input_path)}: {gnu.strerror(failure)}")
    } else {
      gnu.error(f"setting flags for 'standard input': {gnu.strerror(failure)}")
    }
    exit 1
  }
  return when meta.kind == "dir"
  if let input_path = input {
    gnu.error(f"failed to open {quoted_path(input_path)}: Not a directory")
  } else {
    gnu.error("setting flags for 'standard input': Not a directory")
  }
  exit 1
}

## The records of a block conversion with their padding, joined for one write.
proc joined_records(blocks: List[BlockOutput]) [error] -> Result[Bytes] {
  let pieces = collect {
    for record in blocks {
      yield @[record.data, bytes.from_ints([record.pad_byte for _ in range(record.padding)])?]
    }
  }
  Ok(bytes.concat(pieces))
}

proc main(...argv: List[Bytes]) [fs, process, env, error, io, time] {
  if b"--help" in argv { gnu.help("Usage: dd [OPERAND]...\nCopy a file, converting and formatting according to the operands.\n\nOperands:\n  bs=BYTES ibs=BYTES obs=BYTES cbs=BYTES if=FILE of=FILE\n  count=N skip=N seek=N status=none|noxfer|progress\n\nEach CONV symbol may be:\n  conv=ascii,ebcdic,ibm,block,unblock,lcase,ucase,swab,sync,sparse,notrunc,nocreat,\n       excl,fdatasync,fsync\n  iflag=count_bytes,skip_bytes,fullblock,direct,noatime,dsync,sync,nofollow,nocache\n  oflag=seek_bytes,direct,noatime,dsync,sync,nofollow,nocache\nOther descriptor flags are not supported."); return }
  if b"--version" in argv { gnu.version("dd"); return }
  let started = monotonic.now()?
  let opts = parse(argv)
  # GNU allocates the input buffer, then the output buffer, when the first record is
  # requested, so a zero count allocates nothing and an unallocatable size fails
  # before any operand is opened.
  if opts.count != 0 {
    if opts.ibs > BUFFER_LIMIT { gnu.error(f"memory exhausted by input buffer of size {opts.ibs} bytes ({buffer_size(opts.ibs)})"); exit 1 }
    if opts.obs > BUFFER_LIMIT { gnu.error(f"memory exhausted by output buffer of size {opts.obs} bytes ({buffer_size(opts.obs)})"); exit 1 }
  }
  if "sync" in opts.conv and opts.ibs > 67108864 { gnu.error("memory exhausted"); exit 1 }
  if opts.skip > 0 and ! opts.skip_bytes and opts.skip > 9223372036854775807 / opts.ibs { gnu.error("Value too large for defined data type"); exit 1 }
  if opts.seek > 0 and ! opts.seek_bytes and opts.seek > 9223372036854775807 / opts.obs { gnu.error("Value too large for defined data type"); exit 1 }
  let skip = if opts.skip_bytes { opts.skip } else { opts.skip * opts.ibs }
  let seek = if opts.seek_bytes { opts.seek } else { opts.seek * opts.obs }
  if opts.output == null {
    if let Err(failure) = prepare_stdout_seek(seek) {
      gnu.error(f"'standard output': cannot seek: {gnu.strerror(failure)}")
      report(opts, 0, 0, 0, 0, started)
      exit 1
    }
  }
  if opts.count > 0 and ! opts.count_bytes and opts.count > 9223372036854775807 / opts.ibs { gnu.error("count is too large"); exit 1 }
  let limit = if opts.count < 0 { 9223372036854775807 } else if opts.count_bytes { opts.count } else { opts.count * opts.ibs }
  if let input = opts.input {
    if input.bytes().is_empty() { gnu.error("failed to open '': No such file or directory"); exit 1 }
    if let Err(failure) = open_dd_source(input) { gnu.error(f"failed to open {quoted_path(input)}: {gnu.strerror(failure)}"); exit 1 }
  }
  if let output = opts.output {
    if output.bytes().is_empty() { gnu.error("failed to open '': No such file or directory"); exit 1 }
    if "nocreat" in opts.conv and ! output.exists() { gnu.error(f"failed to open {quoted_path(output)}: No such file or directory"); exit 1 }
    if "excl" in opts.conv {
      # Made here and at once, so that no other program can make it in between.
      if let Err(failure) = output.write_new(b"") { gnu.error(f"failed to open {quoted_path(output)}: {gnu.strerror(failure)}"); exit 1 }
    }
  }
  if opts.input_directory { require_directory_input(opts.input) }
  let plain = [flag for flag in opts.conv if ! (flag in ["notrunc", "nocreat", "sparse", "excl", "fdatasync", "fsync"])].is_empty()
  if plain {
    guard let copied = plain_copy(opts, skip, seek, limit, started) else { |failure| gnu.error(gnu.strerror(failure)); exit 1 }
    # What was written reaches the disk before dd says that it is done.
    let unsynced = copied.failure == null and ! reaches_disk(opts)
    io.write_stderr("\n") when copied.progress.width > 0
    report(opts, copied.written, copied.complete, copied.partial, 0, started, output_failed: copied.failure != null)
    if let failure = copied.failure { gnu.error(failure); exit 1 }
    if copied.discard_failed or unsynced { exit 1 }
    return
  }
    var records = []
    var source_fd = null
  var source_kind = 0
  let stdin_block_skipped = if opts.input == null { skip_stdin_block(skip, opts, started)? } else { false }
  if let input = opts.input {
    guard let source = open_dd_source(input) else { |failure| gnu.error(f"failed to open {quoted_path(input)}: {gnu.strerror(failure)}"); exit 1 }
    if source.kind in [1, 6] or ! opts.input_flags.is_empty() { source_fd = unix.open_fd(source.path, nonblock: false, flags: opts.input_flags)? }
    source_kind = source.kind
  }
  if let fd = source_fd {
    var discarded = 0
    if source_kind in [6, 8] {
      if source_kind == 6 {
        skip_block_input(fd, skip, opts, started)
      } else if skip > 0 { let _ = unix.seek_fd(fd, skip)? }
      discarded = skip
    }
    while discarded < skip {
      let want = if skip - discarded < opts.ibs { skip - discarded } else { opts.ibs }
      let block = unix.read_fd(fd, want)?
      break when block.is_empty()
      discarded += block.len()
    }
    var remaining = limit
    var blocks = 0
    loop {
      break when remaining <= 0 or (opts.count >= 0 and ! opts.count_bytes and blocks >= opts.count)
      let want = if remaining < opts.ibs { remaining } else { opts.ibs }
      let first = unix.read_fd(fd, want)?
      break when first.is_empty()
      var pieces = [first]
      var length = first.len()
      if opts.fullblock {
        while length < want {
          let part = unix.read_fd(fd, want - length)?
          break when part.is_empty()
          pieces += [part]
          length += part.len()
        }
      }
      let block = bytes.concat(pieces)
      records += [block]
      remaining -= block.len()
      blocks += 1
    }
    unix.close_fd(fd)
  } else if limit > 0 {
    if let input = opts.input {
      guard let source = open_dd_source(input) else { |failure| gnu.error(f"failed to open {quoted_path(input)}: {gnu.strerror(failure)}"); exit 1 }
      var at = skip
      var remaining = limit
      let chunks = collect {
        loop {
          let width = if remaining < opts.ibs { remaining } else { opts.ibs }
          break when width == 0
          guard let block = tio.read_chunk(source, at, width) else { |failure| gnu.error(f"error reading {quoted_path(input)}: {gnu.strerror(failure)}"); exit 1 }
          break when block.is_empty()
          let part = block[0..remaining]
          yield part
          at += part.len()
          remaining -= part.len()
        }
      }
      records = chunks
    } else {
      var discarded = 0
      while !stdin_block_skipped and discarded < skip {
        let want = if skip - discarded < opts.ibs { skip - discarded } else { opts.ibs }
        guard let block = io.stdin_read(want) else { |failure| gnu.error(f"error reading 'standard input': {gnu.strerror(failure)}"); exit 1 }
        break when block.is_empty()
        discarded += block.len()
      }
      var read = 0
      var blocks = 0
      loop {
        break when opts.count >= 0 and (if opts.count_bytes { read >= opts.count } else { blocks >= opts.count })
        let want = if opts.count_bytes and opts.count >= 0 and opts.count - read < opts.ibs { opts.count - read } else { opts.ibs }
        guard let first = io.stdin_read(want) else { |failure| gnu.error(f"error reading 'standard input': {gnu.strerror(failure)}"); exit 1 }
        break when first.is_empty()
        var pieces = [first]
        var length = first.len()
        if opts.fullblock {
          while length < want {
            let part = io.stdin_read(want - length)?
            break when part.is_empty()
            pieces += [part]
            length += part.len()
          }
        }
        records += [bytes.concat(pieces)]
        read += length
        blocks += 1
      }
    }
  }
  let complete = [record for record in records if record.len() == opts.ibs].len()
  let named = [value for value in [e"LC_ALL" ?? "", e"LC_CTYPE" ?? "", e"LANG" ?? ""] if value != ""]
  let latin1 = ! named.is_empty() and "iso88591" in named[0].lower().replace("-", with: "").replace("_", with: "")
  let converted = transform(records, opts, latin1)?
  var written = 0
  var write_failure = null
  if opts.output == null and ! opts.output_flags.is_empty() {
    let current = unix.fd_info(1)?
    unix.set_fd_flags(1, current.flags + opts.output_flags)
    let data = if converted.blocks.is_empty() { converted.data } else { joined_records(converted.blocks)? }
    let outcome = write_fd_all(1, data)
    written = outcome.written
    write_failure = outcome.failure
  } else if opts.output == null {
    if converted.blocks.is_empty() {
      gnu.write_bytes(converted.data)
      written = converted.data.len()
    } else {
      for record in converted.blocks {
        gnu.write_bytes(record.data)
        written += record.data.len()
        var padding = record.padding
        while padding > 0 {
          let width = if padding < 8192 { padding } else { 8192 }
          let bytes_out = bytes.from_ints([record.pad_byte for _ in range(width)])?
          gnu.write_bytes(bytes_out)
          written += width
          padding -= width
        }
      }
    }
    io.flush_stdout()
  } else {
    let dest = opts.output
    if "nocreat" in opts.conv and ! dest.exists() { gnu.error(f"failed to open {quoted_path(dest)}: No such file or directory"); exit 1 }
    if ! ("notrunc" in opts.conv) {
      if ! dest.exists() and ! ("nocreat" in opts.conv) { dest.write(b"") }
      if dest.metadata()?.mode / 4096 % 16 == 8 { dest.truncate(seek) }
    }
    let kind = dest.metadata()?.mode / 4096 % 16
    if kind == 1 and seek > 0 { seek_output_fifo(dest, seek, opts.obs) }
    if kind in [1, 2, 6, 8] {
      if kind != 1 or opts.count != 0 {
        var fd = if kind == 1 and [name for name in opts.output_flags if name != "append"].is_empty() { tio.open_pipe_writer(dest)? } else { unix.open_fd(dest, write: true, nonblock: false, flags: opts.output_flags)? }
        if kind == 8 { let _ = unix.seek_fd(fd, seek)? }
        if converted.blocks.is_empty() {
          var data = converted.data
          var tail = b""
          if "direct" in opts.output_flags and data.len() % DIRECT_SECTOR != 0 {
            let whole = data.len() - data.len() % DIRECT_SECTOR
            tail = data[whole..]
            data = data[0..whole]
          }
          var outcome = write_fd_all(fd, data)
          written += outcome.written
          write_failure = outcome.failure
          if ! tail.is_empty() and write_failure == null {
            fd = reopen_without_direct(fd, dest, seek + data.len(), opts.output_flags)?
            outcome = write_fd_all(fd, tail)
            written += outcome.written
            write_failure = outcome.failure
          }
        } else {
          for record in converted.blocks {
            break when write_failure != null
            let outcome = write_fd_all(fd, record.data)
            written += outcome.written
            write_failure = outcome.failure
            var padding = record.padding
            while padding > 0 and write_failure == null {
              let width = if padding < 8192 { padding } else { 8192 }
              let bytes_out = bytes.from_ints([record.pad_byte for _ in range(width)])?
              let pad_outcome = write_fd_all(fd, bytes_out)
              written += pad_outcome.written
              write_failure = pad_outcome.failure
              padding -= pad_outcome.written
            }
          }
        }
        unix.close_fd(fd)
      }
    } else {
      if converted.blocks.is_empty() {
        let outcome = write_path_chunk(dest, seek, converted.data, ! ("nocreat" in opts.conv))
        written += outcome.written
        write_failure = outcome.failure
      } else {
        var offset = seek
        for record in converted.blocks {
          break when write_failure != null
          let outcome = write_path_chunk(dest, offset, record.data, ! ("nocreat" in opts.conv))
          written += outcome.written
          offset += outcome.written
          write_failure = outcome.failure
          var padding = record.padding
          while padding > 0 and write_failure == null {
            let width = if padding < 65536 { padding } else { 65536 }
            let bytes_out = bytes.from_ints([record.pad_byte for _ in range(width)])?
            let pad_outcome = write_path_chunk(dest, offset, bytes_out, ! ("nocreat" in opts.conv))
            written += pad_outcome.written
            offset += pad_outcome.written
            write_failure = pad_outcome.failure
            padding -= pad_outcome.written
          }
        }
      }
    }
  }
  let discard_failed = discard_caches(opts)
  let unsynced = write_failure == null and ! reaches_disk(opts)
  report(opts, written, complete, records.len() - complete, converted.truncated, started, output_failed: write_failure != null)
  if let failure = write_failure { gnu.error(failure); exit 1 }
  if discard_failed or unsynced { exit 1 }
}

# With conv=fsync or conv=fdatasync, waits until the output is on the disk.
proc reaches_disk(opts: Options) [fs, process, env] -> Bool {
  return true when ! ("fsync" in opts.conv or "fdatasync" in opts.conv)
  let call = if "fsync" in opts.conv { "fsync" } else { "fdatasync" }
  if let Err(failure) = fs.fsync(opts.output ?? p"/dev/stdout") {
    let label = if let output = opts.output { quoted_path(output) } else { gnu.quote("standard output") }
    gnu.error(f"{call} failed for {label}: {gnu.strerror(failure)}")
    return false
  }
  true
}

# With status=progress, writes how much is copied over the line before it, once in each second.
proc show_progress(opts: Options, size: Int, started: monotonic.Reading, last: Progress) [time, io, process, env, error] -> Progress {
  return last when opts.status != "progress"
  let millis = monotonic.since_ms(started, monotonic.now()?)
  return last when millis / 1000 <= last.seconds
  let line = f"{copied_text(size)} copied, {millis / 1000} s, {rate_text(size, millis)}"
  let left = if last.width > line.byte_len() { last.width - line.byte_len() } else { 0 }
  if let Err(failure) = io.write_stderr(f"\r{line}{[" " for _ in range(left)].join("")}") { gnu.write_failed(failure) }
  if let Err(failure) = io.flush_stderr() { gnu.write_failed(failure) }
  {seconds: millis / 1000, width: line.byte_len()}
}

pure copied_text(size: Int) -> Str {
  let si = if size >= 1000 { human_size(size, 1000, false) } else { "" }
  let iec = if size >= 1024 { human_size(size, 1024, true) } else { "" }
  f"{size} bytes{if si == "" { "" } else if iec == "" { f" ({si})" } else { f" ({si}, {iec})" }}"
}

pure rate_text(size: Int, millis: Int) -> Str {
  f"{if size == 0 { "0.0 kB" } else { human_size(size * 1000 / millis, 1000, false) }}/s"
}

# The status report is the only output after the copy, so a failed write to
# standard error ends the run with a failure status, as GNU dd does.
proc status_line(text: Str) [io, process, env, error] {
  if let Err(failure) = io.write_stderr(f"{text}\n") { gnu.write_failed(failure) }
  if let Err(failure) = io.flush_stderr() { gnu.write_failed(failure) }
}

proc report(opts: Options, size: Int, complete: Int, partial: Int, truncated: Int, started: monotonic.Reading, output_failed = false) [time, io, process, env, error] {
  if opts.status != "none" {
    status_line(f"{complete}+{partial} records in")
    let output_complete = if opts.bs > 0 and truncated == 0 and ! output_failed { complete } else { size / opts.obs }
    let output_partial = if opts.bs > 0 and truncated == 0 and ! output_failed { partial } else if size % opts.obs == 0 { 0 } else { 1 }
    status_line(f"{output_complete}+{output_partial} records out")
    if truncated > 0 { status_line(f"{truncated} truncated {if truncated == 1 { "record" } else { "records" }}") }
    if opts.status != "noxfer" {
      let elapsed = monotonic.since_ms(started, monotonic.now()?)
      let millis = if elapsed < 1 { 1 } else { elapsed }
      status_line(f"{copied_text(size)} copied, {millis / 1000}.{millis % 1000:03} s, {rate_text(size, millis)}")
    }
  }
}
