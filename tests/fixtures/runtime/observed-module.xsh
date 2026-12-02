##! A dynamically initialized module for observation tests.
pure calculate() -> Int {
  let answer = 40 + 2
  answer
}
## A value computed during initialization.
export let value = calculate()
