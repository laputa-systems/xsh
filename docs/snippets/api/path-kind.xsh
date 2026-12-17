const out = p"build/output"
let kind = out.kind()? ?? "missing"
print $kind

# On a known entry the strict predicates ask about the entry itself.
const here = p"."
print (here.is_dir()?) (here.is_file()?) (here.is_symlink()?)
