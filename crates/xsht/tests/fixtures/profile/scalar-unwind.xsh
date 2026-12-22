pure leaf(n: Int) -> Int { 5 / n }
pure middle(n: Int) -> Int { leaf(n) + 2 }
pure outer(n: Int) -> Int { middle(n) + 1 }

let n = args[1] as Int
if args[0] == "deadline" {
  let value = within 30s { outer(n) }?
  print $value
} else if args[0] == "expired" {
  let value = within 0ms { outer(n) }?
  print $value
} else {
  let values = [1, n] |> map(outer) |> collect()
  print (values[1])
}
