##! Publishes a text specialization of the generic identity export.

use typing-capability-identity as identity

## Exposes the identity result as text.
export let value: Str = identity.public_identity("demo")

## Exposes the projected name as text.
export let name: Str = identity.public_name({name: "demo", version: "1.0"})

## Re-exports the shared dependency value through this importer.
export let marker_seen: Int = identity.marker
