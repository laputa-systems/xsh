use bench.codemode.harness_xsh.pynum

test mean_rounds_the_exact_sum_once {
  assert pynum.mean([0.449, 0.652, 0.789, 0.094, 0.028])? == 0.40240000000000004
  assert pynum.mean([0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1])? == 0.1
  assert pynum.int_mean([3, 4, 4])? == 3.6666666666666665
}

test ratio_rounds_ties_to_even {
  assert pynum.ratio(9007199254740993, 1)? == 9007199254740992.0
  assert pynum.ratio(9007199254740995, 1)? == 9007199254740996.0
  assert pynum.ratio(1, 3)? == 0.3333333333333333
  assert pynum.ratio(0, 7)? == 0.0
}

test fsum_compensates_like_cpython_sum {
  assert pynum.fsum([0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1]) == 1.0
  assert pynum.fsum([0.1, 0.2, 0.3, 10000000000000000.0, 1.0, -10000000000000000.0]) == 1.6
}

test fixed_formats_round_exact_ties_to_even {
  assert 0.125.format(precision: 2) == "0.12"
  assert 0.375.format(precision: 2) == "0.38"
  assert 2.5.format(precision: 0) == "2"
  assert 3.5.format(precision: 0) == "4"
  assert (-0.04).format(precision: 1) == "-0.0"
}

test grouped_inserts_thousands_separators {
  assert pynum.grouped(1234567.5, 0) == "1,234,568"
  assert pynum.grouped(1000000.0, 0) == "1,000,000"
  assert pynum.grouped(-12345.25, 1) == "-12,345.2"
  assert pynum.grouped_int(999) == "999"
  assert pynum.grouped_int(1234) == "1,234"
}

test ratio_uses_one_rounding_even_when_an_operand_is_wider_than_binary64 {
  assert pynum.ratio(9007199254740992, 3)? == 3002399751580330.5
  assert pynum.ratio(9007199254740993, 3)? == 3002399751580331.0
  assert pynum.ratio(9007199254740992, 9007199254740993)? == 0.9999999999999999
}
