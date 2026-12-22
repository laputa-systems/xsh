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
print f"{before} {old["first"].n} {table["first"].n} {table["new"].n} {table["rhs"].n} {table["later"].n} {observed[0]} {observed[1]}"
