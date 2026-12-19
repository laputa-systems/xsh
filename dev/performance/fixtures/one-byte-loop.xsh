##! Matched one-byte loop cases for profile_bench.xsh.
const size = 200000
let data = bytes.zero(size)?
var total = 0
match args[0] {
  "control" => {
    for _ in range(data.len()) { total += 1 }
  }
  "slice" => {
    for index in range(data.len()) { total += data[index..index + 1].len() }
  }
  "text" => {
    for _ in range(data.len()) { total += bytes.from_text("A").len() }
  }
  "ints" => {
    for _ in range(data.len()) { total += (bytes.from_ints([65]) ?? b"").len() }
  }
  else => { exit 2 }
}
print $total
