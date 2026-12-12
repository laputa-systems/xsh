const out = p"build/output"
let kind = if out.is_dir() { "directory" } else if out.is_file() { "file" } else { "other" }
print $kind
