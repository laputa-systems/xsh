#!/bin/xsh
use lib.checksums

proc main(...argv: List[Bytes]) [fs, io, error, process, env] {
  checksums.execute(argv, "blake2b")
}
