# A sample case file for the spec tree exporter. Each top-level statement is
# exported with its source text.
let case_sum = 1s + 2s
var xs = [1, 2]
let case_rec = {a: 1, ...{b: 2}}
let case_match = match Ok(3) {
    Ok(0) => "zero"
    Ok(x) if x > 2 => "big"
    Ok(_) => "small"
    else => "error"
}
let case_shapes = match {a: [1, 2]} {
    {a: [first, ..rest]} => first
    {a: []} => 0
    else => -1
}
let case_list = [x * 2 for x in xs if x > 1]
let case_map = {x: x * 2 for x in xs}
let case_last = xs[-1]
let case_slice = xs[0..1]
let r = {a: 1}
let case_optional = r?.a
let case_abs = (-5).abs()
let case_named = "a,b".split(",", maxsplit: 1)
let case_convert = "7" as Int
let case_if = if xs.len() > 1 { "many" } else { "few" }
let case_block = {
    let y = 2
    y * 3
}
let case_text = "tab\there \u{e9}"
let case_bytes = b"\x00ab"
let case_path = p"/tmp/a\"b"
let case_tests = 3 is Int and 4 != 5 and 1 not in xs
pure double(value: Int) -> Int {
    value * 2
}
type Point = {x: Int, y: Int}
enum Color {
    Red,
    Green,
}
error SampleError = Missing(name: Str) | Broken(code: Int)
var total = 0
for x in xs {
    total += x
}
if let Ok(v) = Ok(1) {
    total = v
}
print "done" when total > 0
let case_fallback = Err("e") ?? { |e| 0 }
let case_stream = xs |> map { |x| x + 1 } |> collect()
let case_regex = rx"a+\d"
let case_size = 64MiB
let case_pipe = 3 |> double(_)
let case_method = "a" |> upper()
