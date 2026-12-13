# The exporter's sample: one statement of each form that
# src/syntax/spec_trees.rs exports, with its source text. It is not a spec
# case file; formal/tests/spec/ holds those.
var xs = [1, 2]
let case_sum = 1s + 2s
let case_text = "tab\there \u{e9}".byte_len()
let case_bytes = b"\x00ab".len()
let case_path = p"/tmp/a\"b".name()
let case_regex = rx"a+\d".matches("aa1")
let case_size = 64MiB + xs[0]
let case_rec = {...{b: 2}, a: 1}
let case_match = match Ok(3) {
    Ok(0) => "zero"
    Ok(x) if x > 2 => "big"
    Ok(_) => "small"
    else => "error"
}
let case_shapes = match {a: [1, 2]} {
    {a: [first, ..rest]} => first + rest.len()
    {a: []} => 0
    else => -1
}
let case_list = [x * 2 for x in xs if x > 1]
let case_map = {x: x * 2 for x in xs}
let case_last = xs[-1]
let case_slice = xs[0..1]
let r = Ok({a: 1})
let case_optional = r?.a
let case_neg = -xs[0]
let case_named = "a,b".split(",", maxsplit: 1)
let case_convert = "7" as Int
let case_if = if xs.len() > 1 { "many" } else { "few" }
let case_block = {
    let y = 2
    y * 3
}
let case_tests = Ok(3) is Ok(_) and 4 != 5 and 1 not in xs
pure double(value: Int) -> Int {
    value * 2
}
type Point = {x: Int, y: Int}
enum Color {
    Red,
    Green,
}
error SampleError = Missing(name: Str) | Broken(code: Int)
let case_point = Point(x: 1, y: xs[0])
let case_color: Color = .Red
var total = 0
for x in xs {
    total += x
}
if let Ok(v) = Ok(1) {
    total = v
}
print "done" when total > 0
let case_fallback = Err("e") ?? { |e| e.byte_len() }
let case_stream = xs |> map { |x| x + 1 } |> collect()
let case_pipe = 3 |> double(_)
let case_method = "a" |> upper()
