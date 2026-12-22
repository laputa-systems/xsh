type Row = {n: Int}
var table: Map[Str, Row] = {}
table["first"] = {n: 1}
let old = table
proc select_key() -> Str {
  table["first"] = {n: 30}
  "first"
}
proc inject(n: Int) -> Row {
  table["rhs"] = {n: n * 10}
  {n}
}
let before = table[select_key()].n
table["new"] = inject(2)
{
  table["new"].n = 5
  table["later"] = {n: 8}
}
assert "new" in table
assert !("new" in old)
let observed = [1, 2] |> par-map(jobs: 2) { |n| table["new"].n + n } |> collect()
let queue = [4].to_queue()
for n in queue |> par-map(jobs: 1) { |item| table["later"].n + item } {
  assert n == 12
}
stream sample() -> Stream[Int] {
  yield table["first"].n
  yield table["new"].n
}
let pulled = sample() |> collect()
assert pulled == [30, 5]
print f"{before} {old["first"].n} {table["first"].n} {table["new"].n} {table["rhs"].n} {table["later"].n} {observed[0]} {observed[1]}"

proc method_argument() -> Row {
  table["method-side-effect"] = {n: 77}
  {n: 9}
}
{
  let before_method = table
  table = table.set("method", method_argument())
  assert table["method"].n == 9
  assert !("method-side-effect" in table)
  assert !("method" in before_method)

  let mapped = [{["local"]: {n: 13}}] |> map { |local| local["local"].n } |> collect()
  assert mapped == [13]
  assert !("local" in table)

  let before_replace = table
  table = {["whole"]: {n: 21}}
  table["added"] = {n: 22}
  assert table.len() == 2
  assert table["whole"].n == 21
  assert table["added"].n == 22
  assert !("first" in table)
  assert before_replace["first"].n == 30
  assert before_replace["method"].n == 9
}
