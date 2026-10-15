use typing-capability-identity as identity

let value: Bool = identity.public_identity(false)
assert value == false
assert !value
