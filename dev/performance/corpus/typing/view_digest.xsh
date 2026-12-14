##! Prints the entry count and SHA-256 of each source view directory:
##!
##!     xsh dev/performance/corpus/typing/view_digest.xsh -- ROOT...
##!
##! One tab-separated line per root: its name, its entry count and the digest
##! of every entry's path, permission bits and content. A special file in a
##! view is an error. This is the port of `view_digest.py`. It imports its
##! digest from the `dev` module path, so run it with `XSH_MODULE_PATH=dev`.

use performance.corpus.trees

for argument in args {
  let digest = trees.view_digest(fp"{argument}") ?? { |failure|
    eprint f"view_digest.xsh: {failure.message}"
    exit 1
  }
  print f"{digest.name}\t{digest.count}\t{digest.digest}"
}
