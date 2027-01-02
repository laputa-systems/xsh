##! Procure the exact locked real inventory before entering offline qualification.
use locks

proc main(...args: List[Str]) {
  guard args.len() == 2 else { fail "expected SOURCES_LOCK DESTINATION" }
  let lock = locks.load_sources(fp"{args[0]}")?
  let item = locks.find_input(lock, "xsh")?
  let _ = locks.fetch_input(item, fp"{args[1]}", timeout: 30s)?
  locks.verify_file(fp"{args[1]}", item)?
  print f"inventory_sha256={item.sha256}"
}
