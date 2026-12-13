##! CPython's random.Random for integer seeds: MT19937 seeded through init_by_array,
##! random() as genrand_res53, choices() without weights, and shuffle().

const STATE_SIZE = 624
const SHIFT_SIZE = 397
const WORD_MASK = 4294967295
const UPPER_MASK = 2147483648
const LOWER_MASK = 2147483647
const MATRIX_A = 2567483615
const RES53_SCALE = 1.0 / 9007199254740992.0

pure xor(a: Int, b: Int) -> Int {
  a + b - 2 * a.bit_and(b)
}

pure init_genrand(seed: Int) -> List[Int] {
  var state: List[Int] = [seed]
  var previous = seed
  for i in range(STATE_SIZE - 1) {
    let next = (1812433253 * xor(previous, previous / 1073741824) + i + 1).bit_and(WORD_MASK)
    state += [next]
    previous = next
  }
  state
}

pure seeded_state(seed: Int) -> Result[List[Int]] {
  guard seed >= 0 and seed <= WORD_MASK else {
    fail "only seeds from 0 to 2**32-1 are one-word keys"
  }
  var state = init_genrand(19650218)
  var i = 1
  for _ in range(STATE_SIZE) {
    let prior = state[i - 1]
    let spread = (xor(prior, prior / 1073741824) * 1664525).bit_and(WORD_MASK)
    state[i] = (xor(state[i], spread) + seed).bit_and(WORD_MASK)
    i += 1
    if i >= STATE_SIZE {
      state[0] = state[STATE_SIZE - 1]
      i = 1
    }
  }
  for _ in range(STATE_SIZE - 1) {
    let prior = state[i - 1]
    let spread = (xor(prior, prior / 1073741824) * 1566083941).bit_and(WORD_MASK)
    state[i] = (xor(state[i], spread) - i + 4294967296).bit_and(WORD_MASK)
    i += 1
    if i >= STATE_SIZE {
      state[0] = state[STATE_SIZE - 1]
      i = 1
    }
  }
  state[0] = UPPER_MASK
  Ok(state)
}

pure twist(words: List[Int]) -> List[Int] {
  var state = words
  for k in range(STATE_SIZE) {
    let y = state[k].bit_and(UPPER_MASK) + state[(k + 1) % STATE_SIZE].bit_and(LOWER_MASK)
    let mixed = xor(state[(k + SHIFT_SIZE) % STATE_SIZE], y / 2)
    state[k] = if y % 2 == 1 { xor(mixed, MATRIX_A) } else { mixed }
  }
  state
}

pure temper(word: Int) -> Int {
  var y = xor(word, word / 2048)
  y = xor(y, (y * 128).bit_and(2636928640))
  y = xor(y, (y * 32768).bit_and(4022730752))
  xor(y, y / 262144)
}

type Twister = {state: List[Int], index: Int}

type Drawn = {twister: Twister, word: Int}

pure draw(twister: Twister) -> Drawn {
  let fresh = twister.index >= STATE_SIZE
  let state = if fresh { twist(twister.state) } else { twister.state }
  let index = if fresh { 0 } else { twister.index }
  Drawn(Twister(state:, index: index + 1), temper(state[index]))
}

## The first `count` values of random.Random(seed).random().
export pure random_floats(seed: Int, count: Int) -> Result[List[Float], Error] {
  var state = seeded_state(seed)?
  var index = STATE_SIZE
  let values: List[Float] = collect {
    for _ in range(count) {
      if index >= STATE_SIZE {
        state = twist(state)
        index = 0
      }
      let a = temper(state[index]) / 32
      index += 1
      if index >= STATE_SIZE {
        state = twist(state)
        index = 0
      }
      let b = temper(state[index]) / 64
      index += 1
      yield (a.float() * 67108864.0 + b.float()) * RES53_SCALE
    }
  }
  Ok(values)
}

pure bit_length(value: Int) -> Int {
  var bits = 0
  var rest = value
  while rest > 0 {
    rest = rest / 2
    bits += 1
  }
  bits
}

pure power_of_two(bits: Int) -> Int {
  var value = 1
  for _ in range(bits) {
    value = value * 2
  }
  value
}

## The order random.Random(seed).shuffle(items) leaves `count` items in, as their original indices:
## Fisher-Yates from the end, each pick _randbelow(i + 1) from getrandbits of its bit length.
export pure shuffled_indices(seed: Int, count: Int) -> Result[List[Int], Error] {
  var order = [index for index in range(count)]
  return Ok(order) when count < 2
  var twister = Twister(seeded_state(seed)?, STATE_SIZE)
  for step in range(count - 1) {
    let i = count - 1 - step
    let bound = i + 1
    let drop = power_of_two(32 - bit_length(bound))
    var pick = bound
    while pick >= bound {
      let drawn = draw(twister)
      twister = drawn.twister
      pick = drawn.word / drop
    }
    let held = order[i]
    order[i] = order[pick]
    order[pick] = held
  }
  Ok(order)
}

## The indices random.Random(seed) picks over `count` successive draws of choices(population),
## each draw floor(random() * len(population)).
export pure choice_indices(seed: Int, population: Int, count: Int) -> Result[List[Int], Error] {
  let size = population.float()
  Ok([(value * size).floor()? for value in random_floats(seed, count)?])
}
