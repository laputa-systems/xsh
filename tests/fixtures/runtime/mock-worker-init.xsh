##! Reads a mocked status during dynamic module initialization.

# No method: an unmocked operation fails before any network activity.
let status = net.request({url: "https://example.invalid/module-init"})?.status

## Returns the status captured at initialization.
export pure initial_status() -> Int { status }
