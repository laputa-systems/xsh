let limit = 2s
let t = run.text --timeout=$limit echo hi
print (t.trim())
