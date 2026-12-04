if args.len() == 1 and (args[0] == "--help" or args[0] == "-h") {
  print "Usage: adapter MODE ACTION CODEC LEVEL INPUT OUTPUT [ITERATIONS]"
  print "Modes: stream, file, repeat-file; actions: compress, decompress; codecs: gzip, zstd."
  exit 0
}
if args.len() != 6 and args.len() != 7 {
  eprint "Usage: adapter MODE ACTION CODEC LEVEL INPUT OUTPUT [ITERATIONS]"
  exit 2
}
let mode = args[0]
let action = args[1]
let format = args[2]
let requested = args[3]
if mode != "stream" and mode != "file" and mode != "repeat-file" { eprint "unsupported mode"; exit 2 }
if action != "compress" and action != "decompress" { eprint "unsupported action"; exit 2 }
if format != "gzip" and format != "zstd" { eprint "unsupported codec"; exit 2 }
if (mode == "repeat-file" and args.len() != 7) or (mode != "repeat-file" and args.len() != 6) { eprint "invalid iteration count"; exit 2 }
if if mode == "stream" { args[4] != "-" or args[5] != "-" } else { args[4] == "-" or args[5] == "-" } { eprint "invalid paths"; exit 2 }
let count = if mode == "repeat-file" { args[6].parse_int() ?? 0 } else { 1 }
if count <= 0 or count > 10000 { eprint "iterations must be 1..10000"; exit 2 }
let level = if requested == "default" { 0 } else if requested == "applet-default" { if format == "gzip" { 6 } else { 3 } } else { requested.parse_int() ?? -1 }
if requested != "default" and ! ((format == "gzip" and (level == 1 or level == 4 or level == 5 or level == 6 or level == 9)) or (format == "zstd" and (level == 1 or level == 3 or level == 6 or level == 9))) { eprint "unsupported level"; exit 2 }
let source = if mode == "stream" { null } else { fp"{args[4]}" }
let destination = if mode == "stream" { null } else { fp"{args[5]}" }
let decode = action == "decompress"
var i = 0
let times = collect {
  while i < count {
    let start = if mode == "repeat-file" { time.monotonic()? } else { 0 }
    if requested == "default" {
      compression.transform(source, destination, format, decode:, metadata: false, overwrite: true)
    } else {
      compression.transform(source, destination, format, decode:, level:, metadata: false, overwrite: true)
    }
    if mode == "repeat-file" { yield time.monotonic()? - start }
    i += 1
  }
}
if mode == "repeat-file" {
  var index = 0
  for elapsed in times {
    print f"{index}\t{elapsed}"
    index += 1
  }
}
