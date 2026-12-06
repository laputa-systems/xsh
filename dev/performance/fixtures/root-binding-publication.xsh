let size = env.int("N", 128)?
let form = env.get("FORM") ?? "trim"
pure double(n: Int) -> Int { n * 2 + 1 }
type Row = {name: Str, n: Int}
var items: List[Str] = []
var nums: List[Int] = []
var rows: List[Row] = []
var table: Map[Str, Int] = {}
var maps: List[Map[Str, Int]] = []
pure count() -> Int { nums.len() }
var index = 0
if form == "trim" {
  while index < size {
    let line = f"  row {index}  "
    items = items.push(line.trim())
    index += 1
  }
} else if form == "match" {
  while index < size {
    let label = match index % 3 { 0 => "zero", 1 => "one", else => "two" }
    items = items.push(label)
    index += 1
  }
} else if form == "call" {
  while index < size {
    nums += [double(index)]
    index += 1
  }
} else if form == "branch" {
  while index < size {
    if index % 2 == 0 {
      nums = nums.push(double(index))
    } else {
      nums = nums + [index]
    }
    index += 1
  }
} else if form == "interp" {
  while index < size {
    let text = f"item {index} of {size}"
    items = items.push(text)
    if index % 4096 == 0 {
      print f"at {index} {items.len()}"
    }
    index += 1
  }
} else if form == "record" {
  while index < size {
    rows = rows.push({name: f"r{index}", n: double(index)})
    index += 1
  }
} else if form == "map" {
  while index < size {
    table = table.set(f"k{index}", double(index))
    index += 1
  }
} else if form == "mapcons" {
  while index < size {
    maps = maps.push({[f"k{index}"]: double(index)})
    index += 1
  }
} else if form == "matchstmt" {
  while index < size {
    match index % 3 {
      0 => { items = items.push("zero") }
      1 => { items = items.push("one") }
      else => { items = items.push("two") }
    }
    index += 1
  }
} else if form == "print" {
  while index < size {
    items = items.push(f"p{index}")
    print f"{index} {items.len()}"
    index += 1
  }
} else if form == "reader" {
  while index < size {
    nums = nums.push(count())
    index += 1
  }
}
print f"{items.len()} {nums.len()} {rows.len()} {table.len()} {maps.len()}"
