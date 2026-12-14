##! Replace every occurrence of one string with another in a file, in place.
##!
##! Usage: `mutate.xsh FILE ORIGINAL REPLACEMENT`. `mutant.sh` uses it to turn
##! checked arithmetic in a copy of the slice into wrapping and saturating
##! arithmetic, and counts the matches itself before and after.

cli main(file: Path, original: Str, replacement: Str) [fs, error] {
  file.write(file.read_text()?.replace(original, with: replacement))
}
