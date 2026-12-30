#!/bin/xsh
use lib.net_diagnostics

proc main(...argv: List[Str]) [net, fs, time, process, env, io, error] {
  net_diagnostics.nslookup(argv)
}
