##! Publishes a text specialization of the generic identity export.

use typing-capability-identity as identity

## Exposes the identity result as text.
export let value: Str = identity.public_identity("demo")
