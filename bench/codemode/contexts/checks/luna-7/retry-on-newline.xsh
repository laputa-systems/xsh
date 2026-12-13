error E = Busy | Gone
proc f() -> Result[Int] { Ok(1) }
let v = retry [10ms] on
  (E.Busy {..}) { f()? }
print (v ?? 0)
