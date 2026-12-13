use bench.codemode.harness_xsh.pyrandom

test random_matches_cpython_for_one_word_seeds {
  assert pyrandom.random_floats(0, 3)? == [0.8444218515250481, 0.7579544029403025, 0.420571580830845]
  assert pyrandom.random_floats(7, 3)? == [0.32383276483316237, 0.15084917392450192, 0.6509344730398537]
  assert pyrandom.random_floats(4294967295, 3)? == [0.6353574441341173, 0.20319993954407756, 0.6073666030347188]
}

test random_matches_cpython_after_a_twist {
  let values = pyrandom.random_floats(7, 700)?
  assert values[699] == 0.034097423373332436
}

test choices_match_successive_cpython_draws {
  assert pyrandom.choice_indices(7, 5, 10)? == [1, 0, 3, 0, 2, 1, 0, 2, 0, 2]
}

test choices_match_the_bootstrap_stream_of_twenty_four_tasks {
  let indices = pyrandom.choice_indices(7, 24, 96000)?
  assert indices[..10] == [7, 3, 15, 1, 12, 8, 1, 12, 0, 10]
  var checksum = 0
  for index in indices {
    checksum = (checksum * 31 + index) % 1000000007
  }
  assert checksum == 737199875
}

test seeds_beyond_one_word_fail {
  assert pyrandom.random_floats(4294967296, 1) is Err(_)
}
