##! Finite native checkpoint loop; its bound is chosen once by the public driver.
pure polling_spin(limit: Int) -> Int {
  var count = 0
  while count < limit { count += 1 }
  count
}

let mode = args[0]
if !(mode in ["short", "control", "long"]) { exit 2 }
let limit = if mode == "short" { 8 } else if mode == "control" { 200000 } else { 20000000 }
let value = polling_spin(limit)
print $value
