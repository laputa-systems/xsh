# host-trace {"section": "11.8", "model": {"check": "release", "placement": "direct", "later": "use"}}
let root = fs.tempdir()?
root.close()?
assert root.exists(p".")?
