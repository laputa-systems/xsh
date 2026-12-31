##! Byte-oriented fuzzy matching and ranking derived from fzy and fz.
#
# Copyright (c) 2014 John Hawthorn
#
# Permission is hereby granted, free of charge, to any person obtaining a copy
# of this software and associated documentation files (the "Software"), to deal
# in the Software without restriction, including without limitation the rights
# to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
# copies of the Software, and to permit persons to whom the Software is
# furnished to do so, subject to the following conditions:
#
# The above copyright notice and this permission notice shall be included in
# all copies or substantial portions of the Software.
#
# THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
# IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
# FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
# AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
# LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
# OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
# THE SOFTWARE.

const MAX_LENGTH = 1024
const LEADING_GAP = -0.005
const INNER_GAP = -0.01
const TRAILING_GAP = -0.005
const CONSECUTIVE = 1.0

## An eligible candidate's input index and score.
export type Match = {index: Int, score: Float}

pure lower(byte: Int) -> Int {
  if byte >= 65 and byte <= 90 { byte + 32 } else { byte }
}

pure upper(byte: Int) -> Int {
  if byte >= 97 and byte <= 122 { byte - 32 } else { byte }
}

pure bonus(previous: Int, current: Int) -> Float {
  let alpha = (current >= 65 and current <= 90) or (current >= 97 and current <= 122)
  let digit = current >= 48 and current <= 57
  return 0.0 when !alpha and !digit
  return 0.9 when previous == 47
  return 0.8 when previous in [45, 95, 32]
  return 0.6 when previous == 46
  return 0.7 when previous >= 97 and previous <= 122 and current >= 65 and current <= 90
  0.0
}

## Whether query bytes form a subsequence; lowercase ASCII also matches uppercase.
export pure has_match(query: Bytes, candidate: Bytes) -> Bool {
  var position = 0
  for byte in query {
    var found = false
    while position < candidate.len() {
      let current = candidate.byte_at(position) ?? -1
      position += 1
      if current == byte or current == upper(byte) { found = true; break }
    }
    return false unless found
  }
  true
}

## The fzy score; empty, absent and oversized matches return negative infinity.
## Scoring folds both ASCII cases independently of eligibility.
export pure score(query: Bytes, candidate: Bytes) -> Float {
  let size = candidate.len()
  let count = query.len()
  let negative = -1.0 / 0.0
  return negative when count == 0 or size > MAX_LENGTH or count > size
  if count == size {
    for i in range(count) {
      guard lower(query.byte_at(i) ?? -1) == lower(candidate.byte_at(i) ?? -1) else { return negative }
    }
    return 1.0 / 0.0
  }
  var endings = [negative for _ in range(size)]
  var bests = [negative for _ in range(size)]
  var previous = 47
  let bonuses = collect {
    for byte in candidate {
      yield bonus(previous, byte)
      previous = byte
    }
  }
  for i in range(count) {
    let gap = if i == count - 1 { TRAILING_GAP } else { INNER_GAP }
    let byte = lower(query.byte_at(i) ?? -1)
    var diagonal_ending = negative
    var diagonal_best = negative
    var best = negative
    for j in range(size) {
      let previous_ending = endings[j]
      let previous_best = bests[j]
      var ending = negative
      if byte == lower(candidate.byte_at(j) ?? -1) {
        if i == 0 {
          ending = j.float() * LEADING_GAP + bonuses[j]
        } else if j > 0 {
          let separated = diagonal_best + bonuses[j]
          let consecutive = diagonal_ending + CONSECUTIVE
          ending = if separated > consecutive { separated } else { consecutive }
        }
        let continued = best + gap
        best = if ending > continued { ending } else { continued }
      } else {
        best += gap
      }
      endings[j] = ending
      bests[j] = best
      diagonal_ending = previous_ending
      diagonal_best = previous_best
    }
  }
  bests[size - 1]
}

## Eligible candidate indices and scores, descending by score with stable ties.
export pure rank(query: Bytes, candidates: List[Bytes]) -> List[Match] {
  let matches = collect {
    for index in range(candidates.len()) {
      let candidate = candidates[index]
      yield Match(index, score(query, candidate)) when has_match(query, candidate)
    }
  }
  matches |> sort-by(desc: true) .score
}
