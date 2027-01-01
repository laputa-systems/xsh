##! Owned deterministic arithmetic and hybrid-call profile controls.

## Sum a repeated 256-element modular sequence.
export pure kernel_a(limit: Int) -> Int {
  var i = 0
  var total = 0
  while i < limit {
    total += i % 256
    i += 1
  }
  total
}

## Sum a repeated 1024-element modular sequence.
export pure kernel_b(limit: Int) -> Int {
  var i = 0
  var total = 0
  while i < limit {
    total += (i + 7) % 1024
    i += 1
  }
  total
}

pure countdown(k: Int) -> Int {
  if k < 1 { 0 } else if k > 17 { 17 } else { countdown(k - 1) + 1 }
}

## Combine a native-admissible loop with a recursive callee.
export pure hybrid_kernel(limit: Int) -> Int {
  kernel_b(limit) + countdown(3)
}
