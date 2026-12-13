const build = p"build/app"
const release = p"release/app"
build.copy(to: release)
release.hardlink(at: p"release/app.saved")
p"release/next".rename(to: p"release/previous")
p"release/current".symlink(to: release)
let notes = "DRAFT notes".replace("DRAFT", with: "FINAL")
let spaced = rx" +".replace("a  b", with: " ")
print $notes $spaced
