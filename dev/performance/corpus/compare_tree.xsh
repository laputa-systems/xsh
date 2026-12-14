##! Compares two directory trees by their entries, without following symbolic
##! links:
##!
##!     xsh dev/performance/corpus/compare_tree.xsh -- LEFT RIGHT
##!
##! Prints one line to standard error for each path that the right tree has
##! extra or lacks, whose metadata (kind, permissions, size or link target)
##! differs, or whose contents differ. It exits 1 when the trees differ and 0
##! when they are the same. This is the port of `compare_tree.py`.

use trees

if args.len() != 2 {
  eprint "usage: compare_tree.xsh LEFT RIGHT"
  exit 1
}
let found = trees.differences(fp"{args[0]}", fp"{args[1]}") ?? { |failure|
  eprint f"compare_tree.xsh: {failure.message}"
  exit 1
}
for difference in found {
  eprint (trees.describe(difference))
}
exit 1 when !found.is_empty()
