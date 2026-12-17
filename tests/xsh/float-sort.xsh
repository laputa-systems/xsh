test test_sort_and_sort_by_accept_float_keys_with_ieee_total_order {
  assert ([3.5, 1.25, -2.0] |> sort()) == [-2.0, 1.25, 3.5]
  let n_nan = bytes.unpack_float(b"\xff\xf8\0\0\0\0\0\x01", 0, "binary64", "big")?
  let p_nan = bytes.unpack_float(b"\x7f\xf8\0\0\0\0\0\x01", 0, "binary64", "big")?
  let rows = [
    {name: "positive-nan-first", key: p_nan},
    {name: "positive-zero", key: 0.0},
    {name: "negative-infinity", key: -1.0 / 0.0},
    {name: "positive-infinity", key: 1.0 / 0.0},
    {name: "negative-zero", key: -0.0},
    {name: "negative-nan", key: n_nan},
    {name: "positive-nan-second", key: p_nan},
  ]
  let ascending = rows |> sort-by .key |> map .name
  assert ascending == [
    "negative-nan",
    "negative-infinity",
    "negative-zero",
    "positive-zero",
    "positive-infinity",
    "positive-nan-first",
    "positive-nan-second",
  ]
  let descending = rows |> sort-by(desc: true) .key |> map .name
  assert descending == [
    "positive-nan-first",
    "positive-nan-second",
    "positive-infinity",
    "positive-zero",
    "negative-zero",
    "negative-infinity",
    "negative-nan",
  ]
  assert ([3, 1, 2] |> sort()) == [1, 2, 3]
  assert (["z", "a"] |> sort()) == ["a", "z"]
  assert ([true, false] |> sort()) == [false, true]
  assert ([p"z", p"a"] |> sort()) == [p"a", p"z"]
}
