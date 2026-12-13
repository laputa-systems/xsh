let entry = p"/data/logs/app.log"
let name = entry.relative_to(p"/data")?.display()
print $name
