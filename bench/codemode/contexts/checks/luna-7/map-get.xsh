var seen: Map[Bool] = {}
seen["a"] = true
if "b" not in seen { print "absent" }
print (seen.get("a") ?? false)
let name = "ab1"
print (name[2..3])
print (name.delete("0123456789"))
print (args.len())
