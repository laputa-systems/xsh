proc fetch(url: Str) [process, error] -> Result[Int] {
  run true
  Ok(url.byte_len())
}

# begin example
let rates = [4, 0, 2] |> par-map(jobs: 2, settle: true) { |count| 100 / count }

for rate in rates {
  match rate {
    Ok(value) => print f"rate {value}"
    Err(failure) => print f"failed: {failure.message}"
  }
}

assert rates[2]? == 50
# end example
