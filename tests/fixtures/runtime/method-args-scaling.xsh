let mode = args[0]
let count = args[1].parse_int()?
let data = b"\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f\x10"
var total = 0
if mode == "slice-two" {
  var index = 0
  while index < count {
    total += data.slice(1, length: 4).len()
    index += 1
  }
} else if mode == "slice-one" {
  var index = 0
  while index < count {
    total += data.slice(1).len()
    index += 1
  }
} else if mode == "unpack" {
  var index = 0
  while index < count {
    total += bytes.unpack_le(data, width: 4) ?? 0
    index += 1
  }
} else if mode == "unpack-propagated" {
  var index = 0
  while index < count {
    total += bytes.unpack_le(data, width: 4)?
    index += 1
  }
} else if mode == "len" {
  var index = 0
  while index < count {
    total += data.len()
    index += 1
  }
} else {
  var index = 0
  while index < count {
    index += 1
  }
}
print $total
