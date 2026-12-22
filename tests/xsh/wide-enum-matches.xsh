##! Matches wide enough to be indexed by variant select the same arm as a test in order.

enum Op {
    A(Int),
    B(Int),
    C,
    D,
    E,
    F(Str),
    G(Int, Int),
    H,
    I(Bool),
    J,
}

type Case = {op: Op, calm: Str, ready: Str}

pure picked(op: Op, ready: Bool) -> Str {
  match op {
    A(0) => "a zero"
    C | D => "c or d"
    A(n) if ready and n > 5 => f"a ready {n}"
    B(n) => f"b {n}"
    other if ready and other == .J => "ready j"
    E | H => "e or h"
    A(n) => f"a {n}"
    F("x") | F("y") => "f known"
    G(1, n) | G(n, 1) => f"g {n}"
    (I(true) as whole) => f"i {whole == .I(true)}"
    J => "j"
    F(text) => f"f {text}"
    rest => f"rest {rest == .I(false)}"
  }
}

pure stated(op: Op, ready: Bool) -> Str {
  var found = ""
  match op {
    A(0) => found = "a zero"
    C | D => found = "c or d"
    A(n) if ready and n > 5 => found = f"a ready {n}"
    B(n) => found = f"b {n}"
    other if ready and other == .J => found = "ready j"
    E | H => found = "e or h"
    A(n) => found = f"a {n}"
    F("x") | F("y") => found = "f known"
    G(1, n) | G(n, 1) => found = f"g {n}"
    (I(true) as whole) => found = f"i {whole == .I(true)}"
    J => found = "j"
    F(text) => found = f"f {text}"
    rest => found = f"rest {rest == .I(false)}"
  }

  found
}

test test_wide_enum_matches_take_the_first_arm_that_fits {
  let cases = [
    Case(op: .A(0), calm: "a zero", ready: "a zero"),
    Case(op: .A(9), calm: "a 9", ready: "a ready 9"),
    Case(op: .A(3), calm: "a 3", ready: "a 3"),
    Case(op: .B(4), calm: "b 4", ready: "b 4"),
    Case(op: .C, calm: "c or d", ready: "c or d"),
    Case(op: .D, calm: "c or d", ready: "c or d"),
    Case(op: .E, calm: "e or h", ready: "e or h"),
    Case(op: .H, calm: "e or h", ready: "e or h"),
    Case(op: .F("y"), calm: "f known", ready: "f known"),
    Case(op: .F("z"), calm: "f z", ready: "f z"),
    Case(op: .G(1, 7), calm: "g 7", ready: "g 7"),
    Case(op: .G(8, 1), calm: "g 8", ready: "g 8"),
    Case(op: .G(2, 3), calm: "rest false", ready: "rest false"),
    Case(op: .I(true), calm: "i true", ready: "i true"),
    Case(op: .I(false), calm: "rest true", ready: "rest true"),
    Case(op: .J, calm: "j", ready: "ready j"),
  ]
  for {op, calm, ready} in cases {
    for _ in range(2) {
      assert picked(op, false) == calm
      assert picked(op, true) == ready
      assert stated(op, false) == calm
      assert stated(op, true) == ready
    }
  }
}
