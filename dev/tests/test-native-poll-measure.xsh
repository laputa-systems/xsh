use ci_native_poll as poll

pure sample(product: Str, ns: Int) -> poll.Sample { poll.Sample(product:, wall_ns: ns, user_ns: ns - 100, system_ns: 100) }

pure pairs(candidate: Int, noise: Int) -> List[poll.Pair] {
  collect {
    for round in range(7) {
      let a = sample("base", 10000)
      let b = sample("candidate", candidate)
      let c = sample("base", 10000 + noise)
      yield poll.Pair(round:, kind: "ab", first: if round % 2 == 0 { a } else { b }, second: if round % 2 == 0 { b } else { a })
      yield poll.Pair(round:, kind: "aa", first: a, second: c)
    }
  }
}

test test_polling_requires_all_gains_beyond_same_product_noise {
  let fast = poll.assess(pairs(8000, 100))?
  assert fast.gain and fast.no_regression
  let uncertain = poll.assess(pairs(9950, 100))?
  assert !uncertain.gain and uncertain.no_regression
  let regressed = poll.assess(pairs(11000, 100))?
  assert !regressed.gain and !regressed.no_regression
  assert poll.assess(pairs(8000, 100)[0..13]) is Err(_)
}
