let root = p"/data"
let entry = p"/data/logs/app.log"
print (entry.relative_to(root).display())
