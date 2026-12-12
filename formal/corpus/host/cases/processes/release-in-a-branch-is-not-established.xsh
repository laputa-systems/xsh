# host-trace {"section": "11.8", "model": {"check": "release", "placement": "branch", "later": "use"}}
let child = spawn run true ?
if args.len() > 5 {
  let _ = wait child
}
let status = wait child?
