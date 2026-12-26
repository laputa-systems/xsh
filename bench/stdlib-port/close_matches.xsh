##! Experimental ranking kernel for Str.close_matches with validated options.
type Window = {a: Int, end_a: Int, b: Int, end_b: Int}
type Block = {a: Int, b: Int, size: Int}
type Word = {letters: List[Str], positions: Map[Str, List[Int]]}
type Hit = {score: Float, text: Str}

pure letters(text: Str) -> List[Str] {
  [item.text for item in rx"(?us).".find(text)]
}

pure prepare(text: Str) -> Word {
  let chars = letters(text)
  var positions: Map[Str, List[Int]] = {}
  for index in range(chars.len()) {
    let ch = chars[index]
    if ch in positions { positions[ch] += [index] } else { positions[ch] = [index] }
  }
  {letters: chars, positions: positions}
}

pure longest(a: List[Str], word: Word, area: Window) -> Block {
  let b = word.letters
  var left = area.a
  var right = area.b
  var size = 0
  var previous: Map[Int, Int] = {}
  for i in range(area.a, area.end_a) {
    var current: Map[Int, Int] = {}
    let offsets = word.positions.get(a[i]) ?? []
    if b.len() < 200 or offsets.len() <= b.len() / 100 + 1 {
      for j in offsets {
        continue when j < area.b
        break when j >= area.end_b
        let length = 1 + (previous.get(j - 1) ?? 0)
        current[j] = length
        if length > size {
          size = length
          left = i + 1 - size
          right = j + 1 - size
        }
      }
    }
    previous = current
  }
  while left > area.a and right > area.b and a[left - 1] == b[right - 1] {
    left -= 1
    right -= 1
    size += 1
  }
  while left + size < area.end_a and right + size < area.end_b and a[left + size] == b[right + size] {
    size += 1
  }
  {a: left, b: right, size: size}
}

pure matched(a: List[Str], word: Word) -> Int {
  var areas: List[Window] = [{a: 0, end_a: a.len(), b: 0, end_b: word.letters.len()}]
  var total = 0
  var index = 0
  while index < areas.len() {
    let area = areas[index]
    index += 1
    let block = longest(a, word, area)
    continue when block.size == 0
    total += block.size
    if area.a < block.a and area.b < block.b {
      areas += [{a: area.a, end_a: block.a, b: area.b, end_b: block.b}]
    }
    let next_a = block.a + block.size
    let next_b = block.b + block.size
    if next_a < area.end_a and next_b < area.end_b {
      areas += [{a: next_a, end_a: area.end_a, b: next_b, end_b: area.end_b}]
    }
  }
  total
}

pure ratio(count: Int, total: Int) -> Float {
  if total == 0 { 1.0 } else { 2.0 * count.float() / total.float() }
}

## Rank the candidates after the method adapter validates the limit and cutoff.
export pure rank(text: Str, candidates: List[Str], limit = 3, cutoff = 0.6) -> List[Str] {
  let word = prepare(text)
  var hits: List[Hit] = []
  for candidate in candidates {
    let a = letters(candidate)
    let total = a.len() + word.letters.len()
    let shorter = if a.len() < word.letters.len() { a.len() } else { word.letters.len() }
    continue when ratio(shorter, total) < cutoff
    let score = ratio(matched(a, word), total)
    if score >= cutoff { hits += [{score: score, text: candidate}] }
  }
  hits |> sort-by(desc: true) .text |> sort-by(desc: true) .score |> take(limit) |> map .text
}
