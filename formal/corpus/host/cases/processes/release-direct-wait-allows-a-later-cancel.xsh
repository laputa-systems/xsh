# host-trace {"section": "11.8", "model": {"check": "release", "placement": "direct", "later": "cancel"}}
let child = spawn run true ?
let status = wait child?
child.cancel()?
