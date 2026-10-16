##! Publishes an integer specialization of the generic identity export.

use typing-capability-identity as identity

## Exposes the identity result as an integer.
export let value: Int = identity.public_identity(42)
