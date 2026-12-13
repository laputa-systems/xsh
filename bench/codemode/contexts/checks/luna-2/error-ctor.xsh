pure half(n: Int) -> Result[Int] { if n % 2 == 0 { Ok(n / 2) } else { Err(Error("odd")) } }
print (half(2) ?? 0)
